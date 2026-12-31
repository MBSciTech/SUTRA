use crate::debugging::client::{DapAdapterSession, DapEventSink};
use crate::debugging::protocol::{
    DapBreakpointResult, DapBreakpointSpec, DapEvaluateResult, DapLaunchConfig, DapScope,
    DapStackFrame, DapThread, DapVariable,
};
use crate::debugging::registry::{
    discover_debug_adapters, find_adapter_spec, DapAdapterDiscoveryInfo, DapAdapterUserConfig,
};
use crate::filesystem::path_guard::validate_workspace_root;
use crate::storage::db::DatabaseState;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

const PREF_DAP_OVERRIDES: &str = "debug_adapter_overrides";

#[derive(Clone)]
pub struct DapManagerState {
    sessions: Arc<Mutex<HashMap<String, Arc<DapAdapterSession>>>>,
}

impl Default for DapManagerState {
    fn default() -> Self {
        Self::new()
    }
}

impl DapManagerState {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn workspace_key(workspace_root: Option<&str>) -> String {
        workspace_root
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|p| {
                if cfg!(target_os = "windows") {
                    p.replace('\\', "/").to_ascii_lowercase()
                } else {
                    p.to_string()
                }
            })
            .unwrap_or_else(|| "__global__".to_string())
    }

    pub fn load_overrides(db: &DatabaseState) -> HashMap<String, DapAdapterUserConfig> {
        if let Ok(Some(raw)) = db.get_preference(PREF_DAP_OVERRIDES) {
            if let Ok(parsed) = serde_json::from_str::<HashMap<String, DapAdapterUserConfig>>(&raw)
            {
                return parsed;
            }
        }
        HashMap::new()
    }

    pub fn save_override(
        &self,
        db: &DatabaseState,
        adapter_id: &str,
        config: DapAdapterUserConfig,
    ) -> Result<(), String> {
        let mut current = Self::load_overrides(db);
        current.insert(adapter_id.to_string(), config);
        let serialized = serde_json::to_string(&current)
            .map_err(|err| format!("Failed serializing debug adapter overrides: {err}"))?;
        db.set_preference(PREF_DAP_OVERRIDES, &serialized)
    }

    pub fn discover_adapters(
        &self,
        db: &DatabaseState,
        workspace_root: Option<&str>,
    ) -> Vec<DapAdapterDiscoveryInfo> {
        let overrides = Self::load_overrides(db);
        discover_debug_adapters(workspace_root, &overrides)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_session(
        &self,
        db: &DatabaseState,
        workspace_root: Option<&str>,
        launch_cfg: DapLaunchConfig,
        initial_breakpoints: HashMap<String, Vec<DapBreakpointSpec>>,
        sink: DapEventSink,
    ) -> Result<String, String> {
        if let Some(ws) = workspace_root.map(str::trim).filter(|s| !s.is_empty()) {
            validate_workspace_root(ws)?;
        }
        if launch_cfg.request.eq_ignore_ascii_case("launch") {
            let has_prog = launch_cfg
                .program
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            if !has_prog {
                return Err(
                    "Specify a program or script path before starting debugging.".to_string(),
                );
            }
        }

        let ws_key = Self::workspace_key(workspace_root);
        let adapters = self.discover_adapters(db, workspace_root);
        let adapter_info = adapters
            .into_iter()
            .find(|a| a.id == launch_cfg.adapter_id)
            .ok_or_else(|| format!("Unknown debug adapter '{}'.", launch_cfg.adapter_id))?;

        if !adapter_info.enabled {
            return Err(format!(
                "Debug adapter '{}' is disabled in Settings.",
                adapter_info.display_name
            ));
        }
        if !adapter_info.available {
            let hint = find_adapter_spec(&adapter_info.id)
                .map(|s| s.install_hint)
                .unwrap_or_default();
            return Err(format!(
                "Debug adapter '{}' was not found. Install it first: {}",
                adapter_info.display_name, hint
            ));
        }

        // Stop any existing session in this workspace first
        self.stop_session_for_workspace(workspace_root);

        let session_id = format!("dap-{}", Uuid::new_v4());
        let exec_cmd = adapter_info
            .resolved_executable
            .unwrap_or(adapter_info.command);

        let session = DapAdapterSession::start(
            session_id.clone(),
            ws_key.clone(),
            &exec_cmd,
            &adapter_info.args,
            workspace_root,
            &launch_cfg,
            &initial_breakpoints,
            sink,
        )?;

        if let Ok(mut guard) = self.sessions.lock() {
            guard.insert(ws_key, session);
        }
        Ok(session_id)
    }

    pub fn stop_session_for_workspace(&self, workspace_root: Option<&str>) {
        let ws_key = Self::workspace_key(workspace_root);
        let removed = if let Ok(mut guard) = self.sessions.lock() {
            guard.remove(&ws_key)
        } else {
            None
        };
        if let Some(session) = removed {
            session.shutdown();
        }
    }

    fn get_active_session(
        &self,
        workspace_root: Option<&str>,
    ) -> Result<Arc<DapAdapterSession>, String> {
        let ws_key = Self::workspace_key(workspace_root);
        self.sessions
            .lock()
            .map_err(|_| "DAP session lock poisoned".to_string())?
            .get(&ws_key)
            .cloned()
            .ok_or_else(|| "No active debug session running.".to_string())
    }

    pub fn set_breakpoints(
        &self,
        workspace_root: Option<&str>,
        source_path: &str,
        breakpoints: &[DapBreakpointSpec],
    ) -> Result<Vec<DapBreakpointResult>, String> {
        let session = self.get_active_session(workspace_root)?;
        session.set_breakpoints(source_path, breakpoints)
    }

    pub fn continue_execution(
        &self,
        workspace_root: Option<&str>,
        thread_id: i64,
    ) -> Result<(), String> {
        self.get_active_session(workspace_root)?
            .continue_execution(thread_id)
    }

    pub fn step_over(&self, workspace_root: Option<&str>, thread_id: i64) -> Result<(), String> {
        self.get_active_session(workspace_root)?
            .step_over(thread_id)
    }

    pub fn step_in(&self, workspace_root: Option<&str>, thread_id: i64) -> Result<(), String> {
        self.get_active_session(workspace_root)?.step_in(thread_id)
    }

    pub fn step_out(&self, workspace_root: Option<&str>, thread_id: i64) -> Result<(), String> {
        self.get_active_session(workspace_root)?.step_out(thread_id)
    }

    pub fn pause_execution(
        &self,
        workspace_root: Option<&str>,
        thread_id: i64,
    ) -> Result<(), String> {
        self.get_active_session(workspace_root)?
            .pause_execution(thread_id)
    }

    pub fn get_threads(&self, workspace_root: Option<&str>) -> Result<Vec<DapThread>, String> {
        self.get_active_session(workspace_root)?.get_threads()
    }

    pub fn get_stack_trace(
        &self,
        workspace_root: Option<&str>,
        thread_id: i64,
        levels: Option<i64>,
    ) -> Result<Vec<DapStackFrame>, String> {
        self.get_active_session(workspace_root)?
            .get_stack_trace(thread_id, levels)
    }

    pub fn get_scopes(
        &self,
        workspace_root: Option<&str>,
        frame_id: i64,
    ) -> Result<Vec<DapScope>, String> {
        self.get_active_session(workspace_root)?
            .get_scopes(frame_id)
    }

    pub fn get_variables(
        &self,
        workspace_root: Option<&str>,
        variables_reference: i64,
    ) -> Result<Vec<DapVariable>, String> {
        self.get_active_session(workspace_root)?
            .get_variables(variables_reference)
    }

    pub fn evaluate(
        &self,
        workspace_root: Option<&str>,
        expression: &str,
        frame_id: Option<i64>,
        context: Option<&str>,
    ) -> Result<DapEvaluateResult, String> {
        self.get_active_session(workspace_root)?
            .evaluate(expression, frame_id, context)
    }

    pub fn shutdown_all(&self) {
        let all: Vec<Arc<DapAdapterSession>> = if let Ok(mut guard) = self.sessions.lock() {
            guard.drain().map(|(_k, v)| v).collect()
        } else {
            Vec::new()
        };
        for session in all {
            session.shutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debugging::client::DapTestEvent;
    use std::fs;
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn runs_full_dap_session_lifecycle_against_mock_adapter() {
        let python = find_python_for_mock_dap();
        let Some(py_exe) = python else {
            return;
        };

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-dap-mock-{nanos}"));
        fs::create_dir_all(&dir).unwrap();

        let mock_adapter = dir.join("mock_dap_adapter.py");
        fs::write(
            &mock_adapter,
            r#"import json, sys

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        s = line.decode('ascii', errors='replace').strip()
        if not s:
            if 'content-length' in headers:
                break
            continue
        if ':' in s:
            k, v = s.split(':', 1)
            headers[k.strip().lower()] = v.strip()
    n = int(headers['content-length'])
    body = sys.stdin.buffer.read(n)
    return json.loads(body.decode('utf-8'))

seq = 1
def send(obj):
    global seq
    obj['seq'] = seq
    seq += 1
    raw = json.dumps(obj).encode('utf-8')
    hdr = f"Content-Length: {len(raw)}\r\n\r\n".encode('ascii')
    sys.stdout.buffer.write(hdr + raw)
    sys.stdout.buffer.flush()

program_path = "app.py"
while True:
    msg = read_msg()
    if msg is None:
        break
    cmd = msg.get('command')
    req_seq = msg.get('seq')
    args = msg.get('arguments') or {}
    if cmd == 'initialize':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"supportsConfigurationDoneRequest": True}})
    elif cmd == 'launch':
        program_path = args.get('program', 'app.py')
        send({"type": "event", "event": "initialized"})
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True})
    elif cmd == 'setBreakpoints':
        src = (args.get('source') or {}).get('path', program_path)
        bps = [{"id": idx + 1, "verified": True, "line": b["line"], "source": {"path": src}} for idx, b in enumerate(args.get('breakpoints') or [])]
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"breakpoints": bps}})
    elif cmd == 'setExceptionBreakpoints':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"breakpoints": []}})
    elif cmd == 'configurationDone':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True})
        send({"type": "event", "event": "output", "body": {"category": "stdout", "output": "Mock started\n"}})
        send({"type": "event", "event": "stopped", "body": {"reason": "breakpoint", "threadId": 1, "allThreadsStopped": True}})
    elif cmd == 'threads':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"threads": [{"id": 1, "name": "MainThread"}]}})
    elif cmd == 'stackTrace':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"stackFrames": [{"id": 10, "name": "compute", "source": {"name": "app.py", "path": program_path}, "line": 4, "column": 1}]}})
    elif cmd == 'scopes':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"scopes": [{"name": "Locals", "variablesReference": 100, "expensive": False}]}})
    elif cmd == 'variables':
        ref = args.get('variablesReference')
        vars_list = [{"name": "total", "value": "42", "type": "int", "variablesReference": 0}] if ref == 100 else []
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"variables": vars_list}})
    elif cmd == 'evaluate':
        expr = args.get('expression', '')
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"result": f"eval({expr})=42", "type": "str", "variablesReference": 0}})
    elif cmd in ('next', 'continue'):
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True, "body": {"allThreadsContinued": True}})
    elif cmd == 'disconnect':
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True})
        break
    else:
        send({"type": "response", "request_seq": req_seq, "command": cmd, "success": True})
"#,
        )
        .unwrap();

        let target_py = dir.join("app.py");
        fs::write(&target_py, "x = 1\ny = 2\nz = 3\ntotal = x + y + z\n").unwrap();

        let db = DatabaseState::open_in_memory().unwrap();
        let mgr = DapManagerState::new();
        let dir_str = dir.to_string_lossy().into_owned();
        mgr.save_override(
            &db,
            "python",
            DapAdapterUserConfig {
                enabled: true,
                command: Some(py_exe),
                args: Some(vec![mock_adapter.to_string_lossy().into_owned()]),
            },
        )
        .unwrap();

        let (tx, rx) = mpsc::channel::<DapTestEvent>();
        let mut initial_bps = HashMap::new();
        initial_bps.insert(
            target_py.to_string_lossy().into_owned(),
            vec![DapBreakpointSpec {
                line: 4,
                condition: None,
                hit_condition: None,
                log_message: None,
            }],
        );

        let sid = mgr
            .start_session(
                &db,
                Some(&dir_str),
                DapLaunchConfig {
                    session_name: Some("Mock Run".to_string()),
                    adapter_id: "python".to_string(),
                    request: "launch".to_string(),
                    program: Some(target_py.to_string_lossy().into_owned()),
                    args: vec![],
                    cwd: Some(dir_str.clone()),
                    stop_on_entry: Some(false),
                    host: None,
                    port: None,
                },
                initial_bps,
                DapEventSink::Channel(tx),
            )
            .expect("mock dap session starts");
        assert!(sid.starts_with("dap-"));

        // Wait for stopped event
        let mut saw_stopped = false;
        let mut saw_output = false;
        for _ in 0..20 {
            if let Ok(ev) = rx.recv_timeout(Duration::from_millis(250)) {
                match ev {
                    DapTestEvent::Stopped(st) => {
                        assert_eq!(st.reason, "breakpoint");
                        saw_stopped = true;
                        break;
                    }
                    DapTestEvent::Output(out) if out.output.contains("Mock started") => {
                        saw_output = true;
                    }
                    _ => {}
                }
            }
        }
        assert!(saw_stopped, "expected DAP stopped event");
        assert!(saw_output, "expected DAP stdout event");

        let threads = mgr.get_threads(Some(&dir_str)).unwrap();
        assert_eq!(threads[0].name, "MainThread");
        let frames = mgr.get_stack_trace(Some(&dir_str), 1, None).unwrap();
        assert_eq!(frames[0].name, "compute");
        assert_eq!(frames[0].line, 4);
        let scopes = mgr.get_scopes(Some(&dir_str), frames[0].id).unwrap();
        assert_eq!(scopes[0].name, "Locals");
        let vars = mgr
            .get_variables(Some(&dir_str), scopes[0].variables_reference)
            .unwrap();
        assert_eq!(vars[0].name, "total");
        assert_eq!(vars[0].value, "42");

        let eval = mgr
            .evaluate(Some(&dir_str), "total", Some(frames[0].id), Some("repl"))
            .unwrap();
        assert_eq!(eval.result, "eval(total)=42");

        mgr.step_over(Some(&dir_str), 1).unwrap();
        mgr.continue_execution(Some(&dir_str), 1).unwrap();
        mgr.stop_session_for_workspace(Some(&dir_str));
        let _ = fs::remove_dir_all(&dir);
    }

    fn find_python_for_mock_dap() -> Option<String> {
        let path_var = std::env::var_os("PATH")?;
        #[cfg(target_os = "windows")]
        let names = ["python.exe", "python3.exe"];
        #[cfg(not(target_os = "windows"))]
        let names = ["python3", "python"];
        for dir in std::env::split_paths(&path_var) {
            for name in names {
                let cand = dir.join(name);
                if cand.is_file() {
                    return Some(cand.to_string_lossy().into_owned());
                }
            }
        }
        None
    }
}

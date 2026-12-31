use crate::debugging::protocol::{
    read_dap_message, write_dap_message, DapBreakpointResult, DapBreakpointSpec, DapEvaluateResult,
    DapLaunchConfig, DapScope, DapStackFrame, DapThread, DapVariable, DapWireMessage,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::BufReader;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapSessionStatusEvent {
    pub session_id: String,
    pub workspace_key: String,
    pub adapter_id: String,
    pub status: String, // "starting" | "running" | "paused" | "stopped" | "error"
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapStoppedEvent {
    pub session_id: String,
    pub workspace_key: String,
    pub reason: String,
    pub description: Option<String>,
    pub thread_id: Option<i64>,
    pub all_threads_stopped: bool,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapContinuedEvent {
    pub session_id: String,
    pub workspace_key: String,
    pub thread_id: Option<i64>,
    pub all_threads_continued: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapOutputEvent {
    pub session_id: String,
    pub workspace_key: String,
    pub category: String,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DapTerminatedEvent {
    pub session_id: String,
    pub workspace_key: String,
    pub exit_code: Option<i64>,
}

#[derive(Debug, Clone)]
pub enum DapEventSink {
    Tauri(AppHandle),
    #[cfg_attr(not(test), allow(dead_code))]
    Channel(mpsc::Sender<DapTestEvent>),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum DapTestEvent {
    Status(DapSessionStatusEvent),
    Stopped(DapStoppedEvent),
    Continued(DapContinuedEvent),
    Output(DapOutputEvent),
    Terminated(DapTerminatedEvent),
}

impl DapEventSink {
    pub fn emit_status(&self, payload: DapSessionStatusEvent) {
        match self {
            DapEventSink::Tauri(app) => {
                let _ = app.emit("dap://status", payload);
            }
            DapEventSink::Channel(tx) => {
                let _ = tx.send(DapTestEvent::Status(payload));
            }
        }
    }

    pub fn emit_stopped(&self, payload: DapStoppedEvent) {
        match self {
            DapEventSink::Tauri(app) => {
                let _ = app.emit("dap://stopped", payload);
            }
            DapEventSink::Channel(tx) => {
                let _ = tx.send(DapTestEvent::Stopped(payload));
            }
        }
    }

    pub fn emit_continued(&self, payload: DapContinuedEvent) {
        match self {
            DapEventSink::Tauri(app) => {
                let _ = app.emit("dap://continued", payload);
            }
            DapEventSink::Channel(tx) => {
                let _ = tx.send(DapTestEvent::Continued(payload));
            }
        }
    }

    pub fn emit_output(&self, payload: DapOutputEvent) {
        match self {
            DapEventSink::Tauri(app) => {
                let _ = app.emit("dap://output", payload);
            }
            DapEventSink::Channel(tx) => {
                let _ = tx.send(DapTestEvent::Output(payload));
            }
        }
    }

    pub fn emit_terminated(&self, payload: DapTerminatedEvent) {
        match self {
            DapEventSink::Tauri(app) => {
                let _ = app.emit("dap://terminated", payload);
            }
            DapEventSink::Channel(tx) => {
                let _ = tx.send(DapTestEvent::Terminated(payload));
            }
        }
    }
}

type PendingDapMap = Arc<Mutex<HashMap<i64, mpsc::Sender<Result<Value, String>>>>>;

pub struct DapAdapterSession {
    pub session_id: String,
    pub workspace_key: String,
    pub adapter_id: String,
    next_seq: AtomicI64,
    writer: Arc<Mutex<Option<std::process::ChildStdin>>>,
    pending: PendingDapMap,
    child: Arc<Mutex<Option<Child>>>,
    initialized_gate: Arc<(Mutex<bool>, Condvar)>,
    terminated: Arc<AtomicBool>,
    sink: DapEventSink,
}

impl DapAdapterSession {
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        session_id: String,
        workspace_key: String,
        command: &str,
        args: &[String],
        workspace_root: Option<&str>,
        launch_cfg: &DapLaunchConfig,
        initial_breakpoints: &HashMap<String, Vec<DapBreakpointSpec>>,
        sink: DapEventSink,
    ) -> Result<Arc<Self>, String> {
        let mut cmd = Command::new(command);
        cmd.args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let cwd_str = launch_cfg
            .cwd
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or(workspace_root);
        if let Some(dir) = cwd_str {
            let p = Path::new(dir);
            if p.is_dir() {
                cmd.current_dir(p);
            }
        }

        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        sink.emit_status(DapSessionStatusEvent {
            session_id: session_id.clone(),
            workspace_key: workspace_key.clone(),
            adapter_id: launch_cfg.adapter_id.clone(),
            status: "starting".to_string(),
            message: Some(format!(
                "Starting {} debug adapter...",
                launch_cfg.adapter_id
            )),
        });

        let mut child = cmd.spawn().map_err(|err| {
            let msg = format!("Failed starting debug adapter '{}': {err}", command);
            sink.emit_status(DapSessionStatusEvent {
                session_id: session_id.clone(),
                workspace_key: workspace_key.clone(),
                adapter_id: launch_cfg.adapter_id.clone(),
                status: "error".to_string(),
                message: Some(msg.clone()),
            });
            msg
        })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed capturing debug adapter stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed capturing debug adapter stdout".to_string())?;
        let stderr = child.stderr.take();

        let pending: PendingDapMap = Arc::new(Mutex::new(HashMap::new()));
        let initialized_gate = Arc::new((Mutex::new(false), Condvar::new()));
        let terminated = Arc::new(AtomicBool::new(false));
        let writer = Arc::new(Mutex::new(Some(stdin)));

        let session = Arc::new(Self {
            session_id: session_id.clone(),
            workspace_key: workspace_key.clone(),
            adapter_id: launch_cfg.adapter_id.clone(),
            next_seq: AtomicI64::new(1),
            writer: Arc::clone(&writer),
            pending: Arc::clone(&pending),
            child: Arc::new(Mutex::new(Some(child))),
            initialized_gate: Arc::clone(&initialized_gate),
            terminated: Arc::clone(&terminated),
            sink: sink.clone(),
        });

        // Background stdout DAP reader
        let reader_session = Arc::clone(&session);
        std::thread::spawn(move || {
            let mut buf_reader = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_dap_message(&mut buf_reader) {
                reader_session.handle_wire_message(msg);
            }
            reader_session.mark_terminated(None);
        });

        // Background stderr reader
        if let Some(err_pipe) = stderr {
            let err_sink = sink.clone();
            let sid = session_id.clone();
            let wsk = workspace_key.clone();
            std::thread::spawn(move || {
                use std::io::BufRead;
                let reader = BufReader::new(err_pipe);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        err_sink.emit_output(DapOutputEvent {
                            session_id: sid.clone(),
                            workspace_key: wsk.clone(),
                            category: "stderr".to_string(),
                            output: format!("{trimmed}\n"),
                        });
                    }
                }
            });
        }

        // 1. DAP initialize
        let init_args = json!({
            "clientID": "sutra",
            "clientName": "SUTRA",
            "adapterID": launch_cfg.adapter_id,
            "pathFormat": "path",
            "linesStartAt1": true,
            "columnsStartAt1": true,
            "supportsVariableType": true,
            "supportsRunInTerminalRequest": false,
        });
        session.send_request("initialize", init_args, Duration::from_secs(15))?;

        // 2. Dispatch launch/attach concurrently so adapters that emit `initialized`
        //    before replying to `launch` (such as debugpy) do not deadlock.
        let req_kind = if launch_cfg.request.eq_ignore_ascii_case("attach") {
            "attach"
        } else {
            "launch"
        };
        let mut launch_args = serde_json::Map::new();
        if let Some(prog) = launch_cfg
            .program
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            launch_args.insert("program".to_string(), json!(prog));
        }
        if !launch_cfg.args.is_empty() {
            launch_args.insert("args".to_string(), json!(launch_cfg.args));
        }
        if let Some(dir) = cwd_str {
            launch_args.insert("cwd".to_string(), json!(dir));
        }
        if let Some(soe) = launch_cfg.stop_on_entry {
            launch_args.insert("stopOnEntry".to_string(), json!(soe));
        }
        if let Some(host) = launch_cfg
            .host
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            launch_args.insert("host".to_string(), json!(host));
        }
        if let Some(port) = launch_cfg.port {
            launch_args.insert("port".to_string(), json!(port));
        }
        if launch_cfg.adapter_id == "python" {
            launch_args.insert("console".to_string(), json!("internalConsole"));
            launch_args.insert("justMyCode".to_string(), json!(true));
        }

        let launch_rx = session.send_request_async(req_kind, Value::Object(launch_args))?;

        // 3. Wait for `initialized` event (or early launch failure)
        session.wait_for_initialized(&launch_rx, Duration::from_secs(15))?;

        // 4. Configure initial breakpoints + exception filters + configurationDone
        for (src_path, bps) in initial_breakpoints {
            let _ = session.set_breakpoints(src_path, bps);
        }
        let _ = session.send_request(
            "setExceptionBreakpoints",
            json!({ "filters": [] }),
            Duration::from_secs(5),
        );
        session.send_request("configurationDone", json!({}), Duration::from_secs(10))?;

        // 5. Ensure launch/attach completed cleanly
        match launch_rx.recv_timeout(Duration::from_secs(15)) {
            Ok(Ok(_)) => {}
            Ok(Err(err)) => {
                session.shutdown();
                return Err(err);
            }
            Err(_) => {
                session.shutdown();
                return Err(format!(
                    "Timed out waiting for DAP '{req_kind}' acknowledgement."
                ));
            }
        }

        sink.emit_status(DapSessionStatusEvent {
            session_id: session.session_id.clone(),
            workspace_key: session.workspace_key.clone(),
            adapter_id: session.adapter_id.clone(),
            status: "running".to_string(),
            message: Some("Debug session running".to_string()),
        });

        Ok(session)
    }

    fn handle_wire_message(&self, msg: DapWireMessage) {
        match msg {
            DapWireMessage::Response {
                request_seq,
                command,
                success,
                message,
                body,
            } => {
                if let Ok(mut guard) = self.pending.lock() {
                    if let Some(tx) = guard.remove(&request_seq) {
                        let res = if success {
                            Ok(body.unwrap_or(Value::Null))
                        } else {
                            Err(message.unwrap_or_else(|| format!("DAP '{command}' failed.")))
                        };
                        let _ = tx.send(res);
                    }
                }
            }
            DapWireMessage::Event { event, body } => {
                let body_val = body.unwrap_or(Value::Null);
                match event.as_str() {
                    "initialized" => {
                        let (lock, cvar) = &*self.initialized_gate;
                        if let Ok(mut ready) = lock.lock() {
                            *ready = true;
                            cvar.notify_all();
                        }
                    }
                    "stopped" => {
                        let reason = body_val
                            .get("reason")
                            .and_then(|v| v.as_str())
                            .unwrap_or("pause")
                            .to_string();
                        let description = body_val
                            .get("description")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        let thread_id = body_val.get("threadId").and_then(|v| v.as_i64());
                        let all_threads_stopped = body_val
                            .get("allThreadsStopped")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true);
                        let text = body_val
                            .get("text")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);

                        self.sink.emit_status(DapSessionStatusEvent {
                            session_id: self.session_id.clone(),
                            workspace_key: self.workspace_key.clone(),
                            adapter_id: self.adapter_id.clone(),
                            status: "paused".to_string(),
                            message: Some(format!("Paused ({reason})")),
                        });
                        self.sink.emit_stopped(DapStoppedEvent {
                            session_id: self.session_id.clone(),
                            workspace_key: self.workspace_key.clone(),
                            reason,
                            description,
                            thread_id,
                            all_threads_stopped,
                            text,
                        });
                    }
                    "continued" => {
                        let thread_id = body_val.get("threadId").and_then(|v| v.as_i64());
                        let all_threads_continued = body_val
                            .get("allThreadsContinued")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(true);
                        self.sink.emit_status(DapSessionStatusEvent {
                            session_id: self.session_id.clone(),
                            workspace_key: self.workspace_key.clone(),
                            adapter_id: self.adapter_id.clone(),
                            status: "running".to_string(),
                            message: Some("Running".to_string()),
                        });
                        self.sink.emit_continued(DapContinuedEvent {
                            session_id: self.session_id.clone(),
                            workspace_key: self.workspace_key.clone(),
                            thread_id,
                            all_threads_continued,
                        });
                    }
                    "output" => {
                        let category = body_val
                            .get("category")
                            .and_then(|v| v.as_str())
                            .unwrap_or("console")
                            .to_string();
                        let output = body_val
                            .get("output")
                            .and_then(|v| v.as_str())
                            .unwrap_or_default()
                            .to_string();
                        if !output.is_empty() {
                            self.sink.emit_output(DapOutputEvent {
                                session_id: self.session_id.clone(),
                                workspace_key: self.workspace_key.clone(),
                                category,
                                output,
                            });
                        }
                    }
                    "exited" => {
                        let code = body_val.get("exitCode").and_then(|v| v.as_i64());
                        self.sink.emit_output(DapOutputEvent {
                            session_id: self.session_id.clone(),
                            workspace_key: self.workspace_key.clone(),
                            category: "console".to_string(),
                            output: format!(
                                "Target exited{}.\n",
                                code.map(|c| format!(" with code {c}")).unwrap_or_default()
                            ),
                        });
                    }
                    "terminated" => {
                        self.mark_terminated(None);
                    }
                    _ => {}
                }
            }
            DapWireMessage::ReverseRequest { seq, command, .. } => {
                // Reply unsupported cleanly so the adapter does not stall waiting
                let reply = json!({
                    "seq": self.next_seq.fetch_add(1, Ordering::Relaxed),
                    "type": "response",
                    "request_seq": seq,
                    "command": command,
                    "success": false,
                    "message": format!("SUTRA DAP client does not support reverse request '{command}'.")
                });
                if let Ok(mut guard) = self.writer.lock() {
                    if let Some(ref mut stdin) = *guard {
                        let _ = write_dap_message(stdin, &reply);
                    }
                }
            }
        }
    }

    fn mark_terminated(&self, exit_code: Option<i64>) {
        if self.terminated.swap(true, Ordering::SeqCst) {
            return;
        }
        let (lock, cvar) = &*self.initialized_gate;
        if let Ok(mut ready) = lock.lock() {
            *ready = true;
            cvar.notify_all();
        }
        if let Ok(mut guard) = self.pending.lock() {
            for (_seq, tx) in guard.drain() {
                let _ = tx.send(Err("Debug adapter terminated.".to_string()));
            }
        }
        self.sink.emit_status(DapSessionStatusEvent {
            session_id: self.session_id.clone(),
            workspace_key: self.workspace_key.clone(),
            adapter_id: self.adapter_id.clone(),
            status: "stopped".to_string(),
            message: Some("Debug session ended".to_string()),
        });
        self.sink.emit_terminated(DapTerminatedEvent {
            session_id: self.session_id.clone(),
            workspace_key: self.workspace_key.clone(),
            exit_code,
        });
    }

    fn wait_for_initialized(
        &self,
        launch_rx: &mpsc::Receiver<Result<Value, String>>,
        timeout: Duration,
    ) -> Result<(), String> {
        let deadline = Instant::now() + timeout;
        let (lock, cvar) = &*self.initialized_gate;
        loop {
            if let Ok(ready) = lock.lock() {
                if *ready {
                    return Ok(());
                }
                if self.terminated.load(Ordering::Relaxed) {
                    return Err(
                        "Debug adapter exited before completing initialization.".to_string()
                    );
                }
                if let Ok(Err(err)) = launch_rx.try_recv() {
                    return Err(err);
                }
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(
                        "Timed out waiting for debug adapter 'initialized' event.".to_string()
                    );
                }
                let (_guard, _) = cvar
                    .wait_timeout(ready, remaining.min(Duration::from_millis(80)))
                    .map_err(|_| "DAP initialized wait interrupted".to_string())?;
            } else {
                return Err("DAP lock poisoned".to_string());
            }
        }
    }

    fn send_request_async(
        &self,
        command: &str,
        arguments: Value,
    ) -> Result<mpsc::Receiver<Result<Value, String>>, String> {
        if self.terminated.load(Ordering::Relaxed) {
            return Err("Debug session has already terminated.".to_string());
        }
        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        if let Ok(mut guard) = self.pending.lock() {
            guard.insert(seq, tx);
        }
        let payload = json!({
            "seq": seq,
            "type": "request",
            "command": command,
            "arguments": arguments,
        });
        let write_res = if let Ok(mut guard) = self.writer.lock() {
            if let Some(ref mut stdin) = *guard {
                write_dap_message(stdin, &payload)
            } else {
                Err("Debug adapter stdin closed.".to_string())
            }
        } else {
            Err("Debug adapter writer lock poisoned.".to_string())
        };
        if let Err(e) = write_res {
            if let Ok(mut guard) = self.pending.lock() {
                guard.remove(&seq);
            }
            return Err(e);
        }
        Ok(rx)
    }

    pub fn send_request(
        &self,
        command: &str,
        arguments: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let rx = self.send_request_async(command, arguments)?;
        rx.recv_timeout(timeout)
            .map_err(|_| format!("Timed out waiting for DAP '{command}' response."))?
    }

    pub fn set_breakpoints(
        &self,
        source_path: &str,
        breakpoints: &[DapBreakpointSpec],
    ) -> Result<Vec<DapBreakpointResult>, String> {
        let bp_json: Vec<Value> = breakpoints
            .iter()
            .map(|b| {
                let mut obj = serde_json::Map::new();
                obj.insert("line".to_string(), json!(b.line));
                if let Some(ref c) = b.condition {
                    if !c.trim().is_empty() {
                        obj.insert("condition".to_string(), json!(c));
                    }
                }
                if let Some(ref hc) = b.hit_condition {
                    if !hc.trim().is_empty() {
                        obj.insert("hitCondition".to_string(), json!(hc));
                    }
                }
                if let Some(ref lm) = b.log_message {
                    if !lm.trim().is_empty() {
                        obj.insert("logMessage".to_string(), json!(lm));
                    }
                }
                Value::Object(obj)
            })
            .collect();

        let body = self.send_request(
            "setBreakpoints",
            json!({
                "source": { "path": source_path },
                "breakpoints": bp_json,
                "sourceModified": false,
            }),
            Duration::from_secs(10),
        )?;

        let out = body
            .get("breakpoints")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|b| DapBreakpointResult {
                        id: b.get("id").and_then(|v| v.as_i64()),
                        verified: b.get("verified").and_then(|v| v.as_bool()).unwrap_or(false),
                        line: b.get("line").and_then(|v| v.as_i64()),
                        message: b
                            .get("message")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string),
                        source_path: b
                            .get("source")
                            .and_then(|s| s.get("path"))
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string)
                            .or_else(|| Some(source_path.to_string())),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    pub fn continue_execution(&self, thread_id: i64) -> Result<(), String> {
        self.send_request(
            "continue",
            json!({ "threadId": thread_id }),
            Duration::from_secs(10),
        )?;
        self.sink.emit_status(DapSessionStatusEvent {
            session_id: self.session_id.clone(),
            workspace_key: self.workspace_key.clone(),
            adapter_id: self.adapter_id.clone(),
            status: "running".to_string(),
            message: Some("Running".to_string()),
        });
        Ok(())
    }

    pub fn step_over(&self, thread_id: i64) -> Result<(), String> {
        self.send_request(
            "next",
            json!({ "threadId": thread_id }),
            Duration::from_secs(10),
        )?;
        Ok(())
    }

    pub fn step_in(&self, thread_id: i64) -> Result<(), String> {
        self.send_request(
            "stepIn",
            json!({ "threadId": thread_id }),
            Duration::from_secs(10),
        )?;
        Ok(())
    }

    pub fn step_out(&self, thread_id: i64) -> Result<(), String> {
        self.send_request(
            "stepOut",
            json!({ "threadId": thread_id }),
            Duration::from_secs(10),
        )?;
        Ok(())
    }

    pub fn pause_execution(&self, thread_id: i64) -> Result<(), String> {
        self.send_request(
            "pause",
            json!({ "threadId": thread_id }),
            Duration::from_secs(10),
        )?;
        Ok(())
    }

    pub fn get_threads(&self) -> Result<Vec<DapThread>, String> {
        let body = self.send_request("threads", json!({}), Duration::from_secs(10))?;
        let out = body
            .get("threads")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        let id = t.get("id")?.as_i64()?;
                        let name = t
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Thread")
                            .to_string();
                        Some(DapThread { id, name })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    pub fn get_stack_trace(
        &self,
        thread_id: i64,
        levels: Option<i64>,
    ) -> Result<Vec<DapStackFrame>, String> {
        let body = self.send_request(
            "stackTrace",
            json!({
                "threadId": thread_id,
                "startFrame": 0,
                "levels": levels.unwrap_or(50),
            }),
            Duration::from_secs(10),
        )?;
        let out = body
            .get("stackFrames")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|f| {
                        let id = f.get("id")?.as_i64()?;
                        let name = f
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("<frame>")
                            .to_string();
                        let source_path = f
                            .get("source")
                            .and_then(|s| s.get("path"))
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        let source_name = f
                            .get("source")
                            .and_then(|s| s.get("name"))
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        let line = f.get("line").and_then(|v| v.as_i64()).unwrap_or(1);
                        let column = f.get("column").and_then(|v| v.as_i64()).unwrap_or(1);
                        Some(DapStackFrame {
                            id,
                            name,
                            source_path,
                            source_name,
                            line,
                            column,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    pub fn get_scopes(&self, frame_id: i64) -> Result<Vec<DapScope>, String> {
        let body = self.send_request(
            "scopes",
            json!({ "frameId": frame_id }),
            Duration::from_secs(10),
        )?;
        let out = body
            .get("scopes")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| {
                        let name = s.get("name")?.as_str()?.to_string();
                        let variables_reference = s
                            .get("variablesReference")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        let expensive = s
                            .get("expensive")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        Some(DapScope {
                            name,
                            variables_reference,
                            expensive,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    pub fn get_variables(&self, variables_reference: i64) -> Result<Vec<DapVariable>, String> {
        let body = self.send_request(
            "variables",
            json!({ "variablesReference": variables_reference }),
            Duration::from_secs(10),
        )?;
        let out = body
            .get("variables")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| {
                        let name = v.get("name")?.as_str()?.to_string();
                        let value = v
                            .get("value")
                            .and_then(|x| x.as_str())
                            .unwrap_or_default()
                            .to_string();
                        let var_type = v
                            .get("type")
                            .and_then(|x| x.as_str())
                            .map(ToString::to_string);
                        let variables_reference = v
                            .get("variablesReference")
                            .and_then(|x| x.as_i64())
                            .unwrap_or(0);
                        let evaluate_name = v
                            .get("evaluateName")
                            .and_then(|x| x.as_str())
                            .map(ToString::to_string);
                        Some(DapVariable {
                            name,
                            value,
                            var_type,
                            variables_reference,
                            evaluate_name,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(out)
    }

    pub fn evaluate(
        &self,
        expression: &str,
        frame_id: Option<i64>,
        context: Option<&str>,
    ) -> Result<DapEvaluateResult, String> {
        let mut args = serde_json::Map::new();
        args.insert("expression".to_string(), json!(expression));
        if let Some(fid) = frame_id {
            args.insert("frameId".to_string(), json!(fid));
        }
        args.insert("context".to_string(), json!(context.unwrap_or("repl")));

        let body = self.send_request("evaluate", Value::Object(args), Duration::from_secs(10))?;
        Ok(DapEvaluateResult {
            result: body
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            var_type: body
                .get("type")
                .and_then(|v| v.as_str())
                .map(ToString::to_string),
            variables_reference: body
                .get("variablesReference")
                .and_then(|v| v.as_i64())
                .unwrap_or(0),
        })
    }

    pub fn shutdown(&self) {
        if !self.terminated.load(Ordering::Relaxed) {
            let _ = self.send_request(
                "disconnect",
                json!({ "restart": false, "terminateDebuggee": true }),
                Duration::from_secs(2),
            );
        }
        if let Ok(mut guard) = self.writer.lock() {
            *guard = None;
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        self.mark_terminated(None);
    }
}

impl Drop for DapAdapterSession {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

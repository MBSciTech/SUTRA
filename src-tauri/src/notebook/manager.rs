use crate::notebook::discovery::discover_notebook_environment;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const JUPYTER_BRIDGE_PY: &str = include_str!("kernel_bridge.py");

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KernelStatusEvent {
    pub session_key: String,
    pub status: String,
    pub kernel_name: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookExecutionEvent {
    pub session_key: String,
    pub kind: String,
    pub request_id: String,
    pub cell_id: String,
    pub output: Option<serde_json::Value>,
    pub execution_count: Option<i64>,
    pub status: Option<String>,
    pub error: Option<String>,
    pub wait: Option<bool>,
}

struct ManagedKernelSession {
    child: Child,
    stdin: ChildStdin,
    bridge_script_path: PathBuf,
    kernel_name: String,
    status: String,
}

impl ManagedKernelSession {
    fn send_command(&mut self, payload: &serde_json::Value) -> Result<(), String> {
        let mut line = serde_json::to_string(payload)
            .map_err(|err| format!("Failed to serialize kernel command: {err}"))?;
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .map_err(|err| format!("Failed to write to kernel bridge: {err}"))?;
        self.stdin
            .flush()
            .map_err(|err| format!("Failed to flush kernel command: {err}"))?;
        Ok(())
    }
}

#[derive(Clone)]
pub struct NotebookManagerState {
    sessions: Arc<Mutex<HashMap<String, ManagedKernelSession>>>,
}

impl NotebookManagerState {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn start_kernel(
        &self,
        app: AppHandle,
        session_key: &str,
        kernel_name: &str,
        python_executable: Option<String>,
        cwd: Option<String>,
    ) -> Result<(), String> {
        self.stop_kernel(session_key);

        let env_status = discover_notebook_environment(cwd.as_deref());
        let bridge_py = env_status.bridge_python.ok_or_else(|| {
            if env_status.guidance.is_empty() {
                "Jupyter kernel runtime (jupyter_client + ipykernel) is not available.".to_string()
            } else {
                env_status.guidance.join(" ")
            }
        })?;

        let temp_script = std::env::temp_dir().join(format!(
            "sutra-jupyter-bridge-{}-{}.py",
            std::process::id(),
            sanitize_filename_fragment(session_key)
        ));
        std::fs::write(&temp_script, JUPYTER_BRIDGE_PY)
            .map_err(|err| format!("Failed to stage kernel bridge script: {err}"))?;

        let mut cmd = Command::new(&bridge_py);
        cmd.arg("-u").arg(&temp_script);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd
            .spawn()
            .map_err(|err| format!("Failed to spawn Jupyter bridge process: {err}"))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Kernel bridge stdin unavailable.".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Kernel bridge stdout unavailable.".to_string())?;
        let stderr = child.stderr.take();

        let mut session = ManagedKernelSession {
            child,
            stdin,
            bridge_script_path: temp_script.clone(),
            kernel_name: kernel_name.to_string(),
            status: "starting".to_string(),
        };

        let start_cmd = serde_json::json!({
            "type": "start",
            "kernelName": kernel_name,
            "pythonExecutable": python_executable,
            "preferPythonExec": kernel_name.starts_with("python-env:"),
            "cwd": cwd,
        });
        session.send_command(&start_cmd)?;

        {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "Notebook kernel lock poisoned".to_string())?;
            guard.insert(session_key.to_string(), session);
        }

        let _ = app.emit(
            "notebook://kernel-status",
            KernelStatusEvent {
                session_key: session_key.to_string(),
                status: "starting".to_string(),
                kernel_name: Some(kernel_name.to_string()),
                message: None,
            },
        );

        let sessions_arc = Arc::clone(&self.sessions);
        let key_clone = session_key.to_string();
        let app_clone = app.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
                    continue;
                };
                let ev_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
                match ev_type {
                    "status" => {
                        let status = val
                            .get("status")
                            .and_then(|v| v.as_str())
                            .unwrap_or("idle")
                            .to_string();
                        let message = val
                            .get("message")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        let kname = val
                            .get("kernelName")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        if let Ok(mut guard) = sessions_arc.lock() {
                            if let Some(sess) = guard.get_mut(&key_clone) {
                                sess.status = status.clone();
                            }
                        }
                        let _ = app_clone.emit(
                            "notebook://kernel-status",
                            KernelStatusEvent {
                                session_key: key_clone.clone(),
                                status,
                                kernel_name: kname,
                                message,
                            },
                        );
                    }
                    "output" => {
                        let request_id = val
                            .get("requestId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let cell_id = val
                            .get("cellId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let output = val.get("output").cloned();
                        let _ = app_clone.emit(
                            "notebook://execution-event",
                            NotebookExecutionEvent {
                                session_key: key_clone.clone(),
                                kind: "output".to_string(),
                                request_id,
                                cell_id,
                                output,
                                execution_count: None,
                                status: None,
                                error: None,
                                wait: None,
                            },
                        );
                    }
                    "clear_output" => {
                        let request_id = val
                            .get("requestId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let cell_id = val
                            .get("cellId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let wait = val.get("wait").and_then(|v| v.as_bool());
                        let _ = app_clone.emit(
                            "notebook://execution-event",
                            NotebookExecutionEvent {
                                session_key: key_clone.clone(),
                                kind: "clear_output".to_string(),
                                request_id,
                                cell_id,
                                output: None,
                                execution_count: None,
                                status: None,
                                error: None,
                                wait,
                            },
                        );
                    }
                    "execute_reply" => {
                        let request_id = val
                            .get("requestId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let cell_id = val
                            .get("cellId")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let status = val
                            .get("status")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        let execution_count = val.get("executionCount").and_then(|v| v.as_i64());
                        let error = val
                            .get("error")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string);
                        let _ = app_clone.emit(
                            "notebook://execution-event",
                            NotebookExecutionEvent {
                                session_key: key_clone.clone(),
                                kind: "execute_reply".to_string(),
                                request_id,
                                cell_id,
                                output: None,
                                execution_count,
                                status,
                                error,
                                wait: None,
                            },
                        );
                    }
                    "fatal" | "error" => {
                        let message = val
                            .get("message")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Kernel bridge error.")
                            .to_string();
                        let _ = app_clone.emit(
                            "notebook://kernel-status",
                            KernelStatusEvent {
                                session_key: key_clone.clone(),
                                status: "error".to_string(),
                                kernel_name: None,
                                message: Some(message),
                            },
                        );
                    }
                    _ => {}
                }
            }

            // Bridge process ended cleanly or crashed
            let removed = if let Ok(mut guard) = sessions_arc.lock() {
                guard.remove(&key_clone)
            } else {
                None
            };
            if let Some(mut sess) = removed {
                let _ = sess.child.wait();
                let _ = std::fs::remove_file(&sess.bridge_script_path);
                if sess.status != "stopped" {
                    let _ = app_clone.emit(
                        "notebook://kernel-status",
                        KernelStatusEvent {
                            session_key: key_clone,
                            status: "stopped".to_string(),
                            kernel_name: Some(sess.kernel_name),
                            message: Some("Kernel process exited.".to_string()),
                        },
                    );
                }
            }
        });

        if let Some(err_stream) = stderr {
            let key_err = session_key.to_string();
            let app_err = app;
            std::thread::spawn(move || {
                let reader = BufReader::new(err_stream);
                for line in reader.lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        let _ = app_err.emit(
                            "notebook://kernel-log",
                            serde_json::json!({
                                "sessionKey": key_err,
                                "line": line,
                            }),
                        );
                    }
                }
            });
        }

        Ok(())
    }

    pub fn execute_cell(
        &self,
        session_key: &str,
        request_id: &str,
        cell_id: &str,
        code: &str,
    ) -> Result<(), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Notebook kernel lock poisoned".to_string())?;
        let sess = guard.get_mut(session_key).ok_or_else(|| {
            "No active kernel for this notebook. Select and start a kernel first.".to_string()
        })?;
        sess.send_command(&serde_json::json!({
            "type": "execute",
            "requestId": request_id,
            "cellId": cell_id,
            "code": code,
        }))
    }

    pub fn interrupt_kernel(&self, session_key: &str) -> Result<(), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Notebook kernel lock poisoned".to_string())?;
        let sess = guard
            .get_mut(session_key)
            .ok_or_else(|| "No active kernel to interrupt.".to_string())?;
        sess.send_command(&serde_json::json!({ "type": "interrupt" }))
    }

    pub fn restart_kernel(&self, session_key: &str) -> Result<(), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Notebook kernel lock poisoned".to_string())?;
        let sess = guard
            .get_mut(session_key)
            .ok_or_else(|| "No active kernel to restart.".to_string())?;
        sess.send_command(&serde_json::json!({ "type": "restart" }))
    }

    pub fn stop_kernel(&self, session_key: &str) {
        let removed = if let Ok(mut guard) = self.sessions.lock() {
            guard.remove(session_key)
        } else {
            None
        };
        if let Some(mut sess) = removed {
            sess.status = "stopped".to_string();
            let _ = sess.send_command(&serde_json::json!({ "type": "shutdown" }));
            let _ = sess.child.kill();
            let _ = sess.child.wait();
            let _ = std::fs::remove_file(&sess.bridge_script_path);
        }
    }

    pub fn snapshot_kernel_states(&self) -> Vec<(String, String, String)> {
        self.sessions
            .lock()
            .map(|guard| {
                guard
                    .iter()
                    .map(|(k, s)| (k.clone(), s.kernel_name.clone(), s.status.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn shutdown_all(&self) {
        let keys: Vec<String> = if let Ok(guard) = self.sessions.lock() {
            guard.keys().cloned().collect()
        } else {
            Vec::new()
        };
        for key in keys {
            self.stop_kernel(&key);
        }
    }
}

fn sanitize_filename_fragment(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(40)
        .collect()
}

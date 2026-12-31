use crate::ai::credentials::redact_sensitive_text;
use crate::ai::types::AgentTerminalOutputEvent;
use crate::terminal::pty::{drain_utf8_streaming, validate_working_directory};
use crate::terminal::shells::discover_shells;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use uuid::Uuid;

const MAX_CAPTURED_OUTPUT_BYTES: usize = 256 * 1024;

const SENSITIVE_ENV_VARS: &[&str] = &[
    "GEMINI_API_KEY",
    "GOOGLE_API_KEY",
    "OPENAI_API_KEY",
    "ANTHROPIC_API_KEY",
    "KAGGLE_KEY",
    "KAGGLE_USERNAME",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "GITHUB_TOKEN",
    "GH_TOKEN",
    "NPM_TOKEN",
    "PYPI_TOKEN",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedProcessSnapshot {
    pub process_id: String,
    pub command: String,
    pub cwd: String,
    pub status: String, // "running" | "completed" | "failed" | "timed_out" | "killed"
    pub exit_code: Option<i32>,
    pub output: String,
    pub truncated: bool,
    pub duration_ms: u64,
}

struct ManagedProcessEntry {
    command: String,
    cwd: String,
    status: String,
    exit_code: Option<i32>,
    output_buf: String,
    truncated: bool,
    started: Instant,
    finished_ms: Option<u64>,
    killer: Option<Box<dyn ChildKiller + Send + Sync>>,
}

#[derive(Clone)]
pub struct AgentTerminalRunner {
    processes: Arc<Mutex<HashMap<String, Arc<Mutex<ManagedProcessEntry>>>>>,
}

impl Default for AgentTerminalRunner {
    fn default() -> Self {
        Self::new()
    }
}

pub fn strip_ansi_escape_codes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if ch != '\r' {
            out.push(ch);
        }
    }
    out
}

fn build_shell_command_invocation(raw_command: &str) -> (String, Vec<String>) {
    let shells = discover_shells();
    let default_shell = shells.iter().find(|s| s.is_default).or(shells.first());

    #[cfg(windows)]
    {
        if let Some(sh) = default_shell {
            let lower = sh.id.to_ascii_lowercase();
            if lower.contains("pwsh") || lower.contains("powershell") {
                return (
                    sh.executable.clone(),
                    vec![
                        "-NoProfile".to_string(),
                        "-NonInteractive".to_string(),
                        "-Command".to_string(),
                        raw_command.to_string(),
                    ],
                );
            }
            if lower.contains("bash") || lower.contains("git") {
                return (
                    sh.executable.clone(),
                    vec!["-lc".to_string(), raw_command.to_string()],
                );
            }
            if lower == "cmd" {
                return (
                    sh.executable.clone(),
                    vec!["/C".to_string(), raw_command.to_string()],
                );
            }
        }
        (
            "cmd.exe".to_string(),
            vec!["/C".to_string(), raw_command.to_string()],
        )
    }

    #[cfg(not(windows))]
    {
        if let Some(sh) = default_shell {
            return (
                sh.executable.clone(),
                vec!["-lc".to_string(), raw_command.to_string()],
            );
        }
        (
            "/bin/sh".to_string(),
            vec!["-c".to_string(), raw_command.to_string()],
        )
    }
}

impl AgentTerminalRunner {
    pub fn new() -> Self {
        Self {
            processes: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn spawn_command<F>(
        &self,
        command_str: &str,
        requested_cwd: Option<&str>,
        workspace_root: Option<&str>,
        task_id: &str,
        tool_call_id: &str,
        on_output: F,
    ) -> Result<String, String>
    where
        F: Fn(AgentTerminalOutputEvent) + Send + Sync + 'static,
    {
        let (cwd, _notice) = validate_working_directory(requested_cwd, workspace_root);
        let (executable, args) = build_shell_command_invocation(command_str);

        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: 30,
                cols: 120,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("Failed allocating PTY for command execution: {err}"))?;

        let mut cmd = CommandBuilder::new(&executable);
        for arg in &args {
            cmd.arg(arg);
        }
        cmd.cwd(&cwd);
        cmd.env("TERM", "dumb");
        cmd.env("CI", "true");
        cmd.env("NO_COLOR", "1");
        for env_key in SENSITIVE_ENV_VARS {
            cmd.env_remove(env_key);
        }

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|err| format!("Failed starting command via '{}': {err}", executable))?;
        drop(pair.slave);

        let killer = child.clone_killer();
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| format!("Failed attaching PTY output reader: {err}"))?;
        let writer = pair.master.take_writer().ok();
        let writer_arc = Arc::new(Mutex::new(writer));

        let process_id = format!("proc-{}", Uuid::new_v4());
        let entry = Arc::new(Mutex::new(ManagedProcessEntry {
            command: command_str.to_string(),
            cwd: cwd.to_string_lossy().into_owned(),
            status: "running".to_string(),
            exit_code: None,
            output_buf: String::new(),
            truncated: false,
            started: Instant::now(),
            finished_ms: None,
            killer: Some(killer),
        }));

        if let Ok(mut guard) = self.processes.lock() {
            guard.insert(process_id.clone(), Arc::clone(&entry));
        }

        let master = pair.master;
        let pid_clone = process_id.clone();
        let tid_clone = task_id.to_string();
        let tcid_clone = tool_call_id.to_string();
        let entry_clone = Arc::clone(&entry);
        let on_output_arc = Arc::new(on_output);
        let reader_entry = Arc::clone(&entry_clone);
        let reader_cb = Arc::clone(&on_output_arc);
        let reader_writer = Arc::clone(&writer_arc);
        let r_tid = tid_clone.clone();
        let r_tcid = tcid_clone.clone();
        let r_pid = pid_clone.clone();

        let reader_handle = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            let mut utf8_carry: Vec<u8> = Vec::with_capacity(16);

            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        utf8_carry.extend_from_slice(&buf[..n]);
                        let raw_chunk = drain_utf8_streaming(&mut utf8_carry);
                        if raw_chunk.contains("\x1b[6n") {
                            if let Ok(mut wg) = reader_writer.lock() {
                                if let Some(ref mut w) = *wg {
                                    let _ = std::io::Write::write_all(w, b"\x1b[1;1R");
                                    let _ = std::io::Write::flush(w);
                                }
                            }
                        }
                        let clean =
                            redact_sensitive_text(&strip_ansi_escape_codes(&raw_chunk), None);
                        if !clean.is_empty() {
                            if let Ok(mut st) = reader_entry.lock() {
                                if st.output_buf.len() + clean.len() <= MAX_CAPTURED_OUTPUT_BYTES {
                                    st.output_buf.push_str(&clean);
                                } else if !st.truncated {
                                    st.truncated = true;
                                    st.output_buf
                                        .push_str("\n... [output truncated at 256 KB]\n");
                                }
                            }
                            reader_cb(AgentTerminalOutputEvent {
                                task_id: r_tid.clone(),
                                tool_call_id: r_tcid.clone(),
                                process_id: r_pid.clone(),
                                stream: "stdout".to_string(),
                                text: clean,
                            });
                        }
                    }
                    Err(_) => break,
                }
            }

            if !utf8_carry.is_empty() {
                let tail = redact_sensitive_text(
                    &strip_ansi_escape_codes(&String::from_utf8_lossy(&utf8_carry)),
                    None,
                );
                if !tail.is_empty() {
                    if let Ok(mut st) = reader_entry.lock() {
                        if st.output_buf.len() + tail.len() <= MAX_CAPTURED_OUTPUT_BYTES {
                            st.output_buf.push_str(&tail);
                        }
                    }
                    reader_cb(AgentTerminalOutputEvent {
                        task_id: r_tid,
                        tool_call_id: r_tcid,
                        process_id: r_pid,
                        stream: "stdout".to_string(),
                        text: tail,
                    });
                }
            }
        });

        thread::spawn(move || {
            let exit_code = child.wait().ok().map(|s| s.exit_code() as i32);
            // Allow ConPTY output pipe a moment to flush final child bytes, then close writer/master
            // so the reader observes EOF cleanly on Windows without hanging.
            thread::sleep(Duration::from_millis(35));
            if let Ok(mut wg) = writer_arc.lock() {
                wg.take();
            }
            drop(master);
            let _ = reader_handle.join();

            if let Ok(mut st) = entry_clone.lock() {
                if st.status == "running" {
                    st.status = if exit_code == Some(0) {
                        "completed".to_string()
                    } else {
                        "failed".to_string()
                    };
                }
                st.exit_code = exit_code;
                st.finished_ms = Some(st.started.elapsed().as_millis() as u64);
                st.killer = None;
            }
        });

        Ok(process_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_command_blocking_until<F>(
        &self,
        command_str: &str,
        requested_cwd: Option<&str>,
        workspace_root: Option<&str>,
        task_id: &str,
        tool_call_id: &str,
        timeout_secs: u64,
        cancel_flag: &AtomicBool,
        on_output: F,
    ) -> Result<TrackedProcessSnapshot, String>
    where
        F: Fn(AgentTerminalOutputEvent) + Send + Sync + 'static,
    {
        let pid = self.spawn_command(
            command_str,
            requested_cwd,
            workspace_root,
            task_id,
            tool_call_id,
            on_output,
        )?;

        let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(5, 600));
        loop {
            if cancel_flag.load(Ordering::Relaxed) {
                let _ = self.terminate_process(&pid, "killed");
                return self
                    .get_status(&pid)
                    .ok_or_else(|| "Command terminated by cancellation.".to_string());
            }
            if let Some(snap) = self.get_status(&pid) {
                if snap.status != "running" {
                    return Ok(snap);
                }
            }
            if Instant::now() >= deadline {
                let _ = self.terminate_process(&pid, "timed_out");
                return self
                    .get_status(&pid)
                    .ok_or_else(|| "Command timed out.".to_string());
            }
            thread::sleep(Duration::from_millis(45));
        }
    }

    pub fn get_status(&self, process_id: &str) -> Option<TrackedProcessSnapshot> {
        let entry = self
            .processes
            .lock()
            .ok()
            .and_then(|g| g.get(process_id).cloned())?;
        let st = entry.lock().ok()?;
        Some(TrackedProcessSnapshot {
            process_id: process_id.to_string(),
            command: st.command.clone(),
            cwd: st.cwd.clone(),
            status: st.status.clone(),
            exit_code: st.exit_code,
            output: st.output_buf.clone(),
            truncated: st.truncated,
            duration_ms: st
                .finished_ms
                .unwrap_or_else(|| st.started.elapsed().as_millis() as u64),
        })
    }

    pub fn terminate_process(&self, process_id: &str, final_status: &str) -> Result<(), String> {
        let entry = self
            .processes
            .lock()
            .map_err(|_| "Process table lock poisoned".to_string())?
            .get(process_id)
            .cloned()
            .ok_or_else(|| format!("Process '{process_id}' not found."))?;
        let mut st = entry
            .lock()
            .map_err(|_| "Process entry lock poisoned".to_string())?;
        st.status = final_status.to_string();
        if let Some(mut k) = st.killer.take() {
            let _ = k.kill();
        }
        Ok(())
    }

    pub fn shutdown_all(&self) {
        if let Ok(guard) = self.processes.lock() {
            for entry in guard.values() {
                if let Ok(mut st) = entry.lock() {
                    if let Some(mut k) = st.killer.take() {
                        let _ = k.kill();
                    }
                    if st.status == "running" {
                        st.status = "killed".to_string();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_command_captures_output_exit_code_and_scrubs_api_key_env() {
        let runner = AgentTerminalRunner::new();
        let cancel = AtomicBool::new(false);
        let (exe, _) = build_shell_command_invocation("echo ok");
        let lower_exe = exe.to_ascii_lowercase();
        let cmd = if lower_exe.contains("pwsh") || lower_exe.contains("powershell") {
            "Write-Output 'SUTRA_PTY_OK'; if ($env:GEMINI_API_KEY) { Write-Output 'LEAK' } else { Write-Output 'NO_KEY_LEAK' }"
        } else if cfg!(windows) && lower_exe.contains("cmd") {
            "echo SUTRA_PTY_OK & if defined GEMINI_API_KEY (echo LEAK) else (echo NO_KEY_LEAK)"
        } else {
            "echo SUTRA_PTY_OK && ([ -z \"$GEMINI_API_KEY\" ] && echo NO_KEY_LEAK || echo LEAK)"
        };
        std::env::set_var("GEMINI_API_KEY", "AIzaTestLeakSentinel123456");
        let snap = runner
            .run_command_blocking_until(cmd, None, None, "t1", "c1", 20, &cancel, |_| {})
            .expect("run command");
        std::env::remove_var("GEMINI_API_KEY");
        assert_eq!(snap.status, "completed");
        assert_eq!(snap.exit_code, Some(0));
        assert!(snap.output.contains("SUTRA_PTY_OK"));
        assert!(snap.output.contains("NO_KEY_LEAK"));
        assert!(!snap.output.contains("AIzaTestLeakSentinel123456"));
    }

    #[test]
    fn enforces_timeout_and_termination_cleanly() {
        let runner = AgentTerminalRunner::new();
        let cancel = AtomicBool::new(false);
        let cmd = if cfg!(windows) {
            "ping -n 10 127.0.0.1 >nul"
        } else {
            "sleep 10"
        };
        let pid = runner
            .spawn_command(cmd, None, None, "t2", "c2", |_| {})
            .expect("spawn");
        assert_eq!(runner.get_status(&pid).unwrap().status, "running");
        runner.terminate_process(&pid, "killed").unwrap();
        assert_eq!(runner.get_status(&pid).unwrap().status, "killed");
        let _ = cancel;
    }
}

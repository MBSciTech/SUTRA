use crate::filesystem::file_io::strip_windows_verbatim_prefix;
use crate::terminal::shells::{discover_shells, resolve_shell_for_launch, DiscoveredShell};
use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(test)]
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

pub const TERMINAL_DATA_EVENT: &str = "terminal://data";
pub const TERMINAL_EXIT_EVENT: &str = "terminal://exit";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalSessionInfo {
    pub id: String,
    pub name: String,
    pub shell_id: String,
    pub shell_name: String,
    pub shell_executable: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub state: String,
    pub created_at: i64,
    pub exit_code: Option<i32>,
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalDataEvent {
    pub session_id: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalExitEvent {
    pub session_id: String,
    pub exit_code: Option<i32>,
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub enum TerminalBackendEvent {
    Data(TerminalDataEvent),
    Exit(TerminalExitEvent),
}

#[derive(Clone)]
pub enum TerminalEmitter {
    Tauri(AppHandle),
    #[cfg(test)]
    Channel(Sender<TerminalBackendEvent>),
}

impl TerminalEmitter {
    fn emit_data(&self, payload: TerminalDataEvent) {
        match self {
            TerminalEmitter::Tauri(app) => {
                let _ = app.emit(TERMINAL_DATA_EVENT, payload);
            }
            #[cfg(test)]
            TerminalEmitter::Channel(tx) => {
                let _ = tx.send(TerminalBackendEvent::Data(payload));
            }
        }
    }

    fn emit_exit(&self, payload: TerminalExitEvent) {
        match self {
            TerminalEmitter::Tauri(app) => {
                let _ = app.emit(TERMINAL_EXIT_EVENT, payload);
            }
            #[cfg(test)]
            TerminalEmitter::Channel(tx) => {
                let _ = tx.send(TerminalBackendEvent::Exit(payload));
            }
        }
    }
}

pub struct CreateTerminalRequest {
    pub id: Option<String>,
    pub name: Option<String>,
    pub shell_id: Option<String>,
    pub shell_executable: Option<String>,
    pub requested_cwd: Option<String>,
    pub fallback_workspace_root: Option<String>,
    pub cols: u16,
    pub rows: u16,
}

struct ActivePtySession {
    #[cfg(test)]
    generation: u64,
    info: Arc<Mutex<TerminalSessionInfo>>,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    child: Arc<Mutex<Option<Box<dyn Child + Send + Sync>>>>,
}

pub struct TerminalManagerState {
    sessions: Mutex<HashMap<String, ActivePtySession>>,
    cached_shells: Mutex<Option<Vec<DiscoveredShell>>>,
    next_seq: AtomicU64,
}

impl Default for TerminalManagerState {
    fn default() -> Self {
        Self::new()
    }
}

fn unix_timestamp_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn default_home_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            let p = PathBuf::from(profile);
            if p.is_dir() {
                return p;
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            let p = PathBuf::from(home);
            if p.is_dir() {
                return p;
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Validates a requested working directory safely, falling back to workspace root or home dir.
pub fn validate_working_directory(
    requested: Option<&str>,
    fallback_workspace_root: Option<&str>,
) -> (PathBuf, Option<String>) {
    let fallback = fallback_workspace_root
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .map(strip_windows_verbatim_prefix)
        .unwrap_or_else(default_home_dir);

    let Some(raw_req) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return (fallback, None);
    };

    let candidate = Path::new(raw_req);
    if candidate.is_dir() {
        let resolved = candidate
            .canonicalize()
            .map(strip_windows_verbatim_prefix)
            .unwrap_or_else(|_| strip_windows_verbatim_prefix(candidate.to_path_buf()));
        return (resolved, None);
    }

    let fallback_display = fallback.to_string_lossy().into_owned();
    let notice = format!(
        "Working directory '{raw_req}' no longer exists; started in '{fallback_display}' instead."
    );
    (fallback, Some(notice))
}

/// Decodes complete UTF-8 scalar sequences from `buffer`, keeping any incomplete
/// trailing multi-byte sequence inside `buffer` for the next PTY read chunk.
pub fn drain_utf8_streaming(buffer: &mut Vec<u8>) -> String {
    if buffer.is_empty() {
        return String::new();
    }

    let mut out = String::new();
    loop {
        match std::str::from_utf8(buffer) {
            Ok(valid) => {
                out.push_str(valid);
                buffer.clear();
                break;
            }
            Err(err) => {
                let valid_up_to = err.valid_up_to();
                if valid_up_to > 0 {
                    // Safety: from_utf8 guarantees buffer[..valid_up_to] is valid UTF-8.
                    let valid_chunk = std::str::from_utf8(&buffer[..valid_up_to]).unwrap_or("");
                    out.push_str(valid_chunk);
                }

                match err.error_len() {
                    Some(invalid_len) => {
                        out.push('\u{FFFD}');
                        buffer.drain(..valid_up_to + invalid_len);
                    }
                    None => {
                        // Incomplete multi-byte sequence at chunk end; retain trailing bytes.
                        buffer.drain(..valid_up_to);
                        break;
                    }
                }
            }
        }
    }
    out
}

struct SpawnPtySpec<'a> {
    session_id: &'a str,
    #[cfg(test)]
    generation: u64,
    info_arc: Arc<Mutex<TerminalSessionInfo>>,
    executable: &'a str,
    args: &'a [String],
    cwd: &'a Path,
    cols: u16,
    rows: u16,
    emitter: TerminalEmitter,
}

fn spawn_pty_process(spec: SpawnPtySpec<'_>) -> Result<ActivePtySession, String> {
    let clamped_cols = spec.cols.clamp(2, 500);
    let clamped_rows = spec.rows.clamp(1, 200);

    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: clamped_rows,
            cols: clamped_cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|err| format!("Failed to allocate native PTY: {err}"))?;

    let mut cmd = CommandBuilder::new(spec.executable);
    for arg in spec.args {
        cmd.arg(arg);
    }
    cmd.cwd(spec.cwd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");

    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|err| format!("Failed to launch shell '{}': {err}", spec.executable))?;

    // Release slave side in parent so EOF is observed immediately upon child exit.
    drop(pair.slave);

    let killer = child.clone_killer();
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|err| format!("Failed to attach PTY output reader: {err}"))?;
    let writer = pair
        .master
        .take_writer()
        .map_err(|err| format!("Failed to attach PTY input writer: {err}"))?;

    let child_arc = Arc::new(Mutex::new(Some(child)));
    let reader_child = Arc::clone(&child_arc);
    let reader_info = Arc::clone(&spec.info_arc);
    let sid = spec.session_id.to_string();
    let emitter = spec.emitter;

    thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut utf8_carry: Vec<u8> = Vec::with_capacity(16);

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    utf8_carry.extend_from_slice(&buf[..n]);
                    let chunk = drain_utf8_streaming(&mut utf8_carry);
                    if !chunk.is_empty() {
                        emitter.emit_data(TerminalDataEvent {
                            session_id: sid.clone(),
                            data: chunk,
                        });
                    }
                }
                Err(_) => break,
            }
        }

        if !utf8_carry.is_empty() {
            let remainder = String::from_utf8_lossy(&utf8_carry).into_owned();
            if !remainder.is_empty() {
                emitter.emit_data(TerminalDataEvent {
                    session_id: sid.clone(),
                    data: remainder,
                });
            }
        }

        let exit_code = reader_child
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .and_then(|mut ch| ch.wait().ok())
            .map(|status| status.exit_code() as i32);

        if let Ok(mut guard) = reader_info.lock() {
            guard.state = "exited".to_string();
            guard.exit_code = exit_code;
        }

        emitter.emit_exit(TerminalExitEvent {
            session_id: sid,
            exit_code,
        });
    });

    Ok(ActivePtySession {
        #[cfg(test)]
        generation: spec.generation,
        info: spec.info_arc,
        master: pair.master,
        writer,
        killer,
        child: child_arc,
    })
}

impl TerminalManagerState {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            cached_shells: Mutex::new(None),
            next_seq: AtomicU64::new(1),
        }
    }

    pub fn list_shells(&self, refresh: bool) -> Result<Vec<DiscoveredShell>, String> {
        {
            let guard = self
                .cached_shells
                .lock()
                .map_err(|_| "Shell cache lock poisoned".to_string())?;
            if !refresh {
                if let Some(existing) = guard.as_ref() {
                    return Ok(existing.clone());
                }
            }
        }

        let discovered = discover_shells();
        let mut guard = self
            .cached_shells
            .lock()
            .map_err(|_| "Shell cache lock poisoned".to_string())?;
        *guard = Some(discovered.clone());
        Ok(discovered)
    }

    pub fn create_session(
        &self,
        emitter: TerminalEmitter,
        req: CreateTerminalRequest,
    ) -> Result<TerminalSessionInfo, String> {
        let shells = self.list_shells(false)?;
        let shell_launch = resolve_shell_for_launch(
            req.shell_id.as_deref(),
            req.shell_executable.as_deref(),
            &shells,
        )?;

        let (resolved_cwd, cwd_notice) = validate_working_directory(
            req.requested_cwd.as_deref(),
            req.fallback_workspace_root.as_deref(),
        );

        let combined_notice = match (shell_launch.notice, cwd_notice) {
            (Some(a), Some(b)) => Some(format!("{a} {b}")),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };

        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let session_id = req
            .id
            .filter(|id| !id.trim().is_empty())
            .unwrap_or_else(|| format!("term-{}-{seq}", unix_timestamp_secs()));
        let display_name = req
            .name
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| shell_launch.shell_name.clone());

        let initial_info = TerminalSessionInfo {
            id: session_id.clone(),
            name: display_name,
            shell_id: shell_launch.shell_id.clone(),
            shell_name: shell_launch.shell_name.clone(),
            shell_executable: shell_launch.executable.clone(),
            args: shell_launch.args.clone(),
            cwd: resolved_cwd.to_string_lossy().into_owned(),
            state: "running".to_string(),
            created_at: unix_timestamp_secs(),
            exit_code: None,
            notice: combined_notice,
        };

        let info_arc = Arc::new(Mutex::new(initial_info.clone()));
        let session = spawn_pty_process(SpawnPtySpec {
            session_id: &session_id,
            #[cfg(test)]
            generation: seq,
            info_arc,
            executable: &shell_launch.executable,
            args: &shell_launch.args,
            cwd: &resolved_cwd,
            cols: req.cols,
            rows: req.rows,
            emitter,
        })?;

        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Terminal session lock poisoned".to_string())?;
        if let Some(mut previous) = guard.insert(session_id, session) {
            let _ = previous.killer.kill();
            drop(previous.writer);
            drop(previous.master);
        }

        Ok(initial_info)
    }

    /// Writes keyboard/clipboard input bytes directly to the PTY without logging input.
    pub fn write_input(&self, session_id: &str, data: &str) -> Result<(), String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Terminal session lock poisoned".to_string())?;
        let session = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Terminal session '{session_id}' not found."))?;
        session
            .writer
            .write_all(data.as_bytes())
            .map_err(|err| format!("Failed to write to terminal PTY: {err}"))?;
        session
            .writer
            .flush()
            .map_err(|err| format!("Failed to flush terminal PTY input: {err}"))?;
        Ok(())
    }

    pub fn resize_session(&self, session_id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let guard = self
            .sessions
            .lock()
            .map_err(|_| "Terminal session lock poisoned".to_string())?;
        let session = guard
            .get(session_id)
            .ok_or_else(|| format!("Terminal session '{session_id}' not found."))?;
        session
            .master
            .resize(PtySize {
                rows: rows.clamp(1, 200),
                cols: cols.clamp(2, 500),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("Failed to resize terminal PTY: {err}"))
    }

    pub fn rename_session(&self, session_id: &str, name: &str) -> Result<(), String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("Terminal name cannot be empty.".to_string());
        }
        let guard = self
            .sessions
            .lock()
            .map_err(|_| "Terminal session lock poisoned".to_string())?;
        let session = guard
            .get(session_id)
            .ok_or_else(|| format!("Terminal session '{session_id}' not found."))?;
        let mut info = session
            .info
            .lock()
            .map_err(|_| "Terminal metadata lock poisoned".to_string())?;
        info.name = trimmed.to_string();
        Ok(())
    }

    pub fn close_session(&self, session_id: &str) -> Result<(), String> {
        let removed = {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "Terminal session lock poisoned".to_string())?;
            guard.remove(session_id)
        };

        if let Some(mut session) = removed {
            let _ = session.killer.kill();
            drop(session.writer);
            drop(session.master);
            if let Ok(mut child_guard) = session.child.lock() {
                if let Some(mut ch) = child_guard.take() {
                    let _ = ch.try_wait();
                }
            }
        }
        Ok(())
    }

    pub fn restart_session(
        &self,
        emitter: TerminalEmitter,
        session_id: &str,
        fallback_workspace_root: Option<&str>,
        cols: u16,
        rows: u16,
    ) -> Result<TerminalSessionInfo, String> {
        let (prev_info, old_session) = {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "Terminal session lock poisoned".to_string())?;
            let removed = guard
                .remove(session_id)
                .ok_or_else(|| format!("Terminal session '{session_id}' not found."))?;
            let snapshot = removed
                .info
                .lock()
                .map_err(|_| "Terminal metadata lock poisoned".to_string())?
                .clone();
            (snapshot, removed)
        };

        let mut old = old_session;
        let _ = old.killer.kill();
        drop(old.writer);
        drop(old.master);
        if let Ok(mut child_guard) = old.child.lock() {
            if let Some(mut ch) = child_guard.take() {
                let _ = ch.try_wait();
            }
        }

        self.create_session(
            emitter,
            CreateTerminalRequest {
                id: Some(prev_info.id),
                name: Some(prev_info.name),
                shell_id: Some(prev_info.shell_id),
                shell_executable: Some(prev_info.shell_executable),
                requested_cwd: Some(prev_info.cwd),
                fallback_workspace_root: fallback_workspace_root.map(ToString::to_string),
                cols,
                rows,
            },
        )
    }

    #[cfg(test)]
    pub fn active_session_ids(&self) -> Vec<String> {
        self.sessions
            .lock()
            .map(|guard| guard.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn shutdown_all(&self) {
        let drained: Vec<(String, ActivePtySession)> = {
            match self.sessions.lock() {
                Ok(mut guard) => guard.drain().collect(),
                Err(_) => return,
            }
        };

        for (_id, mut session) in drained {
            let _ = session.killer.kill();
            drop(session.writer);
            drop(session.master);
            if let Ok(mut child_guard) = session.child.lock() {
                if let Some(mut ch) = child_guard.take() {
                    let _ = ch.try_wait();
                }
            }
        }
    }

    #[cfg(test)]
    pub fn session_generation(&self, session_id: &str) -> Option<u64> {
        self.sessions
            .lock()
            .ok()
            .and_then(|guard| guard.get(session_id).map(|s| s.generation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[test]
    fn streaming_utf8_preserves_split_multibyte_sequences() {
        let mut buf = "Hello 🚀 SUTRA".as_bytes()[..8].to_vec(); // splits emoji mid-sequence
        let part1 = drain_utf8_streaming(&mut buf);
        assert_eq!(part1, "Hello ");
        assert_eq!(buf.len(), 2);

        buf.extend_from_slice(&"Hello 🚀 SUTRA".as_bytes()[8..]);
        let part2 = drain_utf8_streaming(&mut buf);
        assert_eq!(part2, "🚀 SUTRA");
        assert!(buf.is_empty());
    }

    #[test]
    fn spawns_pty_reads_writes_resizes_and_cleans_up() {
        let manager = TerminalManagerState::new();
        let (tx, rx) = mpsc::channel();
        let emitter = TerminalEmitter::Channel(tx);
        let temp_dir = std::env::temp_dir();

        let info = manager
            .create_session(
                emitter,
                CreateTerminalRequest {
                    id: Some("test-term-1".to_string()),
                    name: Some("Test Shell".to_string()),
                    shell_id: None,
                    shell_executable: None,
                    requested_cwd: Some(temp_dir.to_string_lossy().into_owned()),
                    fallback_workspace_root: None,
                    cols: 90,
                    rows: 24,
                },
            )
            .expect("create PTY session");
        assert_eq!(info.id, "test-term-1");
        assert_eq!(info.state, "running");

        manager
            .resize_session("test-term-1", 100, 30)
            .expect("resize PTY session");

        let marker = "SUTRA_PTY_OK_941";
        let newline = if cfg!(windows) { "\r\n" } else { "\n" };
        let mut command_sent = false;
        let mut captured = String::new();
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Ok(evt) = rx.recv_timeout(Duration::from_millis(200)) {
                if let TerminalBackendEvent::Data(d) = evt {
                    if d.data.contains("\x1b[6n") {
                        let _ = manager.write_input("test-term-1", "\x1b[1;1R");
                    }
                    captured.push_str(&d.data);
                    if !command_sent
                        && (captured.contains('>')
                            || captured.contains('$')
                            || captured.contains("PS "))
                    {
                        manager
                            .write_input("test-term-1", &format!("echo {marker}{newline}"))
                            .expect("write input to PTY");
                        command_sent = true;
                    }
                    if captured.contains(marker) {
                        break;
                    }
                }
            } else if !command_sent && Instant::now() + Duration::from_secs(6) > deadline {
                // Fallback if prompt does not contain '>' or '$'
                manager
                    .write_input("test-term-1", &format!("echo {marker}{newline}"))
                    .expect("write input to PTY");
                command_sent = true;
            }
        }
        assert!(
            captured.contains(marker),
            "expected PTY output to contain '{marker}', got: {captured:?}"
        );

        manager
            .close_session("test-term-1")
            .expect("close PTY session");
        assert!(manager.active_session_ids().is_empty());
        manager.shutdown_all();
    }

    #[test]
    fn restarts_session_with_new_process_generation() {
        let manager = TerminalManagerState::new();
        let (tx, rx) = mpsc::channel();
        let emitter = TerminalEmitter::Channel(tx);
        let temp_dir = std::env::temp_dir();

        manager
            .create_session(
                emitter.clone(),
                CreateTerminalRequest {
                    id: Some("restart-term".to_string()),
                    name: Some("Restartable".to_string()),
                    shell_id: None,
                    shell_executable: None,
                    requested_cwd: Some(temp_dir.to_string_lossy().into_owned()),
                    fallback_workspace_root: None,
                    cols: 80,
                    rows: 24,
                },
            )
            .expect("create session");
        let gen1 = manager.session_generation("restart-term").expect("gen1");

        let restarted = manager
            .restart_session(emitter, "restart-term", None, 80, 24)
            .expect("restart session");
        let gen2 = manager.session_generation("restart-term").expect("gen2");
        assert_eq!(restarted.id, "restart-term");
        assert_eq!(restarted.name, "Restartable");
        assert!(gen2 > gen1);

        let newline = if cfg!(windows) { "\r\n" } else { "\n" };
        manager
            .write_input("restart-term", &format!("exit{newline}"))
            .expect("write exit");
        let mut saw_exit = false;
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if let Ok(TerminalBackendEvent::Exit(exit_evt)) =
                rx.recv_timeout(Duration::from_millis(200))
            {
                if exit_evt.session_id == "restart-term" {
                    saw_exit = true;
                    break;
                }
            }
        }
        assert!(saw_exit, "expected exit event after sending exit command");

        manager.shutdown_all();
    }

    #[test]
    fn falls_back_to_workspace_root_when_cwd_missing() {
        let workspace = std::env::temp_dir();
        let missing = workspace.join("sutra-nonexistent-cwd-xyz-123");
        let (resolved, notice) = validate_working_directory(
            Some(&missing.to_string_lossy()),
            Some(&workspace.to_string_lossy()),
        );
        assert!(resolved.is_dir());
        assert!(notice.is_some());
    }
}

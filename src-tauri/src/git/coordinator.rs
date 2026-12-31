use crate::filesystem::file_io::strip_windows_verbatim_prefix;
use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::{build_git_command, locate_git_executable, redact_secrets};
use crate::git::status::resolve_repo_root_and_git_dir;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const GIT_OPERATION_EVENT: &str = "git://operation";
pub const GIT_OUTPUT_EVENT: &str = "git://output";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitOperationEvent {
    pub repo_root: String,
    pub operation_id: String,
    pub kind: String,
    pub label: String,
    pub status: String, // "running" | "succeeded" | "failed" | "cancelled"
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitOutputEvent {
    pub level: String, // "info" | "warn" | "error"
    pub message: String,
}

#[derive(Clone)]
pub enum GitEventSink {
    Tauri(AppHandle),
    #[cfg(test)]
    Channel(std::sync::mpsc::Sender<GitOperationEvent>),
}

impl GitEventSink {
    fn emit_operation(&self, evt: GitOperationEvent) {
        match self {
            GitEventSink::Tauri(app) => {
                let _ = app.emit(GIT_OPERATION_EVENT, evt);
            }
            #[cfg(test)]
            GitEventSink::Channel(tx) => {
                let _ = tx.send(evt);
            }
        }
    }

    fn emit_output(&self, level: &str, message: &str) {
        let safe = redact_secrets(message);
        if safe.trim().is_empty() {
            return;
        }
        match self {
            GitEventSink::Tauri(app) => {
                let _ = app.emit(
                    GIT_OUTPUT_EVENT,
                    GitOutputEvent {
                        level: level.to_string(),
                        message: safe,
                    },
                );
            }
            #[cfg(test)]
            GitEventSink::Channel(_) => {}
        }
    }
}

struct RunningOperationHandle {
    operation_id: String,
    cancel_requested: Arc<AtomicBool>,
}

/// Coordinates per-repository asynchronous Git operations so conflicting remote/mutating
/// operations cannot run concurrently on the same repository, while supporting safe cancellation.
pub struct GitCoordinatorState {
    active_ops: Arc<Mutex<HashMap<String, RunningOperationHandle>>>,
    next_seq: AtomicU64,
}

impl Default for GitCoordinatorState {
    fn default() -> Self {
        Self::new()
    }
}

fn repo_lock_key(path: &Path) -> String {
    let clean = strip_windows_verbatim_prefix(path.to_path_buf());
    #[cfg(windows)]
    {
        clean.to_string_lossy().to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        clean.to_string_lossy().into_owned()
    }
}

struct LaunchOperationSpec {
    sink: GitEventSink,
    key: String,
    repo_root_str: String,
    working_dir: PathBuf,
    kind: String,
    label: String,
    args: Vec<String>,
}

impl GitCoordinatorState {
    pub fn new() -> Self {
        Self {
            active_ops: Arc::new(Mutex::new(HashMap::new())),
            next_seq: AtomicU64::new(1),
        }
    }

    pub fn start_repository_operation(
        &self,
        sink: GitEventSink,
        workspace_raw: &str,
        kind: &str,
        label: &str,
        args: Vec<String>,
    ) -> Result<String, String> {
        let workspace = validate_workspace_root(workspace_raw)?;
        let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
            return Err("Opened workspace is not a Git repository.".to_string());
        };
        let key = repo_lock_key(&repo_root);
        let repo_root_str = repo_root.to_string_lossy().into_owned();

        self.launch_in_dir(LaunchOperationSpec {
            sink,
            key,
            repo_root_str,
            working_dir: repo_root,
            kind: kind.to_string(),
            label: label.to_string(),
            args,
        })
    }

    pub fn start_clone_operation(
        &self,
        sink: GitEventSink,
        url: &str,
        destination_parent_raw: &str,
        folder_name: Option<&str>,
    ) -> Result<String, String> {
        let trimmed_url = url.trim();
        if trimmed_url.is_empty() {
            return Err("Repository clone URL cannot be empty.".to_string());
        }
        let parent = validate_workspace_root(destination_parent_raw)?;
        let mut args = vec![
            "clone".to_string(),
            "--progress".to_string(),
            trimmed_url.to_string(),
        ];
        if let Some(name) = folder_name.map(str::trim).filter(|s| !s.is_empty()) {
            if name.contains('/') || name.contains('\\') || name == "." || name == ".." {
                return Err("Clone folder name cannot contain path separators.".to_string());
            }
            args.push(name.to_string());
        }

        let key = repo_lock_key(&parent);
        let parent_str = parent.to_string_lossy().into_owned();
        self.launch_in_dir(LaunchOperationSpec {
            sink,
            key,
            repo_root_str: parent_str,
            working_dir: parent,
            kind: "clone".to_string(),
            label: format!("Cloning {}", redact_secrets(trimmed_url)),
            args,
        })
    }

    fn launch_in_dir(&self, spec: LaunchOperationSpec) -> Result<String, String> {
        let LaunchOperationSpec {
            sink,
            key,
            repo_root_str,
            working_dir,
            kind,
            label,
            args,
        } = spec;
        let git_exe = locate_git_executable()
            .ok_or_else(|| "Git executable was not found on this system.".to_string())?;

        let seq = self.next_seq.fetch_add(1, Ordering::Relaxed);
        let op_id = format!("git-op-{seq}");
        let cancel_flag = Arc::new(AtomicBool::new(false));

        {
            let mut guard = self
                .active_ops
                .lock()
                .map_err(|_| "Git coordinator lock poisoned".to_string())?;
            if let Some(existing) = guard.get(&key) {
                return Err(format!(
                    "Another Git operation ({}) is already in progress for this repository.",
                    existing.operation_id
                ));
            }
            guard.insert(
                key.clone(),
                RunningOperationHandle {
                    operation_id: op_id.clone(),
                    cancel_requested: Arc::clone(&cancel_flag),
                },
            );
        }

        let ops_map = Arc::clone(&self.active_ops);
        let kind_owned = kind;
        let label_owned = label;
        let op_id_thread = op_id.clone();

        sink.emit_operation(GitOperationEvent {
            repo_root: repo_root_str.clone(),
            operation_id: op_id.clone(),
            kind: kind_owned.clone(),
            label: label_owned.clone(),
            status: "running".to_string(),
            message: None,
        });
        sink.emit_output("info", &format!("Starting {label_owned}..."));

        thread::spawn(move || {
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let mut cmd = build_git_command(&git_exe, &working_dir, &arg_refs, false);
            cmd.stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let spawn_res = cmd.spawn();
            let mut child = match spawn_res {
                Ok(c) => c,
                Err(err) => {
                    if let Ok(mut guard) = ops_map.lock() {
                        guard.remove(&key);
                    }
                    let msg = redact_secrets(&format!("Failed to launch Git: {err}"));
                    sink.emit_output("error", &msg);
                    sink.emit_operation(GitOperationEvent {
                        repo_root: repo_root_str,
                        operation_id: op_id_thread,
                        kind: kind_owned,
                        label: label_owned,
                        status: "failed".to_string(),
                        message: Some(msg),
                    });
                    return;
                }
            };

            let stdout_pipe = child.stdout.take();
            let stderr_pipe = child.stderr.take();

            let stdout_handle = thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut s) = stdout_pipe {
                    let _ = s.read_to_end(&mut buf);
                }
                buf
            });
            let stderr_handle = thread::spawn(move || {
                let mut buf = Vec::new();
                if let Some(mut s) = stderr_pipe {
                    let _ = s.read_to_end(&mut buf);
                }
                buf
            });

            let mut was_cancelled = false;
            let exit_success = loop {
                if cancel_flag.load(Ordering::Relaxed) {
                    was_cancelled = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break false;
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) => thread::sleep(Duration::from_millis(60)),
                    Err(_) => break false,
                }
            };

            let stdout_bytes = stdout_handle.join().unwrap_or_default();
            let stderr_bytes = stderr_handle.join().unwrap_or_default();

            if let Ok(mut guard) = ops_map.lock() {
                guard.remove(&key);
            }

            let out_str = redact_secrets(&String::from_utf8_lossy(&stdout_bytes));
            let err_str = redact_secrets(&String::from_utf8_lossy(&stderr_bytes));
            let combined = [err_str.trim(), out_str.trim()]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");

            if was_cancelled {
                let msg = format!("{label_owned} cancelled.");
                sink.emit_output("warn", &msg);
                sink.emit_operation(GitOperationEvent {
                    repo_root: repo_root_str,
                    operation_id: op_id_thread,
                    kind: kind_owned,
                    label: label_owned,
                    status: "cancelled".to_string(),
                    message: Some(msg),
                });
            } else if exit_success {
                if !combined.is_empty() {
                    sink.emit_output("info", &combined);
                }
                let done_msg = format!("{label_owned} completed.");
                sink.emit_output("info", &done_msg);
                sink.emit_operation(GitOperationEvent {
                    repo_root: repo_root_str,
                    operation_id: op_id_thread,
                    kind: kind_owned,
                    label: label_owned,
                    status: "succeeded".to_string(),
                    message: Some(if combined.is_empty() {
                        done_msg
                    } else {
                        combined
                    }),
                });
            } else {
                let err_msg = if combined.is_empty() {
                    format!("{label_owned} failed.")
                } else {
                    combined
                };
                sink.emit_output("error", &err_msg);
                sink.emit_operation(GitOperationEvent {
                    repo_root: repo_root_str,
                    operation_id: op_id_thread,
                    kind: kind_owned,
                    label: label_owned,
                    status: "failed".to_string(),
                    message: Some(err_msg),
                });
            }
        });

        Ok(op_id)
    }

    pub fn cancel_operation(&self, repo_or_workspace_raw: &str) -> Result<bool, String> {
        let workspace = Path::new(repo_or_workspace_raw);
        let resolved_key =
            if let Ok(Some((repo_root, _))) = resolve_repo_root_and_git_dir(workspace) {
                repo_lock_key(&repo_root)
            } else {
                repo_lock_key(workspace)
            };

        let guard = self
            .active_ops
            .lock()
            .map_err(|_| "Git coordinator lock poisoned".to_string())?;
        if let Some(handle) = guard.get(&resolved_key) {
            handle.cancel_requested.store(true, Ordering::Relaxed);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    #[cfg(test)]
    pub fn is_busy(&self, repo_root: &Path) -> bool {
        let key = repo_lock_key(repo_root);
        self.active_ops
            .lock()
            .map(|guard| guard.contains_key(&key))
            .unwrap_or(false)
    }
}

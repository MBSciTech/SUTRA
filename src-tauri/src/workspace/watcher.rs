use crate::filesystem::file_io::strip_windows_verbatim_prefix;
use crate::workspace::model::{RenamedPathPair, WorkspaceFsEvent};
use notify::event::{CreateKind, ModifyKind, RemoveKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(180);
const INTERNAL_WRITE_TTL: Duration = Duration::from_millis(800);

pub const WORKSPACE_FS_EVENT: &str = "workspace://fs-changed";
pub const WORKSPACE_WATCHER_ERROR_EVENT: &str = "workspace://watcher-error";

fn normalize_path_key(path: &Path) -> String {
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

fn is_ignored_temp_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .map(|name| name.starts_with(".sutra-tmp-") || name == "index.lock")
        .unwrap_or(false)
}

/// Coalesces and deduplicates raw `notify` events over a debounce window into a
/// compact `WorkspaceFsEvent` suitable for incremental Explorer and editor updates.
#[derive(Debug, Default)]
pub struct EventBatchAggregator {
    changed_directories: BTreeSet<String>,
    modified_files: BTreeSet<String>,
    removed_paths: BTreeSet<String>,
    renamed_paths: Vec<RenamedPathPair>,
    pending_rename_from: Option<String>,
}

impl EventBatchAggregator {
    pub fn is_empty(&self) -> bool {
        self.changed_directories.is_empty()
            && self.modified_files.is_empty()
            && self.removed_paths.is_empty()
            && self.renamed_paths.is_empty()
    }

    pub fn push_event(
        &mut self,
        event: &Event,
        workspace_root: &Path,
        is_internal_write: &dyn Fn(&Path) -> bool,
    ) {
        for raw_path in &event.paths {
            if is_ignored_temp_file(raw_path) {
                continue;
            }
            if let Some(parent) = raw_path.parent() {
                let clean_parent = strip_windows_verbatim_prefix(parent.to_path_buf());
                self.changed_directories
                    .insert(clean_parent.to_string_lossy().into_owned());
            } else {
                self.changed_directories
                    .insert(workspace_root.to_string_lossy().into_owned());
            }
        }

        match &event.kind {
            EventKind::Create(CreateKind::File) | EventKind::Create(CreateKind::Any) => {
                for p in &event.paths {
                    if !is_ignored_temp_file(p) && !is_internal_write(p) {
                        let clean = strip_windows_verbatim_prefix(p.clone());
                        if clean.is_file() {
                            self.modified_files
                                .insert(clean.to_string_lossy().into_owned());
                        }
                    }
                }
            }
            EventKind::Modify(ModifyKind::Data(_)) | EventKind::Modify(ModifyKind::Any) => {
                for p in &event.paths {
                    if !is_ignored_temp_file(p) && !is_internal_write(p) {
                        let clean = strip_windows_verbatim_prefix(p.clone());
                        if !clean.is_dir() {
                            self.modified_files
                                .insert(clean.to_string_lossy().into_owned());
                        }
                    }
                }
            }
            EventKind::Remove(RemoveKind::File)
            | EventKind::Remove(RemoveKind::Folder)
            | EventKind::Remove(RemoveKind::Any) => {
                for p in &event.paths {
                    if !is_ignored_temp_file(p) && !is_internal_write(p) {
                        let clean = strip_windows_verbatim_prefix(p.clone());
                        let s = clean.to_string_lossy().into_owned();
                        self.modified_files.remove(&s);
                        self.removed_paths.insert(s);
                    }
                }
            }
            EventKind::Modify(ModifyKind::Name(rename_mode)) => match rename_mode {
                RenameMode::Both if event.paths.len() >= 2 => {
                    let from = strip_windows_verbatim_prefix(event.paths[0].clone())
                        .to_string_lossy()
                        .into_owned();
                    let to = strip_windows_verbatim_prefix(event.paths[1].clone())
                        .to_string_lossy()
                        .into_owned();
                    self.removed_paths.remove(&from);
                    self.modified_files.remove(&from);
                    self.renamed_paths.push(RenamedPathPair {
                        from_path: from,
                        to_path: to,
                    });
                }
                RenameMode::From => {
                    if let Some(p) = event.paths.first() {
                        if !is_ignored_temp_file(p) {
                            let s = strip_windows_verbatim_prefix(p.clone())
                                .to_string_lossy()
                                .into_owned();
                            self.pending_rename_from = Some(s);
                        }
                    }
                }
                RenameMode::To => {
                    if let Some(p) = event.paths.first() {
                        if !is_ignored_temp_file(p) {
                            let to = strip_windows_verbatim_prefix(p.clone())
                                .to_string_lossy()
                                .into_owned();
                            if let Some(from) = self.pending_rename_from.take() {
                                self.removed_paths.remove(&from);
                                self.modified_files.remove(&from);
                                self.renamed_paths.push(RenamedPathPair {
                                    from_path: from,
                                    to_path: to,
                                });
                            }
                        }
                    }
                }
                RenameMode::Any => {
                    for p in &event.paths {
                        if is_ignored_temp_file(p) {
                            continue;
                        }
                        let clean = strip_windows_verbatim_prefix(p.clone());
                        let s = clean.to_string_lossy().into_owned();
                        if !clean.exists() {
                            self.removed_paths.insert(s);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    pub fn drain(&mut self, workspace_root: &Path) -> Option<WorkspaceFsEvent> {
        if let Some(dangling_from) = self.pending_rename_from.take() {
            if !Path::new(&dangling_from).exists() {
                self.removed_paths.insert(dangling_from);
            }
        }
        self.removed_paths.retain(|p| !Path::new(p).exists());
        if self.is_empty() {
            return None;
        }
        Some(WorkspaceFsEvent {
            workspace_root: workspace_root.to_string_lossy().into_owned(),
            changed_directories: std::mem::take(&mut self.changed_directories)
                .into_iter()
                .collect(),
            modified_files: std::mem::take(&mut self.modified_files)
                .into_iter()
                .collect(),
            removed_paths: std::mem::take(&mut self.removed_paths)
                .into_iter()
                .collect(),
            renamed_paths: std::mem::take(&mut self.renamed_paths),
        })
    }
}

struct ActiveWatcher {
    _watcher: RecommendedWatcher,
    shutdown_tx: Sender<()>,
    worker: Option<JoinHandle<()>>,
}

impl ActiveWatcher {
    fn stop(&mut self) {
        let _ = self.shutdown_tx.send(());
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Manages the lifecycle of the active workspace filesystem watcher and tracks
/// recent internal editor saves so self-writes do not trigger false external-conflict alerts.
#[derive(Clone)]
pub struct WorkspaceWatcherState {
    active: Arc<Mutex<Option<ActiveWatcher>>>,
    internal_writes: Arc<Mutex<HashMap<String, Instant>>>,
}

impl WorkspaceWatcherState {
    pub fn new() -> Self {
        Self {
            active: Arc::new(Mutex::new(None)),
            internal_writes: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn record_internal_write(&self, path: &Path) {
        if let Ok(mut map) = self.internal_writes.lock() {
            let now = Instant::now();
            map.retain(|_, ts| now.saturating_duration_since(*ts) < INTERNAL_WRITE_TTL);
            map.insert(normalize_path_key(path), now);
        }
    }

    fn check_internal_map(map: &Mutex<HashMap<String, Instant>>, path: &Path) -> bool {
        let Ok(mut guard) = map.lock() else {
            return false;
        };
        let now = Instant::now();
        guard.retain(|_, ts| now.saturating_duration_since(*ts) < INTERNAL_WRITE_TTL);
        guard.contains_key(&normalize_path_key(path))
    }

    pub fn stop_watching(&self) {
        if let Ok(mut guard) = self.active.lock() {
            if let Some(mut active) = guard.take() {
                active.stop();
            }
        }
    }

    pub fn start_watching(&self, app: AppHandle, root_path: PathBuf) -> Result<(), String> {
        self.stop_watching();

        let (event_tx, event_rx) = mpsc::channel::<notify::Result<Event>>();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();

        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = event_tx.send(res);
        })
        .map_err(|err| format!("Failed to initialize filesystem watcher: {err}"))?;

        watcher
            .watch(&root_path, RecursiveMode::Recursive)
            .map_err(|err| format!("Failed to watch workspace '{}': {err}", root_path.display()))?;

        let internal_writes = Arc::clone(&self.internal_writes);
        let root_clone = root_path.clone();

        let worker = thread::spawn(move || {
            let mut batch = EventBatchAggregator::default();
            let mut last_event_at: Option<Instant> = None;

            loop {
                if shutdown_rx.try_recv().is_ok() {
                    break;
                }

                let timeout = if last_event_at.is_some() {
                    Duration::from_millis(60)
                } else {
                    Duration::from_millis(250)
                };

                match event_rx.recv_timeout(timeout) {
                    Ok(Ok(event)) => {
                        let is_internal =
                            |p: &Path| -> bool { Self::check_internal_map(&internal_writes, p) };
                        batch.push_event(&event, &root_clone, &is_internal);
                        if !batch.is_empty() {
                            last_event_at = Some(Instant::now());
                        }
                    }
                    Ok(Err(err)) => {
                        let _ = app.emit(
                            WORKSPACE_WATCHER_ERROR_EVENT,
                            format!("Filesystem watcher error: {err}"),
                        );
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if let Some(ts) = last_event_at {
                            if ts.elapsed() >= DEBOUNCE_WINDOW {
                                if let Some(payload) = batch.drain(&root_clone) {
                                    let _ = app.emit(WORKSPACE_FS_EVENT, payload);
                                }
                                last_event_at = None;
                            }
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });

        let mut guard = self
            .active
            .lock()
            .map_err(|_| "Watcher lock poisoned".to_string())?;
        *guard = Some(ActiveWatcher {
            _watcher: watcher,
            shutdown_tx,
            worker: Some(worker),
        });

        Ok(())
    }

    /// Helper exposed for testing internal write suppression.
    #[cfg(test)]
    pub fn check_internal_write_for_test(&self, path: &Path) -> bool {
        Self::check_internal_map(&self.internal_writes, path)
    }
}

impl Default for WorkspaceWatcherState {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WorkspaceWatcherState {
    fn drop(&mut self) {
        self.stop_watching();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_duplicate_events_ignores_temp_and_correlates_renames() {
        let root = PathBuf::from("/workspace");
        let mut agg = EventBatchAggregator::default();

        let tmp_event = Event::new(EventKind::Create(CreateKind::File))
            .add_path(root.join("src/.sutra-tmp-123-main.rs"));
        agg.push_event(&tmp_event, &root, &|_| false);
        assert!(agg.is_empty());

        let mod1 = Event::new(EventKind::Modify(ModifyKind::Data(
            notify::event::DataChange::Content,
        )))
        .add_path(root.join("src/main.rs"));
        let mod2 = mod1.clone();
        agg.push_event(&mod1, &root, &|_| false);
        agg.push_event(&mod2, &root, &|_| false);

        let from_evt = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::From)))
            .add_path(root.join("src/old.ts"));
        let to_evt = Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::To)))
            .add_path(root.join("src/new.ts"));
        agg.push_event(&from_evt, &root, &|_| false);
        agg.push_event(&to_evt, &root, &|_| false);

        let drained = agg.drain(&root).expect("should produce batch");
        assert_eq!(drained.changed_directories.len(), 1);
        assert_eq!(drained.modified_files.len(), 1);
        assert_eq!(drained.renamed_paths.len(), 1);
        assert!(drained.renamed_paths[0].from_path.ends_with("old.ts"));
        assert!(drained.renamed_paths[0].to_path.ends_with("new.ts"));
        assert!(agg.is_empty());
    }

    #[test]
    fn suppresses_recent_internal_writes() {
        let state = WorkspaceWatcherState::new();
        let path = PathBuf::from("/workspace/src/lib.rs");
        state.record_internal_write(&path);
        assert!(state.check_internal_write_for_test(&path));
    }
}

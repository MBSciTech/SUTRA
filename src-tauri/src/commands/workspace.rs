use crate::filesystem::directory::{list_directory_entries, WorkspaceEntry};
use crate::filesystem::ops::{
    create_workspace_file, create_workspace_folder, delete_workspace_entry_to_trash,
    rename_workspace_entry,
};
use crate::filesystem::path_guard::{resolve_within_workspace, validate_workspace_root};
use crate::filesystem::reveal::reveal_in_file_manager;
use crate::storage::db::{DatabaseState, WorkspaceSessionRecord};
use crate::workspace::model::{
    OpenWorkspacePayload, RecentWorkspaceStatus, StartupWorkspacePayload, WorkspaceInfo,
};
use crate::workspace::search::{
    replace_workspace_text, search_workspace_content, search_workspace_file_paths,
    WorkspaceFileMatch, WorkspaceReplaceResult, WorkspaceTextSearchResponse,
};
use crate::workspace::watcher::WorkspaceWatcherState;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tauri_plugin_dialog::DialogExt;

fn extract_workspace_name(root: &Path) -> String {
    root.file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| root.to_string_lossy().into_owned())
}

fn open_workspace_internal(
    app: &tauri::AppHandle,
    db: &DatabaseState,
    watcher: &WorkspaceWatcherState,
    raw_path: &str,
) -> Result<OpenWorkspacePayload, String> {
    let canonical_root = validate_workspace_root(raw_path)?;
    let root_str = canonical_root.to_string_lossy().into_owned();
    let name = extract_workspace_name(&canonical_root);

    db.record_workspace_open(&root_str, &name)?;
    let mut session = db.load_workspace_session(&root_str)?;
    if let Some(ref mut sess) = session {
        let mut seen_pins = HashSet::new();
        let mut valid_pins = Vec::new();
        for raw_pin in &sess.pinned_folders {
            if let Ok(resolved) = resolve_within_workspace(&canonical_root, raw_pin, false) {
                if resolved.is_dir() {
                    let pin_str = resolved.to_string_lossy().into_owned();
                    let dedup_key = if cfg!(windows) {
                        pin_str.to_ascii_lowercase()
                    } else {
                        pin_str.clone()
                    };
                    if seen_pins.insert(dedup_key) {
                        valid_pins.push(pin_str);
                    }
                }
            }
        }
        sess.pinned_folders = valid_pins;

        sess.active_explorer_view = sess.active_explorer_view.as_ref().and_then(|raw_view| {
            let resolved = resolve_within_workspace(&canonical_root, raw_view, false).ok()?;
            if !resolved.is_dir() {
                return None;
            }
            let view_str = resolved.to_string_lossy().into_owned();
            let view_key = if cfg!(windows) {
                view_str.to_ascii_lowercase()
            } else {
                view_str.clone()
            };
            if seen_pins.contains(&view_key) {
                Some(view_str)
            } else {
                None
            }
        });

        let mut valid_pe: HashMap<String, Vec<String>> = HashMap::new();
        for (raw_view_key, folders) in &sess.pinned_expanded_folders {
            if let Ok(resolved_view) =
                resolve_within_workspace(&canonical_root, raw_view_key, false)
            {
                if resolved_view.is_dir() {
                    let view_str = resolved_view.to_string_lossy().into_owned();
                    let view_check = if cfg!(windows) {
                        view_str.to_ascii_lowercase()
                    } else {
                        view_str.clone()
                    };
                    if seen_pins.contains(&view_check) {
                        let valid_folders: Vec<String> = folders
                            .iter()
                            .filter_map(|f| {
                                resolve_within_workspace(&canonical_root, f, false)
                                    .ok()
                                    .filter(|p| p.is_dir())
                                    .map(|p| p.to_string_lossy().into_owned())
                            })
                            .collect();
                        valid_pe.insert(view_str, valid_folders);
                    }
                }
            }
        }
        sess.pinned_expanded_folders = valid_pe;
    }

    let include_hidden = session
        .as_ref()
        .map(|s| s.show_hidden_files)
        .unwrap_or(true);

    let root_entries = list_directory_entries(&root_str, &root_str, include_hidden)?;
    watcher.start_watching(app.clone(), canonical_root)?;

    let recent_workspaces = db
        .list_recent_workspaces(12)?
        .into_iter()
        .map(RecentWorkspaceStatus::from)
        .collect();

    Ok(OpenWorkspacePayload {
        workspace: WorkspaceInfo {
            root_path: root_str,
            name,
        },
        root_entries,
        session,
        recent_workspaces,
    })
}

/// Opens a native folder picker dialog and activates the selected single-folder workspace.
#[tauri::command]
pub async fn pick_workspace_folder(
    app: tauri::AppHandle,
    db: tauri::State<'_, DatabaseState>,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
) -> Result<Option<OpenWorkspacePayload>, String> {
    let selected = app
        .dialog()
        .file()
        .set_title("Open Folder")
        .blocking_pick_folder();

    let Some(folder_path) = selected else {
        return Ok(None);
    };

    let path = folder_path
        .into_path()
        .map_err(|err| format!("Unsupported folder path selection: {err}"))?;

    open_workspace_internal(&app, &db, &watcher, &path.to_string_lossy()).map(Some)
}

/// Opens an explicit workspace directory path, restores session metadata, and starts watching.
#[tauri::command]
pub async fn open_workspace(
    app: tauri::AppHandle,
    db: tauri::State<'_, DatabaseState>,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    path: String,
) -> Result<OpenWorkspacePayload, String> {
    open_workspace_internal(&app, &db, &watcher, &path)
}

/// Closes the active workspace, stops watching, and clears last-active startup restoration.
#[tauri::command]
pub fn close_workspace(
    db: tauri::State<'_, DatabaseState>,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
) -> Result<(), String> {
    watcher.stop_watching();
    db.clear_last_workspace_path()
}

/// Restores the last active workspace on startup if still valid and accessible, or
/// returns recent workspaces and persisted preferences for the Welcome Screen.
#[tauri::command]
pub async fn get_startup_workspace_state(
    app: tauri::AppHandle,
    db: tauri::State<'_, DatabaseState>,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
) -> Result<StartupWorkspacePayload, String> {
    let theme = db.get_preference("theme")?;
    let sidebar_visible = db
        .get_preference("sidebar_visible")?
        .map(|v| v != "false")
        .unwrap_or(true);
    let sidebar_width = db
        .get_preference("sidebar_width")?
        .and_then(|v| v.parse::<i64>().ok())
        .map(|w| w.clamp(180, 560))
        .unwrap_or(260);
    let show_hidden_files = db
        .get_preference("show_hidden_files")?
        .map(|v| v != "false")
        .unwrap_or(true);

    let last_path = db.get_last_workspace_path()?;
    let mut opened = None;
    let mut missing_workspace_path = None;

    if let Some(ref raw_path) = last_path {
        match open_workspace_internal(&app, &db, &watcher, raw_path) {
            Ok(payload) => opened = Some(payload),
            Err(_) => {
                missing_workspace_path = Some(raw_path.clone());
                let _ = db.clear_last_workspace_path();
            }
        }
    }

    let recent_workspaces = db
        .list_recent_workspaces(12)?
        .into_iter()
        .map(RecentWorkspaceStatus::from)
        .collect();

    Ok(StartupWorkspacePayload {
        opened,
        missing_workspace_path,
        recent_workspaces,
        theme,
        sidebar_visible,
        sidebar_width,
        show_hidden_files,
    })
}

#[tauri::command]
pub fn list_recent_workspaces(
    db: tauri::State<'_, DatabaseState>,
) -> Result<Vec<RecentWorkspaceStatus>, String> {
    Ok(db
        .list_recent_workspaces(12)?
        .into_iter()
        .map(RecentWorkspaceStatus::from)
        .collect())
}

#[tauri::command]
pub fn remove_recent_workspace(
    db: tauri::State<'_, DatabaseState>,
    root_path: String,
) -> Result<(), String> {
    db.remove_workspace(&root_path)
}

/// Lazily scans immediate children of `dir_path` off the UI thread.
#[tauri::command]
pub async fn list_directory(
    workspace_root: String,
    dir_path: String,
    include_hidden: bool,
) -> Result<Vec<WorkspaceEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        list_directory_entries(&workspace_root, &dir_path, include_hidden)
    })
    .await
    .map_err(|err| format!("Directory listing task failed: {err}"))?
}

#[tauri::command]
pub async fn create_workspace_file_cmd(
    workspace_root: String,
    parent_dir: String,
    name: String,
) -> Result<WorkspaceEntry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        create_workspace_file(&workspace_root, &parent_dir, &name)
    })
    .await
    .map_err(|err| format!("Create file task failed: {err}"))?
}

#[tauri::command]
pub async fn create_workspace_folder_cmd(
    workspace_root: String,
    parent_dir: String,
    name: String,
) -> Result<WorkspaceEntry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        create_workspace_folder(&workspace_root, &parent_dir, &name)
    })
    .await
    .map_err(|err| format!("Create folder task failed: {err}"))?
}

#[tauri::command]
pub async fn rename_workspace_entry_cmd(
    workspace_root: String,
    source_path: String,
    new_name: String,
) -> Result<WorkspaceEntry, String> {
    tauri::async_runtime::spawn_blocking(move || {
        rename_workspace_entry(&workspace_root, &source_path, &new_name)
    })
    .await
    .map_err(|err| format!("Rename task failed: {err}"))?
}

#[tauri::command]
pub async fn delete_workspace_entry_cmd(
    workspace_root: String,
    target_path: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        delete_workspace_entry_to_trash(&workspace_root, &target_path)
    })
    .await
    .map_err(|err| format!("Delete-to-Trash task failed: {err}"))?
}

#[tauri::command]
pub fn reveal_workspace_entry_cmd(
    workspace_root: String,
    target_path: String,
) -> Result<(), String> {
    reveal_in_file_manager(&workspace_root, &target_path)
}

#[tauri::command]
pub fn save_workspace_session(
    db: tauri::State<'_, DatabaseState>,
    session: WorkspaceSessionRecord,
) -> Result<(), String> {
    db.save_workspace_session(&session)
}

#[tauri::command]
pub fn set_app_preference(
    db: tauri::State<'_, DatabaseState>,
    key: String,
    value: String,
) -> Result<(), String> {
    db.set_preference(&key, &value)
}

#[tauri::command]
pub fn get_app_preference(
    db: tauri::State<'_, DatabaseState>,
    key: String,
) -> Result<Option<String>, String> {
    db.get_preference(&key)
}

#[tauri::command]
pub async fn workspace_search_files(
    workspace_root: String,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<WorkspaceFileMatch>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        search_workspace_file_paths(&workspace_root, &query, limit.unwrap_or(150))
    })
    .await
    .map_err(|err| format!("Workspace file search failed: {err}"))?
}

#[tauri::command]
pub async fn workspace_search_text(
    workspace_root: String,
    query: String,
    case_sensitive: bool,
    whole_word: bool,
    include_filter: Option<String>,
    limit: Option<usize>,
) -> Result<WorkspaceTextSearchResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        search_workspace_content(
            &workspace_root,
            &query,
            case_sensitive,
            whole_word,
            include_filter.as_deref(),
            limit.unwrap_or(300),
        )
    })
    .await
    .map_err(|err| format!("Workspace content search failed: {err}"))?
}

#[tauri::command]
pub async fn workspace_replace_in_files(
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    workspace_root: String,
    query: String,
    replacement: String,
    case_sensitive: bool,
    whole_word: bool,
    file_paths: Vec<String>,
) -> Result<WorkspaceReplaceResult, String> {
    let watcher_clone = watcher.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        replace_workspace_text(
            &watcher_clone,
            &workspace_root,
            &query,
            &replacement,
            case_sensitive,
            whole_word,
            &file_paths,
        )
    })
    .await
    .map_err(|err| format!("Workspace replace failed: {err}"))?
}

use crate::extensions::manager::{ExtensionDescriptor, ExtensionManagerState};
use crate::storage::db::DatabaseState;
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub async fn ext_pick_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    let selected = app
        .dialog()
        .file()
        .set_title("Select SUTRA Extension Folder")
        .blocking_pick_folder();
    let Some(folder_path) = selected else {
        return Ok(None);
    };
    let path = folder_path
        .into_path()
        .map_err(|err| format!("Failed resolving selected folder path: {err}"))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[tauri::command]
pub fn ext_discover(
    db: tauri::State<'_, DatabaseState>,
    ext: tauri::State<'_, ExtensionManagerState>,
) -> Vec<ExtensionDescriptor> {
    ext.discover_extensions(&db)
}

#[tauri::command]
pub fn ext_install_from_folder(
    db: tauri::State<'_, DatabaseState>,
    ext: tauri::State<'_, ExtensionManagerState>,
    source_folder: String,
) -> Result<ExtensionDescriptor, String> {
    ext.install_from_folder(&db, &source_folder)
}

#[tauri::command]
pub fn ext_set_enabled(
    db: tauri::State<'_, DatabaseState>,
    ext: tauri::State<'_, ExtensionManagerState>,
    extension_id: String,
    enabled: bool,
) -> Result<(), String> {
    ext.set_enabled(&db, &extension_id, enabled)
}

#[tauri::command]
pub fn ext_set_permissions(
    db: tauri::State<'_, DatabaseState>,
    ext: tauri::State<'_, ExtensionManagerState>,
    extension_id: String,
    permissions: Vec<String>,
) -> Result<Vec<String>, String> {
    ext.set_permissions(&db, &extension_id, permissions)
}

#[tauri::command]
pub fn ext_uninstall(
    db: tauri::State<'_, DatabaseState>,
    ext: tauri::State<'_, ExtensionManagerState>,
    extension_id: String,
) -> Result<(), String> {
    ext.uninstall_extension(&db, &extension_id)
}

#[tauri::command]
pub fn ext_scoped_read_file(
    db: tauri::State<'_, DatabaseState>,
    ext: tauri::State<'_, ExtensionManagerState>,
    extension_id: String,
    workspace_root: Option<String>,
    relative_path: String,
) -> Result<String, String> {
    ext.scoped_read_workspace_file(
        &db,
        &extension_id,
        workspace_root.as_deref(),
        &relative_path,
    )
}

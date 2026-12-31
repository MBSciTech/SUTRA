use crate::filesystem::file_io::{read_text_file, write_text_file, FileReadResult, FileSaveResult};
use crate::workspace::watcher::WorkspaceWatcherState;
use std::path::Path;
use tauri_plugin_dialog::DialogExt;

/// Opens a native file picker dialog and reads the selected UTF-8 text file.
#[tauri::command]
pub async fn open_file(app: tauri::AppHandle) -> Result<Option<FileReadResult>, String> {
    let selected = app
        .dialog()
        .file()
        .set_title("Open File")
        .blocking_pick_file();

    let Some(file_path) = selected else {
        return Ok(None);
    };

    let path = file_path
        .into_path()
        .map_err(|err| format!("Unsupported file path selection: {err}"))?;

    read_text_file(&path.to_string_lossy()).map(Some)
}

/// Reads an explicit file path from disk through the controlled filesystem boundary.
#[tauri::command]
pub fn read_file(path: String) -> Result<FileReadResult, String> {
    read_text_file(&path)
}

/// Saves document content to an existing file path.
#[tauri::command]
pub fn save_file(
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    path: String,
    content: String,
    line_ending: Option<String>,
) -> Result<FileSaveResult, String> {
    watcher.record_internal_write(Path::new(&path));
    let result = write_text_file(&path, &content, line_ending.as_deref())?;
    watcher.record_internal_write(Path::new(&result.path));
    Ok(result)
}

/// Opens a native Save As dialog and writes document content to the chosen path.
#[tauri::command]
pub async fn save_file_as(
    app: tauri::AppHandle,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    default_name: Option<String>,
    content: String,
    line_ending: Option<String>,
) -> Result<Option<FileSaveResult>, String> {
    let mut dialog = app.dialog().file().set_title("Save As");

    if let Some(name) = default_name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        dialog = dialog.set_file_name(name);
    }

    let selected = dialog.blocking_save_file();

    let Some(file_path) = selected else {
        return Ok(None);
    };

    let path = file_path
        .into_path()
        .map_err(|err| format!("Unsupported save path selection: {err}"))?;

    let result = write_text_file(&path.to_string_lossy(), &content, line_ending.as_deref())?;
    watcher.record_internal_write(Path::new(&result.path));
    Ok(Some(result))
}

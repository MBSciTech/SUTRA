use crate::storage::db::{DatabaseState, PanelLayoutRecord, TerminalWorkspacePersistenceRecord};
use crate::terminal::pty::{
    CreateTerminalRequest, TerminalEmitter, TerminalManagerState, TerminalSessionInfo,
};
use crate::terminal::shells::DiscoveredShell;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTerminalPayload {
    pub id: Option<String>,
    pub name: Option<String>,
    pub shell_id: Option<String>,
    pub shell_executable: Option<String>,
    pub cwd: Option<String>,
    pub workspace_root: Option<String>,
    pub cols: Option<u16>,
    pub rows: Option<u16>,
}

#[tauri::command]
pub async fn list_available_shells(
    terminal: tauri::State<'_, TerminalManagerState>,
    refresh: Option<bool>,
) -> Result<Vec<DiscoveredShell>, String> {
    terminal.list_shells(refresh.unwrap_or(false))
}

#[tauri::command]
pub async fn create_terminal_session(
    app: tauri::AppHandle,
    terminal: tauri::State<'_, TerminalManagerState>,
    options: CreateTerminalPayload,
) -> Result<TerminalSessionInfo, String> {
    terminal.create_session(
        TerminalEmitter::Tauri(app),
        CreateTerminalRequest {
            id: options.id,
            name: options.name,
            shell_id: options.shell_id,
            shell_executable: options.shell_executable,
            requested_cwd: options.cwd,
            fallback_workspace_root: options.workspace_root,
            cols: options.cols.unwrap_or(80),
            rows: options.rows.unwrap_or(24),
        },
    )
}

#[tauri::command]
pub fn write_terminal_input(
    terminal: tauri::State<'_, TerminalManagerState>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    terminal.write_input(&session_id, &data)
}

#[tauri::command]
pub fn resize_terminal_session(
    terminal: tauri::State<'_, TerminalManagerState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    terminal.resize_session(&session_id, cols, rows)
}

#[tauri::command]
pub fn rename_terminal_session(
    terminal: tauri::State<'_, TerminalManagerState>,
    session_id: String,
    name: String,
) -> Result<(), String> {
    terminal.rename_session(&session_id, &name)
}

#[tauri::command]
pub fn close_terminal_session(
    terminal: tauri::State<'_, TerminalManagerState>,
    session_id: String,
) -> Result<(), String> {
    terminal.close_session(&session_id)
}

#[tauri::command]
pub async fn restart_terminal_session(
    app: tauri::AppHandle,
    terminal: tauri::State<'_, TerminalManagerState>,
    session_id: String,
    workspace_root: Option<String>,
    cols: Option<u16>,
    rows: Option<u16>,
) -> Result<TerminalSessionInfo, String> {
    terminal.restart_session(
        TerminalEmitter::Tauri(app),
        &session_id,
        workspace_root.as_deref(),
        cols.unwrap_or(80),
        rows.unwrap_or(24),
    )
}

#[tauri::command]
pub fn save_panel_layout(
    db: tauri::State<'_, DatabaseState>,
    scope_key: String,
    layout: PanelLayoutRecord,
) -> Result<(), String> {
    db.save_panel_layout(&scope_key, &layout)
}

#[tauri::command]
pub fn load_panel_layout(
    db: tauri::State<'_, DatabaseState>,
    scope_key: String,
) -> Result<Option<PanelLayoutRecord>, String> {
    db.load_panel_layout(&scope_key)
}

#[tauri::command]
pub fn save_terminal_workspace_state(
    db: tauri::State<'_, DatabaseState>,
    record: TerminalWorkspacePersistenceRecord,
) -> Result<(), String> {
    db.save_terminal_state(&record)
}

#[tauri::command]
pub fn load_terminal_workspace_state(
    db: tauri::State<'_, DatabaseState>,
    scope_key: String,
) -> Result<Option<TerminalWorkspacePersistenceRecord>, String> {
    db.load_terminal_state(&scope_key)
}

use crate::language::client::{LspEventSink, LspRange, LspStatusEvent};
use crate::language::manager::{
    apply_edits_to_workspace_file, load_lsp_overrides, normalize_workspace_key, save_lsp_override,
    LspCodeActionItem, LspCompletionItem, LspFileEditBatch, LspHoverInfo, LspLocationItem,
    LspManagerState, LspSemanticToken, LspSymbolItem, LspTextChange, LspTextEdit,
};
use crate::language::registry::{LspServerDiscoveryInfo, LspServerUserConfig};
use crate::storage::db::DatabaseState;
use crate::workspace::watcher::WorkspaceWatcherState;
use serde_json::Value;
use tauri::AppHandle;

#[tauri::command]
pub fn lsp_discover_servers(
    lsp: tauri::State<'_, LspManagerState>,
    db: tauri::State<'_, DatabaseState>,
) -> Vec<LspServerDiscoveryInfo> {
    lsp.discover_servers(&db)
}

#[tauri::command]
pub fn lsp_update_server_config(
    app: AppHandle,
    lsp: tauri::State<'_, LspManagerState>,
    db: tauri::State<'_, DatabaseState>,
    server_id: String,
    config: LspServerUserConfig,
    workspace_root: Option<String>,
) -> Result<Vec<LspServerDiscoveryInfo>, String> {
    let overrides = save_lsp_override(&db, &server_id, config)?;
    lsp.stop_server(workspace_root.as_deref(), &server_id);
    if let Some(ws) = workspace_root.as_deref() {
        let _ = lsp.ensure_server_for_language(
            LspEventSink::Tauri(app),
            &overrides,
            Some(ws),
            &server_id,
        );
    }
    Ok(crate::language::registry::discover_all_servers(&overrides))
}

#[tauri::command]
pub async fn lsp_restart_server(
    app: AppHandle,
    lsp: tauri::State<'_, LspManagerState>,
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
    language_id: String,
    server_id: String,
) -> Result<Option<LspStatusEvent>, String> {
    lsp.stop_server(workspace_root.as_deref(), &server_id);
    let overrides = load_lsp_overrides(&db);
    lsp.ensure_server_for_language(
        LspEventSink::Tauri(app),
        &overrides,
        workspace_root.as_deref(),
        &language_id,
    )
}

#[tauri::command]
pub fn lsp_stop_workspace_servers(
    lsp: tauri::State<'_, LspManagerState>,
    workspace_root: Option<String>,
) -> Result<(), String> {
    lsp.stop_workspace_servers(workspace_root.as_deref());
    Ok(())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn lsp_did_open(
    app: AppHandle,
    lsp: tauri::State<'_, LspManagerState>,
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
    path_or_uri: String,
    language_id: String,
    version: i64,
    text: String,
) -> Result<Option<LspStatusEvent>, String> {
    let overrides = load_lsp_overrides(&db);
    lsp.did_open(
        LspEventSink::Tauri(app),
        &overrides,
        workspace_root.as_deref(),
        &path_or_uri,
        &language_id,
        version,
        &text,
    )
}

#[tauri::command]
pub fn lsp_did_change(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    version: i64,
    changes: Vec<LspTextChange>,
    full_text: String,
) -> Result<(), String> {
    lsp.did_change(&path_or_uri, version, changes, &full_text)
}

#[tauri::command]
pub fn lsp_did_save(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    text: Option<String>,
) -> Result<(), String> {
    lsp.did_save(&path_or_uri, text)
}

#[tauri::command]
pub fn lsp_did_close(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
) -> Result<(), String> {
    lsp.did_close(&path_or_uri)
}

#[tauri::command]
pub async fn lsp_completion(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    line: u32,
    character: u32,
    trigger_character: Option<String>,
) -> Result<Vec<LspCompletionItem>, String> {
    lsp.completion(&path_or_uri, line, character, trigger_character)
}

#[tauri::command]
pub async fn lsp_hover(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    line: u32,
    character: u32,
) -> Result<Option<LspHoverInfo>, String> {
    lsp.hover(&path_or_uri, line, character)
}

#[tauri::command]
pub async fn lsp_goto(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    line: u32,
    character: u32,
    kind: String,
) -> Result<Vec<LspLocationItem>, String> {
    lsp.goto(&path_or_uri, line, character, &kind)
}

#[tauri::command]
pub async fn lsp_references(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    line: u32,
    character: u32,
    include_declaration: bool,
) -> Result<Vec<LspLocationItem>, String> {
    lsp.references(&path_or_uri, line, character, include_declaration)
}

#[tauri::command]
pub async fn lsp_document_symbols(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
) -> Result<Vec<LspSymbolItem>, String> {
    lsp.document_symbols(&path_or_uri)
}

#[tauri::command]
pub async fn lsp_workspace_symbols(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    query: String,
) -> Result<Vec<LspSymbolItem>, String> {
    lsp.workspace_symbols(&path_or_uri, &query)
}

#[tauri::command]
pub async fn lsp_rename(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    line: u32,
    character: u32,
    new_name: String,
) -> Result<Vec<LspFileEditBatch>, String> {
    lsp.rename(&path_or_uri, line, character, &new_name)
}

#[tauri::command]
pub async fn lsp_code_actions(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    range: LspRange,
    diagnostics: Vec<Value>,
) -> Result<Vec<LspCodeActionItem>, String> {
    lsp.code_actions(&path_or_uri, range, diagnostics)
}

#[tauri::command]
pub async fn lsp_execute_command(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    command: String,
    arguments: Option<Vec<Value>>,
) -> Result<Value, String> {
    lsp.execute_command(&path_or_uri, &command, arguments)
}

#[tauri::command]
pub async fn lsp_format_document(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
    range: Option<LspRange>,
    tab_size: u32,
    insert_spaces: bool,
) -> Result<Vec<LspTextEdit>, String> {
    lsp.format_document(&path_or_uri, range, tab_size, insert_spaces)
}

#[tauri::command]
pub async fn lsp_semantic_tokens(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
) -> Result<Vec<LspSemanticToken>, String> {
    lsp.semantic_tokens(&path_or_uri)
}

#[tauri::command]
pub fn lsp_cancel_requests(
    lsp: tauri::State<'_, LspManagerState>,
    path_or_uri: String,
) -> Result<(), String> {
    lsp.cancel_doc_requests(&path_or_uri);
    Ok(())
}

#[tauri::command]
pub fn lsp_apply_unopened_file_edits(
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    workspace_root: Option<String>,
    file_path: String,
    edits: Vec<LspTextEdit>,
) -> Result<(), String> {
    apply_edits_to_workspace_file(workspace_root.as_deref(), &file_path, &edits, &watcher)
}

#[tauri::command]
pub fn lsp_workspace_key(workspace_root: Option<String>) -> String {
    normalize_workspace_key(workspace_root.as_deref())
}

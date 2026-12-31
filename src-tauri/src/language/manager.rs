use crate::filesystem::file_io::{read_text_file, write_text_file};
use crate::filesystem::path_guard::{resolve_within_workspace, validate_workspace_root};
use crate::language::client::{
    lsp_uri_to_path, path_to_lsp_uri, LspClient, LspEventSink, LspPosition, LspRange,
    LspStatusEvent,
};
use crate::language::registry::{
    discover_all_servers, discover_server_info, find_server_for_language, normalize_lsp_language,
    to_lsp_protocol_language_id, LspServerDiscoveryInfo, LspServerUserConfig,
};
use crate::storage::db::DatabaseState;
use crate::workspace::watcher::WorkspaceWatcherState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const PREF_LSP_OVERRIDES: &str = "lsp_server_overrides";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspTextChange {
    pub range: Option<LspRange>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspTextEdit {
    pub range: LspRange,
    pub new_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspFileEditBatch {
    pub uri: String,
    pub path: Option<String>,
    pub edits: Vec<LspTextEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspLocationItem {
    pub uri: String,
    pub path: Option<String>,
    pub range: LspRange,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCompletionItem {
    pub label: String,
    pub kind: Option<u64>,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub insert_text: Option<String>,
    pub insert_text_format: Option<u64>,
    pub filter_text: Option<String>,
    pub sort_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspHoverInfo {
    pub contents: String,
    pub range: Option<LspRange>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspSymbolItem {
    pub name: String,
    pub detail: Option<String>,
    pub kind: u64,
    pub uri: String,
    pub path: Option<String>,
    pub range: LspRange,
    pub container_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspCodeActionItem {
    pub title: String,
    pub kind: Option<String>,
    pub is_preferred: bool,
    pub edits: Vec<LspFileEditBatch>,
    pub command: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspSemanticToken {
    pub line: u32,
    pub start_char: u32,
    pub length: u32,
    pub token_type: String,
    pub modifiers: Vec<String>,
}

struct OpenDocumentEntry {
    workspace_key: String,
    server_id: String,
}

type LspServerMap = Arc<Mutex<HashMap<(String, String), Arc<LspClient>>>>;

#[derive(Clone)]
pub struct LspManagerState {
    servers: LspServerMap,
    open_docs: Arc<Mutex<HashMap<String, OpenDocumentEntry>>>,
}

pub fn normalize_workspace_key(workspace_root: Option<&str>) -> String {
    match workspace_root.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            #[cfg(windows)]
            {
                raw.replace('\\', "/").to_ascii_lowercase()
            }
            #[cfg(not(windows))]
            {
                raw.to_string()
            }
        }
        None => "__global__".to_string(),
    }
}

pub fn load_lsp_overrides(db: &DatabaseState) -> HashMap<String, LspServerUserConfig> {
    let Ok(Some(raw)) = db.get_preference(PREF_LSP_OVERRIDES) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_lsp_override(
    db: &DatabaseState,
    server_id: &str,
    config: LspServerUserConfig,
) -> Result<HashMap<String, LspServerUserConfig>, String> {
    let mut map = load_lsp_overrides(db);
    map.insert(server_id.to_string(), config);
    let json_str = serde_json::to_string(&map)
        .map_err(|err| format!("Failed to serialize LSP settings: {err}"))?;
    db.set_preference(PREF_LSP_OVERRIDES, &json_str)?;
    Ok(map)
}

impl LspManagerState {
    pub fn new() -> Self {
        Self {
            servers: Arc::new(Mutex::new(HashMap::new())),
            open_docs: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn discover_servers(&self, db: &DatabaseState) -> Vec<LspServerDiscoveryInfo> {
        let overrides = load_lsp_overrides(db);
        discover_all_servers(&overrides)
    }

    pub fn ensure_server_for_language(
        &self,
        sink: LspEventSink,
        overrides: &HashMap<String, LspServerUserConfig>,
        workspace_root: Option<&str>,
        language_id: &str,
    ) -> Result<Option<LspStatusEvent>, String> {
        let Some(spec) = find_server_for_language(language_id) else {
            return Ok(None);
        };
        let info = discover_server_info(&spec, overrides);
        let ws_key = normalize_workspace_key(workspace_root);

        if !info.enabled {
            let status = LspStatusEvent {
                workspace_key: ws_key,
                server_id: info.id,
                languages: info.languages,
                status: "stopped".to_string(),
                message: Some("Disabled in Language Server settings.".to_string()),
                capabilities: None,
            };
            sink.emit_status(status.clone());
            return Ok(Some(status));
        }

        if !info.available {
            let status = LspStatusEvent {
                workspace_key: ws_key,
                server_id: info.id,
                languages: info.languages,
                status: "unavailable".to_string(),
                message: Some(format!(
                    "Executable '{}' not found. Install: {}",
                    info.command, info.install_hint
                )),
                capabilities: None,
            };
            sink.emit_status(status.clone());
            return Ok(Some(status));
        }

        let key = (ws_key.clone(), info.id.clone());
        if let Ok(guard) = self.servers.lock() {
            if let Some(existing) = guard.get(&key) {
                if existing.is_alive() {
                    let caps = existing.capabilities_snapshot();
                    return Ok(Some(LspStatusEvent {
                        workspace_key: ws_key,
                        server_id: info.id,
                        languages: info.languages,
                        status: "ready".to_string(),
                        message: None,
                        capabilities: Some(caps),
                    }));
                }
            }
        }

        let executable = info.resolved_executable.unwrap_or(info.command);
        let client = LspClient::spawn_and_initialize(
            &ws_key,
            workspace_root,
            &info.id,
            info.languages.clone(),
            &executable,
            &info.args,
            sink,
        )?;
        let caps = client.capabilities_snapshot();

        if let Ok(mut guard) = self.servers.lock() {
            if let Some(old) = guard.insert(key, client) {
                old.shutdown();
            }
        }

        Ok(Some(LspStatusEvent {
            workspace_key: ws_key,
            server_id: info.id,
            languages: info.languages,
            status: "ready".to_string(),
            message: None,
            capabilities: Some(caps),
        }))
    }

    pub fn stop_server(&self, workspace_root: Option<&str>, server_id: &str) {
        let ws_key = normalize_workspace_key(workspace_root);
        let removed = if let Ok(mut guard) = self.servers.lock() {
            guard.remove(&(ws_key, server_id.to_string()))
        } else {
            None
        };
        if let Some(client) = removed {
            client.shutdown();
        }
    }

    pub fn stop_workspace_servers(&self, workspace_root: Option<&str>) {
        let ws_key = normalize_workspace_key(workspace_root);
        let to_stop: Vec<Arc<LspClient>> = if let Ok(mut guard) = self.servers.lock() {
            let matching_keys: Vec<(String, String)> = guard
                .keys()
                .filter(|(k, _)| k == &ws_key)
                .cloned()
                .collect();
            matching_keys
                .into_iter()
                .filter_map(|k| guard.remove(&k))
                .collect()
        } else {
            Vec::new()
        };
        for client in to_stop {
            client.shutdown();
        }
    }

    pub fn shutdown_all(&self) {
        let all: Vec<Arc<LspClient>> = if let Ok(mut guard) = self.servers.lock() {
            guard.drain().map(|(_, v)| v).collect()
        } else {
            Vec::new()
        };
        for client in all {
            client.shutdown();
        }
    }

    fn get_client_for_doc(&self, path_or_uri: &str) -> Result<(Arc<LspClient>, String), String> {
        let uri = path_to_lsp_uri(path_or_uri)?;
        let (ws_key, server_id) = {
            let guard = self
                .open_docs
                .lock()
                .map_err(|_| "Open docs lock poisoned".to_string())?;
            let entry = guard.get(&uri).ok_or_else(|| {
                "Document is not synchronized with any active language server.".to_string()
            })?;
            (entry.workspace_key.clone(), entry.server_id.clone())
        };

        let guard = self
            .servers
            .lock()
            .map_err(|_| "LSP servers lock poisoned".to_string())?;
        let client = guard
            .get(&(ws_key, server_id))
            .cloned()
            .filter(|c| c.is_alive())
            .ok_or_else(|| "Language server is not running.".to_string())?;
        Ok((client, uri))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn did_open(
        &self,
        sink: LspEventSink,
        overrides: &HashMap<String, LspServerUserConfig>,
        workspace_root: Option<&str>,
        path_or_uri: &str,
        language_id: &str,
        version: i64,
        text: &str,
    ) -> Result<Option<LspStatusEvent>, String> {
        let norm_lang = normalize_lsp_language(language_id);
        let status =
            self.ensure_server_for_language(sink, overrides, workspace_root, &norm_lang)?;
        let Some(ref st) = status else {
            return Ok(None);
        };
        if st.status != "ready" {
            return Ok(status);
        }

        let uri = path_to_lsp_uri(path_or_uri)?;
        let ws_key = normalize_workspace_key(workspace_root);
        let proto_lang = to_lsp_protocol_language_id(&norm_lang);

        let client = {
            let guard = self
                .servers
                .lock()
                .map_err(|_| "LSP servers lock poisoned".to_string())?;
            guard.get(&(ws_key.clone(), st.server_id.clone())).cloned()
        };

        if let Some(c) = client {
            c.send_notification(
                "textDocument/didOpen",
                json!({
                    "textDocument": {
                        "uri": uri,
                        "languageId": proto_lang,
                        "version": version,
                        "text": text,
                    }
                }),
            )?;
            if let Ok(mut docs) = self.open_docs.lock() {
                docs.insert(
                    uri.clone(),
                    OpenDocumentEntry {
                        workspace_key: ws_key,
                        server_id: st.server_id.clone(),
                    },
                );
            }
        }

        Ok(status)
    }

    pub fn did_change(
        &self,
        path_or_uri: &str,
        version: i64,
        changes: Vec<LspTextChange>,
        full_text: &str,
    ) -> Result<(), String> {
        let Ok((client, uri)) = self.get_client_for_doc(path_or_uri) else {
            return Ok(());
        };
        let caps = client.capabilities_snapshot();
        if caps.sync_kind == 0 {
            return Ok(());
        }

        let content_changes = if caps.sync_kind == 2 && !changes.is_empty() {
            changes
                .into_iter()
                .map(|c| match c.range {
                    Some(r) => json!({ "range": r, "text": c.text }),
                    None => json!({ "text": c.text }),
                })
                .collect::<Vec<_>>()
        } else {
            vec![json!({ "text": full_text })]
        };

        client.send_notification(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": content_changes,
            }),
        )
    }

    pub fn did_save(&self, path_or_uri: &str, text: Option<String>) -> Result<(), String> {
        let Ok((client, uri)) = self.get_client_for_doc(path_or_uri) else {
            return Ok(());
        };
        client.send_notification(
            "textDocument/didSave",
            json!({
                "textDocument": { "uri": uri },
                "text": text,
            }),
        )
    }

    pub fn did_close(&self, path_or_uri: &str) -> Result<(), String> {
        let uri = path_to_lsp_uri(path_or_uri)?;
        let entry = if let Ok(mut docs) = self.open_docs.lock() {
            docs.remove(&uri)
        } else {
            None
        };
        let Some(doc) = entry else {
            return Ok(());
        };
        let client = if let Ok(guard) = self.servers.lock() {
            guard.get(&(doc.workspace_key, doc.server_id)).cloned()
        } else {
            None
        };
        if let Some(c) = client {
            let _ = c.send_notification(
                "textDocument/didClose",
                json!({ "textDocument": { "uri": uri } }),
            );
        }
        Ok(())
    }

    pub fn completion(
        &self,
        path_or_uri: &str,
        line: u32,
        character: u32,
        trigger_character: Option<String>,
    ) -> Result<Vec<LspCompletionItem>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        let caps = client.capabilities_snapshot();
        if !caps.completion {
            return Ok(Vec::new());
        }
        let context = match trigger_character {
            Some(ch) => json!({ "triggerKind": 2, "triggerCharacter": ch }),
            None => json!({ "triggerKind": 1 }),
        };
        let res = client.send_request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "context": context,
            }),
            Duration::from_secs(6),
        )?;

        Ok(parse_completion_items(res))
    }

    pub fn hover(
        &self,
        path_or_uri: &str,
        line: u32,
        character: u32,
    ) -> Result<Option<LspHoverInfo>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        if !client.capabilities_snapshot().hover {
            return Ok(None);
        }
        let res = client.send_request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
            }),
            Duration::from_secs(5),
        )?;
        Ok(parse_hover_response(res))
    }

    pub fn goto(
        &self,
        path_or_uri: &str,
        line: u32,
        character: u32,
        kind: &str,
    ) -> Result<Vec<LspLocationItem>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        let caps = client.capabilities_snapshot();
        let (method, supported) = match kind {
            "declaration" => ("textDocument/declaration", caps.declaration),
            "typeDefinition" => ("textDocument/typeDefinition", caps.type_definition),
            "implementation" => ("textDocument/implementation", caps.implementation),
            _ => ("textDocument/definition", caps.definition),
        };
        if !supported {
            return Ok(Vec::new());
        }
        let res = client.send_request(
            method,
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
            }),
            Duration::from_secs(6),
        )?;
        Ok(parse_locations(res))
    }

    pub fn references(
        &self,
        path_or_uri: &str,
        line: u32,
        character: u32,
        include_declaration: bool,
    ) -> Result<Vec<LspLocationItem>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        if !client.capabilities_snapshot().references {
            return Ok(Vec::new());
        }
        let res = client.send_request(
            "textDocument/references",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "context": { "includeDeclaration": include_declaration },
            }),
            Duration::from_secs(8),
        )?;
        Ok(parse_locations(res))
    }

    pub fn document_symbols(&self, path_or_uri: &str) -> Result<Vec<LspSymbolItem>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        if !client.capabilities_snapshot().document_symbol {
            return Ok(Vec::new());
        }
        let res = client.send_request(
            "textDocument/documentSymbol",
            json!({ "textDocument": { "uri": uri } }),
            Duration::from_secs(6),
        )?;
        Ok(parse_symbols(res, &uri))
    }

    pub fn workspace_symbols(
        &self,
        path_or_uri: &str,
        query: &str,
    ) -> Result<Vec<LspSymbolItem>, String> {
        let (client, _) = self.get_client_for_doc(path_or_uri)?;
        if !client.capabilities_snapshot().workspace_symbol {
            return Ok(Vec::new());
        }
        let res = client.send_request(
            "workspace/symbol",
            json!({ "query": query }),
            Duration::from_secs(8),
        )?;
        Ok(parse_symbols(res, ""))
    }

    pub fn rename(
        &self,
        path_or_uri: &str,
        line: u32,
        character: u32,
        new_name: &str,
    ) -> Result<Vec<LspFileEditBatch>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        if !client.capabilities_snapshot().rename {
            return Err("Active language server does not support Rename Symbol.".to_string());
        }
        let res = client.send_request(
            "textDocument/rename",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "newName": new_name,
            }),
            Duration::from_secs(8),
        )?;
        Ok(parse_workspace_edit(&res))
    }

    pub fn code_actions(
        &self,
        path_or_uri: &str,
        range: LspRange,
        diagnostics: Vec<Value>,
    ) -> Result<Vec<LspCodeActionItem>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        if !client.capabilities_snapshot().code_action {
            return Ok(Vec::new());
        }
        let res = client.send_request(
            "textDocument/codeAction",
            json!({
                "textDocument": { "uri": uri },
                "range": range,
                "context": { "diagnostics": diagnostics },
            }),
            Duration::from_secs(6),
        )?;
        Ok(parse_code_actions(res))
    }

    pub fn execute_command(
        &self,
        path_or_uri: &str,
        command: &str,
        arguments: Option<Vec<Value>>,
    ) -> Result<Value, String> {
        let (client, _) = self.get_client_for_doc(path_or_uri)?;
        client.send_request(
            "workspace/executeCommand",
            json!({
                "command": command,
                "arguments": arguments.unwrap_or_default(),
            }),
            Duration::from_secs(8),
        )
    }

    pub fn format_document(
        &self,
        path_or_uri: &str,
        range: Option<LspRange>,
        tab_size: u32,
        insert_spaces: bool,
    ) -> Result<Vec<LspTextEdit>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        let caps = client.capabilities_snapshot();
        let res = if let Some(r) = range {
            if !caps.range_formatting {
                return Ok(Vec::new());
            }
            client.send_request(
                "textDocument/rangeFormatting",
                json!({
                    "textDocument": { "uri": uri },
                    "range": r,
                    "options": { "tabSize": tab_size, "insertSpaces": insert_spaces },
                }),
                Duration::from_secs(8),
            )?
        } else {
            if !caps.formatting {
                return Ok(Vec::new());
            }
            client.send_request(
                "textDocument/formatting",
                json!({
                    "textDocument": { "uri": uri },
                    "options": { "tabSize": tab_size, "insertSpaces": insert_spaces },
                }),
                Duration::from_secs(8),
            )?
        };
        Ok(parse_text_edits(&res))
    }

    pub fn semantic_tokens(&self, path_or_uri: &str) -> Result<Vec<LspSemanticToken>, String> {
        let (client, uri) = self.get_client_for_doc(path_or_uri)?;
        let caps = client.capabilities_snapshot();
        let Some((token_types, token_modifiers)) = caps.semantic_tokens_legend else {
            return Ok(Vec::new());
        };
        let res = client.send_request(
            "textDocument/semanticTokens/full",
            json!({ "textDocument": { "uri": uri } }),
            Duration::from_secs(6),
        )?;
        Ok(decode_semantic_tokens(res, &token_types, &token_modifiers))
    }

    pub fn cancel_doc_requests(&self, path_or_uri: &str) {
        if let Ok((client, _)) = self.get_client_for_doc(path_or_uri) {
            client.cancel_pending();
        }
    }
}

pub fn apply_edits_to_text(content: &str, edits: &[LspTextEdit]) -> String {
    let mut line_starts = vec![0usize];
    for (idx, b) in content.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(idx + 1);
        }
    }

    let pos_to_byte = |pos: &LspPosition| -> usize {
        let line_idx = (pos.line as usize).min(line_starts.len().saturating_sub(1));
        let start_byte = line_starts[line_idx];
        let slice = &content[start_byte..];
        let mut utf16_units = 0u32;
        let mut offset = 0usize;
        for ch in slice.chars() {
            if ch == '\n' || ch == '\r' || utf16_units >= pos.character {
                break;
            }
            utf16_units += ch.len_utf16() as u32;
            offset += ch.len_utf8();
        }
        start_byte + offset
    };

    let mut byte_edits: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|e| {
            let start = pos_to_byte(&e.range.start);
            let end = pos_to_byte(&e.range.end).max(start);
            (start, end, e.new_text.as_str())
        })
        .collect();

    // Sort descending by start offset so multi-edits do not shift earlier indices
    byte_edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let mut out = content.to_string();
    for (start, end, replacement) in byte_edits {
        out.replace_range(start..end, replacement);
    }
    out
}

pub fn apply_edits_to_workspace_file(
    workspace_root: Option<&str>,
    file_path: &str,
    edits: &[LspTextEdit],
    watcher: &WorkspaceWatcherState,
) -> Result<(), String> {
    let target = if let Some(ws) = workspace_root {
        let root = validate_workspace_root(ws)?;
        resolve_within_workspace(&root, file_path, false)?
    } else {
        let p = std::path::PathBuf::from(file_path);
        if !p.is_file() {
            return Err(format!("Target file not found: '{file_path}'"));
        }
        p
    };

    let file = read_text_file(&target.to_string_lossy())?;
    let next = apply_edits_to_text(&file.content, edits);
    let saved = write_text_file(&file.path, &next, Some(&file.line_ending))?;
    watcher.record_internal_write(std::path::Path::new(&saved.path));
    Ok(())
}

fn extract_markdown_or_text(val: Option<&Value>) -> Option<String> {
    let v = val?;
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(obj) => obj
            .get("value")
            .and_then(|x| x.as_str())
            .map(ToString::to_string),
        Value::Array(arr) => {
            let parts: Vec<String> = arr
                .iter()
                .filter_map(|item| extract_markdown_or_text(Some(item)))
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n\n"))
            }
        }
        _ => None,
    }
}

fn parse_completion_items(val: Value) -> Vec<LspCompletionItem> {
    let raw_items = match val {
        Value::Array(arr) => arr,
        Value::Object(mut obj) => obj
            .remove("items")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    raw_items
        .into_iter()
        .filter_map(|item| {
            let label = item.get("label")?.as_str()?.to_string();
            let kind = item.get("kind").and_then(|v| v.as_u64());
            let detail = item
                .get("detail")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let documentation = extract_markdown_or_text(item.get("documentation"));
            let insert_text = item
                .get("insertText")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let insert_text_format = item.get("insertTextFormat").and_then(|v| v.as_u64());
            let filter_text = item
                .get("filterText")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let sort_text = item
                .get("sortText")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            Some(LspCompletionItem {
                label,
                kind,
                detail,
                documentation,
                insert_text,
                insert_text_format,
                filter_text,
                sort_text,
            })
        })
        .take(200)
        .collect()
}

fn parse_hover_response(val: Value) -> Option<LspHoverInfo> {
    let contents = extract_markdown_or_text(val.get("contents"))?;
    if contents.trim().is_empty() {
        return None;
    }
    let range = val
        .get("range")
        .cloned()
        .and_then(|r| serde_json::from_value::<LspRange>(r).ok());
    Some(LspHoverInfo { contents, range })
}

fn parse_locations(val: Value) -> Vec<LspLocationItem> {
    let items = match val {
        Value::Array(arr) => arr,
        Value::Object(_) => vec![val],
        _ => Vec::new(),
    };

    items
        .into_iter()
        .filter_map(|item| {
            if let Some(uri) = item.get("targetUri").and_then(|v| v.as_str()) {
                let range_val = item
                    .get("targetSelectionRange")
                    .or_else(|| item.get("targetRange"))?
                    .clone();
                let range: LspRange = serde_json::from_value(range_val).ok()?;
                return Some(LspLocationItem {
                    uri: uri.to_string(),
                    path: lsp_uri_to_path(uri),
                    range,
                });
            }
            let uri = item.get("uri").and_then(|v| v.as_str())?.to_string();
            let range: LspRange = serde_json::from_value(item.get("range")?.clone()).ok()?;
            Some(LspLocationItem {
                path: lsp_uri_to_path(&uri),
                uri,
                range,
            })
        })
        .collect()
}

fn parse_symbols(val: Value, fallback_uri: &str) -> Vec<LspSymbolItem> {
    let mut out = Vec::new();
    let Some(arr) = val.as_array() else {
        return out;
    };

    fn collect_recursive(
        items: &[Value],
        fallback_uri: &str,
        container: Option<&str>,
        out: &mut Vec<LspSymbolItem>,
    ) {
        for item in items {
            let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
                continue;
            };
            let kind = item.get("kind").and_then(|v| v.as_u64()).unwrap_or(1);
            let detail = item
                .get("detail")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);

            if let Some(loc) = item.get("location") {
                if let (Some(uri), Some(range)) = (
                    loc.get("uri").and_then(|v| v.as_str()),
                    loc.get("range")
                        .cloned()
                        .and_then(|r| serde_json::from_value::<LspRange>(r).ok()),
                ) {
                    out.push(LspSymbolItem {
                        name: name.to_string(),
                        detail,
                        kind,
                        path: lsp_uri_to_path(uri),
                        uri: uri.to_string(),
                        range,
                        container_name: item
                            .get("containerName")
                            .and_then(|v| v.as_str())
                            .map(ToString::to_string)
                            .or_else(|| container.map(ToString::to_string)),
                    });
                }
            } else if let Some(range) = item
                .get("selectionRange")
                .or_else(|| item.get("range"))
                .cloned()
                .and_then(|r| serde_json::from_value::<LspRange>(r).ok())
            {
                out.push(LspSymbolItem {
                    name: name.to_string(),
                    detail,
                    kind,
                    path: lsp_uri_to_path(fallback_uri),
                    uri: fallback_uri.to_string(),
                    range,
                    container_name: container.map(ToString::to_string),
                });
                if let Some(children) = item.get("children").and_then(|c| c.as_array()) {
                    collect_recursive(children, fallback_uri, Some(name), out);
                }
            }
        }
    }

    collect_recursive(arr, fallback_uri, None, &mut out);
    out
}

fn parse_text_edits(val: &Value) -> Vec<LspTextEdit> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| serde_json::from_value::<LspTextEdit>(item.clone()).ok())
        .collect()
}

fn parse_workspace_edit(val: &Value) -> Vec<LspFileEditBatch> {
    let mut batches = Vec::new();
    if let Some(doc_changes) = val.get("documentChanges").and_then(|v| v.as_array()) {
        for change in doc_changes {
            let Some(uri) = change
                .get("textDocument")
                .and_then(|td| td.get("uri"))
                .and_then(|u| u.as_str())
            else {
                continue;
            };
            let edits = change
                .get("edits")
                .map(parse_text_edits)
                .unwrap_or_default();
            if !edits.is_empty() {
                batches.push(LspFileEditBatch {
                    uri: uri.to_string(),
                    path: lsp_uri_to_path(uri),
                    edits,
                });
            }
        }
        return batches;
    }

    if let Some(changes) = val.get("changes").and_then(|v| v.as_object()) {
        for (uri, raw_edits) in changes {
            let edits = parse_text_edits(raw_edits);
            if !edits.is_empty() {
                batches.push(LspFileEditBatch {
                    uri: uri.clone(),
                    path: lsp_uri_to_path(uri),
                    edits,
                });
            }
        }
    }

    batches
}

fn parse_code_actions(val: Value) -> Vec<LspCodeActionItem> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.to_string();
            let kind = item
                .get("kind")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let is_preferred = item
                .get("isPreferred")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let edits = item
                .get("edit")
                .map(parse_workspace_edit)
                .unwrap_or_default();
            let command = item.get("command").cloned();
            Some(LspCodeActionItem {
                title,
                kind,
                is_preferred,
                edits,
                command,
            })
        })
        .collect()
}

fn decode_semantic_tokens(
    val: Value,
    token_types: &[String],
    token_modifiers: &[String],
) -> Vec<LspSemanticToken> {
    let Some(data) = val.get("data").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let nums: Vec<u32> = data
        .iter()
        .filter_map(|v| v.as_u64().map(|n| n as u32))
        .collect();

    let mut out = Vec::with_capacity(nums.len() / 5);
    let mut current_line = 0u32;
    let mut current_char = 0u32;

    for chunk in nums.as_chunks::<5>().0 {
        let delta_line = chunk[0];
        let delta_start = chunk[1];
        let length = chunk[2];
        let type_idx = chunk[3] as usize;
        let mod_bits = chunk[4];

        if delta_line > 0 {
            current_line += delta_line;
            current_char = delta_start;
        } else {
            current_char += delta_start;
        }

        let Some(token_type) = token_types.get(type_idx).cloned() else {
            continue;
        };

        let mut modifiers = Vec::new();
        for (bit_idx, mod_name) in token_modifiers.iter().enumerate() {
            if bit_idx < 32 && (mod_bits & (1u32 << bit_idx)) != 0 {
                modifiers.push(mod_name.clone());
            }
        }

        out.push(LspSemanticToken {
            line: current_line,
            start_char: current_char,
            length,
            token_type,
            modifiers,
        });
    }

    out
}

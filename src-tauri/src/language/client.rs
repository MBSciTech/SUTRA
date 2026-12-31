use crate::filesystem::file_io::strip_windows_verbatim_prefix;
use crate::language::protocol::{read_lsp_message, write_lsp_message, JsonRpcMessage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use url::Url;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspPosition {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspRange {
    pub start: LspPosition,
    pub end: LspPosition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDiagnosticItem {
    pub range: LspRange,
    pub severity: u8,
    pub message: String,
    pub source: Option<String>,
    pub code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspDiagnosticsEvent {
    pub workspace_key: String,
    pub server_id: String,
    pub uri: String,
    pub path: Option<String>,
    pub diagnostics: Vec<LspDiagnosticItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LspServerCapabilities {
    pub sync_kind: i64,
    pub completion: bool,
    pub hover: bool,
    pub definition: bool,
    pub declaration: bool,
    pub type_definition: bool,
    pub implementation: bool,
    pub references: bool,
    pub document_symbol: bool,
    pub workspace_symbol: bool,
    pub rename: bool,
    pub code_action: bool,
    pub formatting: bool,
    pub range_formatting: bool,
    pub semantic_tokens_legend: Option<(Vec<String>, Vec<String>)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStatusEvent {
    pub workspace_key: String,
    pub server_id: String,
    pub languages: Vec<String>,
    pub status: String,
    pub message: Option<String>,
    pub capabilities: Option<LspServerCapabilities>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LspLogEvent {
    pub server_id: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub enum LspEventSink {
    Tauri(AppHandle),
    #[cfg_attr(not(test), allow(dead_code))]
    Channel(mpsc::Sender<LspTestEvent>),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum LspTestEvent {
    Diagnostics(LspDiagnosticsEvent),
    Status(LspStatusEvent),
    Log(LspLogEvent),
}

impl LspEventSink {
    pub fn emit_diagnostics(&self, payload: LspDiagnosticsEvent) {
        match self {
            LspEventSink::Tauri(app) => {
                let _ = app.emit("lsp://diagnostics", payload);
            }
            LspEventSink::Channel(tx) => {
                let _ = tx.send(LspTestEvent::Diagnostics(payload));
            }
        }
    }

    pub fn emit_status(&self, payload: LspStatusEvent) {
        match self {
            LspEventSink::Tauri(app) => {
                let _ = app.emit("lsp://status", payload);
            }
            LspEventSink::Channel(tx) => {
                let _ = tx.send(LspTestEvent::Status(payload));
            }
        }
    }

    pub fn emit_log(&self, payload: LspLogEvent) {
        match self {
            LspEventSink::Tauri(app) => {
                let _ = app.emit("lsp://log", payload);
            }
            LspEventSink::Channel(tx) => {
                let _ = tx.send(LspTestEvent::Log(payload));
            }
        }
    }
}

pub fn path_to_lsp_uri(path_str: &str) -> Result<String, String> {
    if path_str.starts_with("file://") || path_str.starts_with("untitled:") {
        return Ok(path_str.to_string());
    }
    let path = Path::new(path_str);
    if !path.is_absolute() {
        return Ok(format!(
            "untitled:///{}",
            path_str.replace('\\', "/").trim_start_matches('/')
        ));
    }
    let clean = strip_windows_verbatim_prefix(path.to_path_buf());
    Url::from_file_path(&clean)
        .map(|u| u.to_string())
        .map_err(|_| format!("Failed to convert path to file URI: '{path_str}'"))
}

pub fn lsp_uri_to_path(uri: &str) -> Option<String> {
    let parsed = Url::parse(uri).ok()?;
    if parsed.scheme() != "file" {
        return None;
    }
    let pb: PathBuf = parsed.to_file_path().ok()?;
    let clean = strip_windows_verbatim_prefix(pb);
    Some(clean.to_string_lossy().into_owned())
}

fn cap_truthy(val: Option<&Value>) -> bool {
    match val {
        Some(Value::Bool(b)) => *b,
        Some(Value::Object(_)) => true,
        _ => false,
    }
}

pub fn parse_server_capabilities(caps: &Value) -> LspServerCapabilities {
    let sync_kind = match caps.get("textDocumentSync") {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(1),
        Some(Value::Object(obj)) => obj.get("change").and_then(|v| v.as_i64()).unwrap_or(1),
        _ => 1,
    };

    let semantic_tokens_legend = caps
        .get("semanticTokensProvider")
        .and_then(|p| p.get("legend"))
        .map(|legend| {
            let token_types = legend
                .get("tokenTypes")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let token_modifiers = legend
                .get("tokenModifiers")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(ToString::to_string))
                        .collect()
                })
                .unwrap_or_default();
            (token_types, token_modifiers)
        });

    LspServerCapabilities {
        sync_kind,
        completion: cap_truthy(caps.get("completionProvider")),
        hover: cap_truthy(caps.get("hoverProvider")),
        definition: cap_truthy(caps.get("definitionProvider")),
        declaration: cap_truthy(caps.get("declarationProvider")),
        type_definition: cap_truthy(caps.get("typeDefinitionProvider")),
        implementation: cap_truthy(caps.get("implementationProvider")),
        references: cap_truthy(caps.get("referencesProvider")),
        document_symbol: cap_truthy(caps.get("documentSymbolProvider")),
        workspace_symbol: cap_truthy(caps.get("workspaceSymbolProvider")),
        rename: cap_truthy(caps.get("renameProvider")),
        code_action: cap_truthy(caps.get("codeActionProvider")),
        formatting: cap_truthy(caps.get("documentFormattingProvider")),
        range_formatting: cap_truthy(caps.get("documentRangeFormattingProvider")),
        semantic_tokens_legend,
    }
}

type PendingMap = Arc<Mutex<HashMap<i64, mpsc::Sender<Result<Value, String>>>>>;

pub struct LspClient {
    pub workspace_key: String,
    pub server_id: String,
    pub languages: Vec<String>,
    pub capabilities: Mutex<LspServerCapabilities>,
    next_id: AtomicI64,
    writer_tx: mpsc::Sender<Option<Value>>,
    pending: PendingMap,
    child: Mutex<Child>,
    closed: Arc<AtomicBool>,
    sink: LspEventSink,
}

impl LspClient {
    pub fn spawn_and_initialize(
        workspace_key: &str,
        workspace_root: Option<&str>,
        server_id: &str,
        languages: Vec<String>,
        executable: &str,
        args: &[String],
        sink: LspEventSink,
    ) -> Result<Arc<Self>, String> {
        sink.emit_status(LspStatusEvent {
            workspace_key: workspace_key.to_string(),
            server_id: server_id.to_string(),
            languages: languages.clone(),
            status: "starting".to_string(),
            message: None,
            capabilities: None,
        });

        let mut cmd = Command::new(executable);
        cmd.args(args);
        if let Some(root) = workspace_root {
            let p = Path::new(root);
            if p.is_dir() {
                cmd.current_dir(p);
            }
        }
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|err| {
            let msg = format!("Failed to start language server '{executable}': {err}");
            sink.emit_status(LspStatusEvent {
                workspace_key: workspace_key.to_string(),
                server_id: server_id.to_string(),
                languages: languages.clone(),
                status: "error".to_string(),
                message: Some(msg.clone()),
                capabilities: None,
            });
            msg
        })?;

        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Language server stdin pipe unavailable.".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Language server stdout pipe unavailable.".to_string())?;
        let stderr = child.stderr.take();

        let (writer_tx, writer_rx) = mpsc::channel::<Option<Value>>();
        let pending: PendingMap = Arc::new(Mutex::new(HashMap::new()));
        let closed = Arc::new(AtomicBool::new(false));

        let client = Arc::new(Self {
            workspace_key: workspace_key.to_string(),
            server_id: server_id.to_string(),
            languages: languages.clone(),
            capabilities: Mutex::new(LspServerCapabilities::default()),
            next_id: AtomicI64::new(1),
            writer_tx: writer_tx.clone(),
            pending: Arc::clone(&pending),
            child: Mutex::new(child),
            closed: Arc::clone(&closed),
            sink: sink.clone(),
        });

        // Writer thread
        std::thread::spawn(move || {
            while let Ok(item) = writer_rx.recv() {
                let Some(payload) = item else {
                    break;
                };
                if write_lsp_message(&mut stdin, &payload).is_err() {
                    break;
                }
            }
        });

        // Reader thread
        let reader_pending = Arc::clone(&pending);
        let reader_closed = Arc::clone(&closed);
        let reader_sink = sink.clone();
        let reader_writer = writer_tx.clone();
        let ws_key = workspace_key.to_string();
        let srv_id = server_id.to_string();
        let langs_clone = languages.clone();

        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(msg)) = read_lsp_message(&mut reader) {
                match msg {
                    JsonRpcMessage::Response { id, result, error } => {
                        if let Some(num_id) = id.as_i64() {
                            if let Ok(mut map) = reader_pending.lock() {
                                if let Some(tx) = map.remove(&num_id) {
                                    if let Some(err) = error {
                                        let _ = tx.send(Err(err.message));
                                    } else {
                                        let _ = tx.send(Ok(result.unwrap_or(Value::Null)));
                                    }
                                }
                            }
                        }
                    }
                    JsonRpcMessage::Notification { method, params } => {
                        Self::handle_notification(&reader_sink, &ws_key, &srv_id, &method, params);
                    }
                    JsonRpcMessage::Request { id, method, .. } => {
                        let result = match method.as_str() {
                            "workspace/configuration" => json!([{}]),
                            "workspace/workspaceFolders" => Value::Null,
                            "workspace/applyEdit" => json!({ "applied": false }),
                            _ => Value::Null,
                        };
                        let _ = reader_writer.send(Some(json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": result,
                        })));
                    }
                }
            }

            let was_closed = reader_closed.swap(true, Ordering::SeqCst);
            if let Ok(mut map) = reader_pending.lock() {
                for (_, tx) in map.drain() {
                    let _ = tx.send(Err("Language server disconnected.".to_string()));
                }
            }
            if !was_closed {
                reader_sink.emit_status(LspStatusEvent {
                    workspace_key: ws_key,
                    server_id: srv_id,
                    languages: langs_clone,
                    status: "error".to_string(),
                    message: Some("Language server exited unexpectedly.".to_string()),
                    capabilities: None,
                });
            }
        });

        // Stderr log reader
        if let Some(err_pipe) = stderr {
            let err_sink = sink.clone();
            let err_srv = server_id.to_string();
            std::thread::spawn(move || {
                use std::io::BufRead;
                let reader = BufReader::new(err_pipe);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        err_sink.emit_log(LspLogEvent {
                            server_id: err_srv.clone(),
                            level: "stderr".to_string(),
                            message: trimmed.chars().take(400).collect(),
                        });
                    }
                }
            });
        }

        // Send initialize handshake
        let root_uri = workspace_root.and_then(|r| path_to_lsp_uri(r).ok());
        let root_name = workspace_root
            .and_then(|r| Path::new(r).file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("workspace")
            .to_string();

        let init_params = json!({
            "processId": std::process::id(),
            "clientInfo": { "name": "SUTRA", "version": "0.1.0" },
            "rootUri": root_uri,
            "workspaceFolders": root_uri.as_ref().map(|u| vec![json!({ "uri": u, "name": root_name })]),
            "capabilities": {
                "workspace": {
                    "workspaceEdit": {
                        "documentChanges": true
                    },
                    "symbol": { "dynamicRegistration": false }
                },
                "textDocument": {
                    "synchronization": {
                        "dynamicRegistration": false,
                        "willSave": false,
                        "willSaveWaitUntil": false,
                        "didSave": true
                    },
                    "completion": {
                        "dynamicRegistration": false,
                        "completionItem": {
                            "snippetSupport": true,
                            "documentationFormat": ["markdown", "plaintext"],
                            "resolveSupport": { "properties": ["documentation", "detail"] }
                        }
                    },
                    "hover": {
                        "dynamicRegistration": false,
                        "contentFormat": ["markdown", "plaintext"]
                    },
                    "publishDiagnostics": {
                        "relatedInformation": true
                    },
                    "definition": { "linkSupport": true },
                    "declaration": { "linkSupport": true },
                    "typeDefinition": { "linkSupport": true },
                    "implementation": { "linkSupport": true },
                    "references": {},
                    "documentSymbol": { "hierarchicalDocumentSymbolSupport": true },
                    "rename": { "prepareSupport": false },
                    "codeAction": {
                        "codeActionLiteralSupport": {
                            "codeActionKind": {
                                "valueSet": ["quickfix", "refactor", "source", "source.organizeImports"]
                            }
                        }
                    },
                    "formatting": {},
                    "rangeFormatting": {},
                    "semanticTokens": {
                        "requests": { "full": true },
                        "tokenTypes": [
                            "namespace", "type", "class", "enum", "interface", "struct",
                            "typeParameter", "parameter", "variable", "property", "enumMember",
                            "function", "method", "macro", "keyword", "comment", "string",
                            "number", "regexp", "operator"
                        ],
                        "tokenModifiers": [
                            "declaration", "definition", "readonly", "static", "deprecated",
                            "async", "modification", "documentation"
                        ],
                        "formats": ["relative"]
                    }
                }
            }
        });

        let init_result =
            client.send_request("initialize", init_params, Duration::from_secs(20))?;
        let server_caps = init_result
            .get("capabilities")
            .map(parse_server_capabilities)
            .unwrap_or_default();

        if let Ok(mut guard) = client.capabilities.lock() {
            *guard = server_caps.clone();
        }

        client.send_notification("initialized", json!({}))?;

        sink.emit_status(LspStatusEvent {
            workspace_key: workspace_key.to_string(),
            server_id: server_id.to_string(),
            languages,
            status: "ready".to_string(),
            message: None,
            capabilities: Some(server_caps),
        });

        Ok(client)
    }

    fn handle_notification(
        sink: &LspEventSink,
        workspace_key: &str,
        server_id: &str,
        method: &str,
        params: Option<Value>,
    ) {
        if method == "textDocument/publishDiagnostics" {
            let Some(p) = params else {
                return;
            };
            let uri = p
                .get("uri")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let path = lsp_uri_to_path(&uri);
            let raw_diags = p
                .get("diagnostics")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let diagnostics = raw_diags
                .into_iter()
                .filter_map(|d| {
                    let range_val = d.get("range")?.clone();
                    let range: LspRange = serde_json::from_value(range_val).ok()?;
                    let severity = d.get("severity").and_then(|v| v.as_u64()).unwrap_or(1) as u8;
                    let message = d
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let source = d
                        .get("source")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    let code = d.get("code").and_then(|c| {
                        c.as_str()
                            .map(ToString::to_string)
                            .or_else(|| c.as_i64().map(|n| n.to_string()))
                    });
                    Some(LspDiagnosticItem {
                        range,
                        severity,
                        message,
                        source,
                        code,
                    })
                })
                .collect();

            sink.emit_diagnostics(LspDiagnosticsEvent {
                workspace_key: workspace_key.to_string(),
                server_id: server_id.to_string(),
                uri,
                path,
                diagnostics,
            });
        } else if method == "window/logMessage" || method == "window/showMessage" {
            if let Some(p) = params {
                if let Some(msg) = p.get("message").and_then(|v| v.as_str()) {
                    sink.emit_log(LspLogEvent {
                        server_id: server_id.to_string(),
                        level: method.to_string(),
                        message: msg.chars().take(400).collect(),
                    });
                }
            }
        }
    }

    pub fn is_alive(&self) -> bool {
        !self.closed.load(Ordering::SeqCst)
    }

    pub fn capabilities_snapshot(&self) -> LspServerCapabilities {
        self.capabilities
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn send_notification(&self, method: &str, params: Value) -> Result<(), String> {
        if !self.is_alive() {
            return Err(format!(
                "Language server '{}' is not running.",
                self.server_id
            ));
        }
        self.writer_tx
            .send(Some(json!({
                "jsonrpc": "2.0",
                "method": method,
                "params": params,
            })))
            .map_err(|_| "Language server transport closed.".to_string())
    }

    pub fn send_request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        if !self.is_alive() {
            return Err(format!(
                "Language server '{}' is not running.",
                self.server_id
            ));
        }
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = mpsc::channel();
        {
            let mut map = self
                .pending
                .lock()
                .map_err(|_| "LSP pending lock poisoned".to_string())?;
            map.insert(id, tx);
        }

        if self
            .writer_tx
            .send(Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": method,
                "params": params,
            })))
            .is_err()
        {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&id);
            }
            return Err("Language server transport closed.".to_string());
        }

        match rx.recv_timeout(timeout) {
            Ok(res) => res,
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id);
                }
                let _ = self.send_notification("$/cancelRequest", json!({ "id": id }));
                Err(format!(
                    "LSP request '{method}' timed out or was cancelled."
                ))
            }
        }
    }

    pub fn cancel_pending(&self) {
        let ids: Vec<i64> = if let Ok(mut map) = self.pending.lock() {
            let drained: Vec<(i64, mpsc::Sender<Result<Value, String>>)> = map.drain().collect();
            for (_, tx) in &drained {
                let _ = tx.send(Err("Cancelled".to_string()));
            }
            drained.into_iter().map(|(id, _)| id).collect()
        } else {
            Vec::new()
        };
        for id in ids {
            let _ = self.send_notification("$/cancelRequest", json!({ "id": id }));
        }
    }

    pub fn shutdown(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        let _ = self.writer_tx.send(Some(json!({
            "jsonrpc": "2.0",
            "id": self.next_id.fetch_add(1, Ordering::SeqCst),
            "method": "shutdown",
            "params": Value::Null,
        })));
        std::thread::sleep(Duration::from_millis(80));
        let _ = self.writer_tx.send(Some(json!({
            "jsonrpc": "2.0",
            "method": "exit",
            "params": Value::Null,
        })));
        let _ = self.writer_tx.send(None);
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.sink.emit_status(LspStatusEvent {
            workspace_key: self.workspace_key.clone(),
            server_id: self.server_id.clone(),
            languages: self.languages.clone(),
            status: "stopped".to_string(),
            message: None,
            capabilities: None,
        });
    }
}

pub mod client;
pub mod manager;
pub mod protocol;
pub mod registry;

#[cfg(test)]
mod tests {
    use super::client::{
        path_to_lsp_uri, LspClient, LspEventSink, LspPosition, LspRange, LspTestEvent,
    };
    use super::manager::{apply_edits_to_text, LspManagerState, LspTextChange, LspTextEdit};
    use super::protocol::{encode_lsp_message, read_lsp_message, JsonRpcMessage};
    use super::registry::{discover_all_servers, find_server_for_language, LspServerUserConfig};
    use serde_json::json;
    use std::collections::HashMap;
    use std::io::{BufReader, Cursor};
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    const MOCK_LSP_PY: &str = r#"import json
import sys

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        s = line.decode("ascii", errors="ignore").strip()
        if s == "":
            break
        if ":" in s:
            k, v = s.split(":", 1)
            headers[k.strip().lower()] = v.strip()
    length = int(headers.get("content-length", "0"))
    if length <= 0:
        return None
    body = sys.stdin.buffer.read(length)
    return json.loads(body.decode("utf-8"))

def send_msg(obj):
    data = json.dumps(obj).encode("utf-8")
    sys.stdout.buffer.write(f"Content-Length: {len(data)}\r\n\r\n".encode("ascii") + data)
    sys.stdout.buffer.flush()

docs = {}

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    req_id = msg.get("id")
    params = msg.get("params") or {}

    if method == "initialize":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "capabilities": {
                    "textDocumentSync": 2,
                    "completionProvider": {"triggerCharacters": ["."]},
                    "hoverProvider": True,
                    "definitionProvider": True,
                    "referencesProvider": True,
                    "documentSymbolProvider": True,
                    "renameProvider": True,
                    "codeActionProvider": True,
                    "documentFormattingProvider": True,
                    "semanticTokensProvider": {
                        "legend": {
                            "tokenTypes": ["function", "variable"],
                            "tokenModifiers": ["declaration"]
                        },
                        "full": True
                    }
                }
            }
        })
    elif method == "textDocument/didOpen":
        td = params["textDocument"]
        docs[td["uri"]] = td["text"]
        send_msg({
            "jsonrpc": "2.0",
            "method": "textDocument/publishDiagnostics",
            "params": {
                "uri": td["uri"],
                "diagnostics": [{
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                    "severity": 1,
                    "source": "mock-lsp",
                    "message": "Mock syntax check diagnostic"
                }]
            }
        })
    elif method == "textDocument/didChange":
        uri = params["textDocument"]["uri"]
        docs[uri] = params["contentChanges"][0].get("text", docs.get(uri, ""))
    elif method == "textDocument/completion":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [{"label": "sutraSymbol", "kind": 3, "detail": "fn sutraSymbol()"}]
        })
    elif method == "textDocument/hover":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {"contents": {"kind": "markdown", "value": "**sutraSymbol**: documented"}}
        })
    elif method == "textDocument/definition":
        uri = params["textDocument"]["uri"]
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [{"uri": uri, "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 5}}}]
        })
    elif method == "textDocument/references":
        uri = params["textDocument"]["uri"]
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [{"uri": uri, "range": {"start": {"line": 1, "character": 2}, "end": {"line": 1, "character": 7}}}]
        })
    elif method == "textDocument/documentSymbol":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [{
                "name": "sutraSymbol",
                "kind": 12,
                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 12}},
                "selectionRange": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 12}}
            }]
        })
    elif method == "textDocument/rename":
        uri = params["textDocument"]["uri"]
        new_name = params["newName"]
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "changes": {
                    uri: [{
                        "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                        "newText": new_name
                    }]
                }
            }
        })
    elif method == "textDocument/codeAction":
        uri = params["textDocument"]["uri"]
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [{
                "title": "Fix mock issue",
                "kind": "quickfix",
                "isPreferred": True,
                "edit": {
                    "changes": {
                        uri: [{
                            "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                            "newText": "let"
                        }]
                    }
                }
            }]
        })
    elif method == "textDocument/formatting":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": [{
                "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}},
                "newText": "fmt"
            }]
        })
    elif method == "textDocument/semanticTokens/full":
        send_msg({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {"data": [0, 0, 5, 0, 1]}
        })
    elif method == "shutdown":
        send_msg({"jsonrpc": "2.0", "id": req_id, "result": None})
    elif method == "exit":
        break
"#;

    #[test]
    fn encodes_and_decodes_utf8_content_length_frames() {
        let payload = json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "textDocument/hover",
            "params": { "note": "सूत्र" }
        });
        let encoded = encode_lsp_message(&payload).expect("encode");
        let mut reader = BufReader::new(Cursor::new(encoded));
        let msg = read_lsp_message(&mut reader)
            .expect("read")
            .expect("some message");
        match msg {
            JsonRpcMessage::Request { id, method, params } => {
                assert_eq!(id, json!(7));
                assert_eq!(method, "textDocument/hover");
                assert_eq!(params.unwrap()["note"], "सूत्र");
            }
            _ => panic!("expected request"),
        }
    }

    #[test]
    fn discovers_builtin_servers_for_all_priority_languages() {
        for lang in [
            "python",
            "javascript",
            "typescript",
            "html",
            "css",
            "json",
            "rust",
            "c",
            "cpp",
            "java",
        ] {
            assert!(
                find_server_for_language(lang).is_some(),
                "expected registry entry for {lang}"
            );
        }
        let all = discover_all_servers(&HashMap::new());
        assert_eq!(all.len(), 8);
    }

    #[test]
    fn applies_lsp_text_edits_accurately_across_lines() {
        let doc = "alpha beta\ngamma delta\n";
        let edited = apply_edits_to_text(
            doc,
            &[
                LspTextEdit {
                    range: LspRange {
                        start: LspPosition {
                            line: 0,
                            character: 6,
                        },
                        end: LspPosition {
                            line: 0,
                            character: 10,
                        },
                    },
                    new_text: "BETA".to_string(),
                },
                LspTextEdit {
                    range: LspRange {
                        start: LspPosition {
                            line: 1,
                            character: 0,
                        },
                        end: LspPosition {
                            line: 1,
                            character: 5,
                        },
                    },
                    new_text: "GAMMA".to_string(),
                },
            ],
        );
        assert_eq!(edited, "alpha BETA\nGAMMA delta\n");
    }

    #[test]
    fn runs_full_lsp_lifecycle_against_mock_server() {
        let python = super::registry::resolve_executable_path("python3")
            .or_else(|| super::registry::resolve_executable_path("python"));
        let Some(py_exe) = python else {
            return;
        };

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let temp_dir = std::env::temp_dir().join(format!("sutra-lsp-test-{nanos}"));
        std::fs::create_dir_all(&temp_dir).expect("mkdir");
        let mock_script = temp_dir.join("mock_lsp.py");
        std::fs::write(&mock_script, MOCK_LSP_PY).expect("write mock");
        let sample_file = temp_dir.join("main.py");
        std::fs::write(&sample_file, "foo = 1\nbar = 2\n").expect("write py");
        let sample_str = sample_file.to_string_lossy().into_owned();
        let ws_str = temp_dir.to_string_lossy().into_owned();

        let (tx, rx) = mpsc::channel();
        let sink = LspEventSink::Channel(tx);

        let mut overrides = HashMap::new();
        overrides.insert(
            "python".to_string(),
            LspServerUserConfig {
                enabled: true,
                command: Some(py_exe.to_string_lossy().into_owned()),
                args: Some(vec![
                    "-u".to_string(),
                    mock_script.to_string_lossy().into_owned(),
                ]),
            },
        );

        let manager = LspManagerState::new();
        let st = manager
            .did_open(
                sink,
                &overrides,
                Some(&ws_str),
                &sample_str,
                "python",
                1,
                "foo = 1\nbar = 2\n",
            )
            .expect("did_open")
            .expect("status");
        assert_eq!(st.status, "ready");

        // Expect published diagnostics from mock server
        let mut saw_diag = false;
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        while std::time::Instant::now() < deadline {
            if let Ok(LspTestEvent::Diagnostics(ev)) = rx.recv_timeout(Duration::from_millis(100)) {
                assert_eq!(ev.diagnostics.len(), 1);
                assert_eq!(ev.diagnostics[0].message, "Mock syntax check diagnostic");
                saw_diag = true;
                break;
            }
        }
        assert!(saw_diag, "expected published diagnostics");

        // Hover, completion, definition, references, symbols, rename, code actions, format, semantic tokens
        let comps = manager
            .completion(&sample_str, 0, 1, None)
            .expect("completion");
        assert_eq!(comps[0].label, "sutraSymbol");

        let hover = manager
            .hover(&sample_str, 0, 1)
            .expect("hover")
            .expect("hover some");
        assert!(hover.contents.contains("documented"));

        let defs = manager.goto(&sample_str, 0, 1, "definition").expect("goto");
        assert_eq!(defs.len(), 1);

        let refs = manager.references(&sample_str, 0, 1, true).expect("refs");
        assert_eq!(refs.len(), 1);

        let syms = manager.document_symbols(&sample_str).expect("symbols");
        assert_eq!(syms[0].name, "sutraSymbol");

        let rename_batches = manager
            .rename(&sample_str, 0, 1, "renamedVar")
            .expect("rename");
        assert_eq!(rename_batches[0].edits[0].new_text, "renamedVar");

        let actions = manager
            .code_actions(
                &sample_str,
                LspRange {
                    start: LspPosition {
                        line: 0,
                        character: 0,
                    },
                    end: LspPosition {
                        line: 0,
                        character: 3,
                    },
                },
                vec![],
            )
            .expect("code_actions");
        assert_eq!(actions[0].title, "Fix mock issue");

        let fmt_edits = manager
            .format_document(&sample_str, None, 4, true)
            .expect("format");
        assert_eq!(fmt_edits[0].new_text, "fmt");

        let sem_tokens = manager.semantic_tokens(&sample_str).expect("semantic");
        assert_eq!(sem_tokens.len(), 1);
        assert_eq!(sem_tokens[0].token_type, "function");
        assert_eq!(sem_tokens[0].modifiers, vec!["declaration".to_string()]);

        manager
            .did_change(
                &sample_str,
                2,
                vec![LspTextChange {
                    range: None,
                    text: "changed = 3\n".to_string(),
                }],
                "changed = 3\n",
            )
            .expect("did_change");
        manager.did_close(&sample_str).expect("did_close");
        manager.shutdown_all();

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn spawns_and_initializes_real_rust_analyzer_if_installed() {
        let Some(spec) = find_server_for_language("rust") else {
            return;
        };
        let info = super::registry::discover_server_info(&spec, &HashMap::new());
        if !info.available {
            // Uninstalled or rustup proxy shim without installed component should cleanly report unavailable
            assert!(info.resolved_executable.is_none());
            return;
        }
        let ra_exe = info.resolved_executable.expect("resolved executable");
        let repo_root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("repo root")
            .to_path_buf();
        let rs_file = repo_root
            .join("src-tauri")
            .join("src")
            .join("commands")
            .join("app.rs");
        let (tx, _rx) = mpsc::channel();
        let client = LspClient::spawn_and_initialize(
            "sutra-repo",
            Some(&repo_root.to_string_lossy()),
            "rust",
            vec!["rust".to_string()],
            &ra_exe,
            &[],
            LspEventSink::Channel(tx),
        )
        .expect("rust-analyzer initialize");
        let caps = client.capabilities_snapshot();
        assert!(caps.hover);
        assert!(caps.definition);
        assert!(caps.completion);
        let uri = path_to_lsp_uri(&rs_file.to_string_lossy()).expect("uri");
        assert!(uri.starts_with("file://"));
        client.shutdown();
    }
}

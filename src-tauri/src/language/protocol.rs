use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

#[derive(Debug, Clone)]
pub enum JsonRpcMessage {
    Response {
        id: Value,
        result: Option<Value>,
        error: Option<JsonRpcError>,
    },
    Request {
        id: Value,
        method: String,
        #[cfg_attr(not(test), allow(dead_code))]
        params: Option<Value>,
    },
    Notification {
        method: String,
        params: Option<Value>,
    },
}

/// Encodes a JSON-RPC 2.0 message using LSP `Content-Length` framing.
pub fn encode_lsp_message(payload: &Value) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(payload)
        .map_err(|err| format!("Failed to serialize LSP payload: {err}"))?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut frame = Vec::with_capacity(header.len() + body.len());
    frame.extend_from_slice(header.as_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

pub fn write_lsp_message<W: Write>(writer: &mut W, payload: &Value) -> Result<(), String> {
    let bytes = encode_lsp_message(payload)?;
    writer
        .write_all(&bytes)
        .map_err(|err| format!("Failed to write LSP message: {err}"))?;
    writer
        .flush()
        .map_err(|err| format!("Failed to flush LSP message: {err}"))
}

/// Reads a single `Content-Length` framed JSON-RPC message from a buffered reader.
/// Returns `Ok(None)` cleanly on EOF.
pub fn read_lsp_message<R: Read>(
    reader: &mut BufReader<R>,
) -> Result<Option<JsonRpcMessage>, String> {
    let mut content_length: Option<usize> = None;

    loop {
        let mut line = String::new();
        let read_bytes = reader
            .read_line(&mut line)
            .map_err(|err| format!("Failed reading LSP header line: {err}"))?;
        if read_bytes == 0 {
            return Ok(None);
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            if content_length.is_some() {
                break;
            }
            continue;
        }

        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("Content-Length") {
                let len = val
                    .trim()
                    .parse::<usize>()
                    .map_err(|err| format!("Invalid LSP Content-Length header: {err}"))?;
                content_length = Some(len);
            }
        }
    }

    let len =
        content_length.ok_or_else(|| "Missing Content-Length header in LSP frame.".to_string())?;
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|err| format!("Failed reading LSP body ({len} bytes): {err}"))?;

    let val: Value = serde_json::from_slice(&buf)
        .map_err(|err| format!("Failed parsing LSP JSON payload: {err}"))?;

    let id = val.get("id").cloned();
    let method = val
        .get("method")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);

    match (id, method) {
        (Some(req_id), Some(m)) => Ok(Some(JsonRpcMessage::Request {
            id: req_id,
            method: m,
            params: val.get("params").cloned(),
        })),
        (None, Some(m)) => Ok(Some(JsonRpcMessage::Notification {
            method: m,
            params: val.get("params").cloned(),
        })),
        (Some(resp_id), None) => {
            let err = val
                .get("error")
                .and_then(|e| serde_json::from_value::<JsonRpcError>(e.clone()).ok());
            Ok(Some(JsonRpcMessage::Response {
                id: resp_id,
                result: val.get("result").cloned(),
                error: err,
            }))
        }
        (None, None) => Err("Malformed JSON-RPC message missing id and method.".to_string()),
    }
}

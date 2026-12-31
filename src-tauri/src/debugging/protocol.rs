use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};

#[derive(Debug, Clone)]
pub enum DapWireMessage {
    Response {
        request_seq: i64,
        command: String,
        success: bool,
        message: Option<String>,
        body: Option<Value>,
    },
    Event {
        event: String,
        body: Option<Value>,
    },
    ReverseRequest {
        seq: i64,
        command: String,
        #[allow(dead_code)]
        arguments: Option<Value>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapBreakpointSpec {
    pub line: i64,
    #[serde(default)]
    pub condition: Option<String>,
    #[serde(default)]
    pub hit_condition: Option<String>,
    #[serde(default)]
    pub log_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapBreakpointResult {
    pub id: Option<i64>,
    pub verified: bool,
    pub line: Option<i64>,
    pub message: Option<String>,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapThread {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapStackFrame {
    pub id: i64,
    pub name: String,
    pub source_path: Option<String>,
    pub source_name: Option<String>,
    pub line: i64,
    pub column: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapScope {
    pub name: String,
    pub variables_reference: i64,
    pub expensive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapVariable {
    pub name: String,
    pub value: String,
    #[serde(rename = "type")]
    pub var_type: Option<String>,
    pub variables_reference: i64,
    pub evaluate_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapEvaluateResult {
    pub result: String,
    #[serde(rename = "type")]
    pub var_type: Option<String>,
    pub variables_reference: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapLaunchConfig {
    pub session_name: Option<String>,
    pub adapter_id: String,
    pub request: String, // "launch" | "attach"
    pub program: Option<String>,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub stop_on_entry: Option<bool>,
    pub host: Option<String>,
    pub port: Option<u16>,
}

/// Encodes a DAP protocol JSON message using `Content-Length` framing.
pub fn encode_dap_message(payload: &Value) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(payload)
        .map_err(|err| format!("Failed serializing DAP message: {err}"))?;
    let header = format!("Content-Length: {}\r\n\r\n", body.len());
    let mut frame = Vec::with_capacity(header.len() + body.len());
    frame.extend_from_slice(header.as_bytes());
    frame.extend_from_slice(&body);
    Ok(frame)
}

pub fn write_dap_message<W: Write>(writer: &mut W, payload: &Value) -> Result<(), String> {
    let bytes = encode_dap_message(payload)?;
    writer
        .write_all(&bytes)
        .map_err(|err| format!("Failed writing DAP message: {err}"))?;
    writer
        .flush()
        .map_err(|err| format!("Failed flushing DAP stream: {err}"))
}

/// Reads a single `Content-Length` framed DAP JSON packet cleanly.
/// Returns `Ok(None)` cleanly on EOF.
pub fn read_dap_message<R: Read>(
    reader: &mut BufReader<R>,
) -> Result<Option<DapWireMessage>, String> {
    let mut content_length: Option<usize> = None;

    loop {
        let mut line = String::new();
        let read_bytes = reader
            .read_line(&mut line)
            .map_err(|err| format!("Failed reading DAP header line: {err}"))?;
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
                    .map_err(|err| format!("Invalid DAP Content-Length header: {err}"))?;
                content_length = Some(len);
            }
        }
    }

    let len =
        content_length.ok_or_else(|| "Missing Content-Length header in DAP frame.".to_string())?;
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|err| format!("Failed reading DAP payload ({len} bytes): {err}"))?;

    let val: Value = serde_json::from_slice(&buf)
        .map_err(|err| format!("Failed parsing DAP JSON packet: {err}"))?;

    let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or_default();

    match msg_type {
        "response" => {
            let request_seq = val
                .get("request_seq")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| "DAP response missing request_seq".to_string())?;
            let command = val
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let success = val
                .get("success")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let message = val
                .get("message")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            Ok(Some(DapWireMessage::Response {
                request_seq,
                command,
                success,
                message,
                body: val.get("body").cloned(),
            }))
        }
        "event" => {
            let event = val
                .get("event")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "DAP event missing event name".to_string())?
                .to_string();
            Ok(Some(DapWireMessage::Event {
                event,
                body: val.get("body").cloned(),
            }))
        }
        "request" => {
            let seq = val
                .get("seq")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| "DAP reverse request missing seq".to_string())?;
            let command = val
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            Ok(Some(DapWireMessage::ReverseRequest {
                seq,
                command,
                arguments: val.get("arguments").cloned(),
            }))
        }
        other => Err(format!("Unsupported DAP message type: '{other}'")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Cursor;

    #[test]
    fn encodes_and_decodes_dap_frames_cleanly() {
        let ev = json!({
            "seq": 1,
            "type": "event",
            "event": "stopped",
            "body": { "reason": "breakpoint", "threadId": 1 }
        });
        let resp = json!({
            "seq": 2,
            "type": "response",
            "request_seq": 1,
            "command": "initialize",
            "success": true,
            "body": { "supportsConfigurationDoneRequest": true }
        });

        let mut wire = Vec::new();
        write_dap_message(&mut wire, &ev).unwrap();
        write_dap_message(&mut wire, &resp).unwrap();

        let mut reader = BufReader::new(Cursor::new(wire));
        match read_dap_message(&mut reader).unwrap().unwrap() {
            DapWireMessage::Event { event, body } => {
                assert_eq!(event, "stopped");
                assert_eq!(
                    body.unwrap().get("reason").and_then(|v| v.as_str()),
                    Some("breakpoint")
                );
            }
            other => panic!("unexpected packet: {other:?}"),
        }
        match read_dap_message(&mut reader).unwrap().unwrap() {
            DapWireMessage::Response {
                request_seq,
                command,
                success,
                ..
            } => {
                assert_eq!(request_seq, 1);
                assert_eq!(command, "initialize");
                assert!(success);
            }
            other => panic!("unexpected packet: {other:?}"),
        }
        assert!(read_dap_message(&mut reader).unwrap().is_none());
    }
}

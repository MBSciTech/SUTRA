use crate::notebook::remote::credentials::redact_url_secrets;
use crate::notebook::remote::types::RemoteProviderId;
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ParsedRemoteEndpoint {
    pub provider_id: RemoteProviderId,
    pub rest_base_url: String,
    pub ws_base_url: String,
    pub sanitized_display_url: String,
    pub auth_token: Option<String>,
}

fn is_loopback_host(host: Option<&str>) -> bool {
    matches!(
        host,
        Some("127.0.0.1") | Some("localhost") | Some("::1") | Some("[::1]")
    )
}

/// Validates and parses a Kaggle VS Code-Compatible URL or standard Jupyter Server URL.
///
/// Supports:
/// - Kaggle proxy URLs: `https://kkb-production.jupyter-proxy.kaggle.net/k/<id>/<jwt>/proxy`
/// - Kaggle usercontent proxy URLs: `https://<hash>.kaggleusercontent.com/proxy`
/// - Standard token-authenticated Jupyter Server URLs (`https://.../?token=...`,
///   or loopback `http://127.0.0.1:<port>/?token=...` for local verification/servers).
pub fn parse_remote_endpoint(
    provider_id: RemoteProviderId,
    raw_url: &str,
    explicit_token: Option<&str>,
) -> Result<ParsedRemoteEndpoint, String> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err("Remote Jupyter connection URL must not be empty.".to_string());
    }

    let mut url = Url::parse(trimmed).map_err(|_| {
        "Invalid connection URL format. Paste the full https:// Jupyter Server URL.".to_string()
    })?;

    let scheme = url.scheme().to_ascii_lowercase();
    let host_opt = url.host_str().map(|s| s.to_ascii_lowercase());
    let is_loopback = is_loopback_host(host_opt.as_deref());

    match scheme.as_str() {
        "https" => {}
        "http" if is_loopback => {}
        "http" => {
            return Err(
                "Plaintext http:// remote connections are blocked for security. Use an https:// connection URL (plaintext http:// is permitted only for localhost/127.0.0.1).".to_string(),
            );
        }
        _ => {
            return Err(format!(
                "Unsupported connection URL scheme '{scheme}://'. Only https:// Jupyter Server URLs are supported."
            ));
        }
    }

    if !url.username().is_empty() || url.password().is_some() {
        return Err(
            "Embedded URL userinfo credentials are not supported. Supply the Jupyter token in the token field or URL query.".to_string(),
        );
    }

    // Extract `?token=...` or `?t=...` if present in query string.
    let mut extracted_token: Option<String> = explicit_token
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    if extracted_token.is_none() {
        for (k, v) in url.query_pairs() {
            let lower = k.to_ascii_lowercase();
            if (lower == "token" || lower == "t") && !v.trim().is_empty() {
                extracted_token = Some(v.trim().to_string());
                break;
            }
        }
    }

    // Normalize path: strip UI suffixes (`/lab`, `/tree`, `/notebooks/...`) and trailing slashes.
    let raw_path = url.path().trim_end_matches('/').to_string();
    let normalized_path = if let Some(prefix_idx) = raw_path.find("/proxy") {
        raw_path[..prefix_idx + "/proxy".len()].to_string()
    } else if raw_path.ends_with("/lab") {
        raw_path[..raw_path.len() - 4].to_string()
    } else if raw_path.ends_with("/tree") {
        raw_path[..raw_path.len() - 5].to_string()
    } else {
        raw_path
    };

    url.set_path(&normalized_path);
    url.set_query(None);
    url.set_fragment(None);

    let rest_base_url = url.to_string().trim_end_matches('/').to_string();
    let ws_scheme = if scheme == "https" { "wss" } else { "ws" };
    let mut ws_url = url.clone();
    let _ = ws_url.set_scheme(ws_scheme);
    let ws_base_url = ws_url.to_string().trim_end_matches('/').to_string();

    if provider_id == RemoteProviderId::Kaggle {
        let host = host_opt.unwrap_or_default();
        let looks_like_kaggle_proxy = host.contains("kaggle.net")
            || host.contains("kaggleusercontent.com")
            || normalized_path.contains("/proxy");
        if !looks_like_kaggle_proxy && !is_loopback && extracted_token.is_none() {
            return Err(
                "This URL does not look like a Kaggle Jupyter Server VS Code-Compatible URL (expected .../proxy or ?token=...). Open Kaggle -> Run -> Kaggle Jupyter Server -> Manually Connect to copy the URL.".to_string(),
            );
        }
    }

    let sanitized_display_url = redact_url_secrets(&format!(
        "{}{}",
        rest_base_url,
        if extracted_token.is_some() {
            "?token=***"
        } else {
            ""
        }
    ));

    Ok(ParsedRemoteEndpoint {
        provider_id,
        rest_base_url,
        ws_base_url,
        sanitized_display_url,
        auth_token: extracted_token,
    })
}

impl ParsedRemoteEndpoint {
    pub fn api_url(&self, suffix: &str) -> String {
        let clean = suffix.trim_start_matches('/');
        format!("{}/{}", self.rest_base_url, clean)
    }

    pub fn ws_channels_url(&self, kernel_id: &str, session_id: &str) -> String {
        let encoded_session =
            url::form_urlencoded::byte_serialize(session_id.as_bytes()).collect::<String>();
        let mut base = format!(
            "{}/api/kernels/{}/channels?session_id={}",
            self.ws_base_url, kernel_id, encoded_session
        );
        if let Some(ref tok) = self.auth_token {
            let encoded_tok =
                url::form_urlencoded::byte_serialize(tok.as_bytes()).collect::<String>();
            base.push_str(&format!("&token={encoded_tok}"));
        }
        base
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JupyterHeader {
    pub msg_id: String,
    pub session: String,
    pub username: String,
    pub date: String,
    pub msg_type: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JupyterWireMessage {
    pub header: JupyterHeader,
    pub parent_header: serde_json::Value,
    pub metadata: serde_json::Value,
    pub content: serde_json::Value,
    #[serde(default)]
    pub buffers: Vec<serde_json::Value>,
    #[serde(default = "default_channel")]
    pub channel: String,
}

fn default_channel() -> String {
    "shell".to_string()
}

pub fn build_execute_request_json(
    session_id: &str,
    code: &str,
    silent: bool,
    store_history: bool,
) -> (String, String) {
    let msg_id = Uuid::new_v4().to_string();
    let payload = serde_json::json!({
        "header": {
            "msg_id": msg_id,
            "session": session_id,
            "username": "sutra",
            "date": "",
            "msg_type": "execute_request",
            "version": "5.3",
        },
        "parent_header": {},
        "metadata": {},
        "content": {
            "code": code,
            "silent": silent,
            "store_history": store_history,
            "user_expressions": {},
            "allow_stdin": false,
            "stop_on_error": true,
        },
        "buffers": [],
        "channel": "shell",
    });
    (msg_id, payload.to_string())
}

pub fn normalize_iopub_output(
    msg_type: &str,
    content: &serde_json::Value,
) -> Option<serde_json::Value> {
    match msg_type {
        "stream" => Some(serde_json::json!({
            "output_type": "stream",
            "name": content.get("name").and_then(|v| v.as_str()).unwrap_or("stdout"),
            "text": content.get("text").cloned().unwrap_or_else(|| serde_json::json!("")),
        })),
        "execute_result" | "display_data" => {
            let mut obj = serde_json::json!({
                "output_type": msg_type,
                "data": content.get("data").cloned().unwrap_or_else(|| serde_json::json!({})),
                "metadata": content.get("metadata").cloned().unwrap_or_else(|| serde_json::json!({})),
            });
            if msg_type == "execute_result" {
                if let Some(ec) = content.get("execution_count") {
                    if let Some(map) = obj.as_object_mut() {
                        map.insert("execution_count".to_string(), ec.clone());
                    }
                }
            }
            Some(obj)
        }
        "error" => Some(serde_json::json!({
            "output_type": "error",
            "ename": content.get("ename").and_then(|v| v.as_str()).unwrap_or("Error"),
            "evalue": content.get("evalue").and_then(|v| v.as_str()).unwrap_or(""),
            "traceback": content.get("traceback").cloned().unwrap_or_else(|| serde_json::json!([])),
        })),
        _ => None,
    }
}

pub fn encode_contents_api_path(remote_path: &str) -> String {
    remote_path
        .trim_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
        .map(|seg| url::form_urlencoded::byte_serialize(seg.as_bytes()).collect::<String>())
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawRuntimeProbePayload {
    pub python_version: Option<String>,
    pub python_executable: Option<String>,
    pub platform: Option<String>,
    pub cwd: Option<String>,
    pub gpu_available: Option<bool>,
    pub gpu_count: Option<usize>,
    pub gpus: Option<Vec<RawGpuProbeItem>>,
    pub cuda_available: Option<bool>,
    pub cuda_version: Option<String>,
    pub torch_version: Option<String>,
    pub system_memory_total_mb: Option<u64>,
    pub system_memory_available_mb: Option<u64>,
    pub read_only_inputs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawGpuProbeItem {
    pub index: Option<usize>,
    pub name: Option<String>,
    pub total_memory_mb: Option<u64>,
    pub free_memory_mb: Option<u64>,
}

pub const REMOTE_INSPECT_PYTHON_SCRIPT: &str = r#"import json, os, platform, sys
info = {
    "python_version": sys.version.split()[0],
    "python_executable": sys.executable,
    "platform": f"{platform.system()} {platform.release()} ({platform.machine()})",
    "cwd": os.getcwd(),
    "gpu_available": False,
    "gpu_count": 0,
    "gpus": [],
    "cuda_available": False,
    "cuda_version": None,
    "torch_version": None,
    "system_memory_total_mb": None,
    "system_memory_available_mb": None,
    "read_only_inputs": [],
}
try:
    if os.path.isfile("/proc/meminfo"):
        vals = {}
        with open("/proc/meminfo", "r", encoding="utf-8") as fh:
            for line in fh:
                parts = line.split(":", 1)
                if len(parts) == 2:
                    num = parts[1].strip().split()[0]
                    if num.isdigit():
                        vals[parts[0].strip()] = int(num)
        if "MemTotal" in vals:
            info["system_memory_total_mb"] = vals["MemTotal"] // 1024
        if "MemAvailable" in vals:
            info["system_memory_available_mb"] = vals["MemAvailable"] // 1024
except Exception:
    pass
try:
    if os.path.isdir("/kaggle/input"):
        info["read_only_inputs"] = sorted(
            f"/kaggle/input/{name}"
            for name in os.listdir("/kaggle/input")
            if not name.startswith(".")
        )
except Exception:
    pass
try:
    import torch
    info["torch_version"] = getattr(torch, "__version__", None)
    info["cuda_version"] = getattr(getattr(torch, "version", None), "cuda", None)
    has_cuda = bool(torch.cuda.is_available())
    info["cuda_available"] = has_cuda
    info["gpu_available"] = has_cuda
    if has_cuda:
        count = int(torch.cuda.device_count())
        info["gpu_count"] = count
        gpus = []
        for idx in range(count):
            name = torch.cuda.get_device_name(idx)
            total_mb = None
            free_mb = None
            try:
                free_b, total_b = torch.cuda.mem_get_info(idx)
                free_mb = int(free_b // (1024 * 1024))
                total_mb = int(total_b // (1024 * 1024))
            except Exception:
                try:
                    props = torch.cuda.get_device_properties(idx)
                    total_mb = int(props.total_memory // (1024 * 1024))
                except Exception:
                    pass
            gpus.append({"index": idx, "name": name, "total_memory_mb": total_mb, "free_memory_mb": free_mb})
        info["gpus"] = gpus
except Exception:
    pass
print("__SUTRA_RUNTIME_INFO__" + json.dumps(info))
"#;

pub fn parse_runtime_probe_stdout(text: &str) -> Option<RawRuntimeProbePayload> {
    for line in text.lines() {
        if let Some(json_part) = line.strip_prefix("__SUTRA_RUNTIME_INFO__") {
            if let Ok(parsed) = serde_json::from_str::<RawRuntimeProbePayload>(json_part.trim()) {
                return Some(parsed);
            }
        }
    }
    None
}

#[derive(Debug, Default)]
pub struct PendingCellRequest {
    pub request_id: String,
    pub cell_id: String,
    pub is_internal: bool,
    pub stdout_buf: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kaggle_vscode_compatible_url_and_strips_token_in_display() {
        let raw = "https://kkb-production.jupyter-proxy.kaggle.net/k/551234/eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.payload.sig/proxy/lab?token=tok_abc";
        let parsed =
            parse_remote_endpoint(RemoteProviderId::Kaggle, raw, None).expect("parse kaggle");
        assert_eq!(
            parsed.rest_base_url,
            "https://kkb-production.jupyter-proxy.kaggle.net/k/551234/eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.payload.sig/proxy"
        );
        assert!(parsed.ws_base_url.starts_with("wss://"));
        assert_eq!(parsed.auth_token.as_deref(), Some("tok_abc"));
        assert!(!parsed.sanitized_display_url.contains("eyJ0eXAi"));
        assert!(!parsed.sanitized_display_url.contains("tok_abc"));
        assert!(parsed.sanitized_display_url.contains("/k/551234/***/proxy"));
    }

    #[test]
    fn rejects_insecure_non_local_http_and_invalid_schemes() {
        assert!(parse_remote_endpoint(
            RemoteProviderId::Kaggle,
            "http://example.com/jupyter?token=abc",
            None
        )
        .is_err());
        assert!(
            parse_remote_endpoint(RemoteProviderId::Kaggle, "file:///etc/passwd", None).is_err()
        );
        assert!(parse_remote_endpoint(
            RemoteProviderId::Jupyter,
            "http://127.0.0.1:8888/?token=localdev",
            None
        )
        .is_ok());
    }

    #[test]
    fn builds_and_parses_jupyter_wire_messages_and_runtime_probe() {
        let (msg_id, raw_req) = build_execute_request_json("sess-1", "print(1)", false, true);
        let val: serde_json::Value = serde_json::from_str(&raw_req).expect("valid json");
        assert_eq!(val["header"]["msg_id"], msg_id);
        assert_eq!(val["header"]["msg_type"], "execute_request");
        assert_eq!(val["content"]["code"], "print(1)");

        let stream_out = normalize_iopub_output(
            "stream",
            &serde_json::json!({ "name": "stdout", "text": "hello\n" }),
        )
        .expect("stream output");
        assert_eq!(stream_out["output_type"], "stream");

        let probe_text = "noise\n__SUTRA_RUNTIME_INFO__{\"python_version\":\"3.10.12\",\"gpu_available\":true,\"gpu_count\":1,\"gpus\":[{\"index\":0,\"name\":\"Tesla T4\",\"total_memory_mb\":15102,\"free_memory_mb\":14800}],\"cuda_available\":true,\"cuda_version\":\"12.1\",\"torch_version\":\"2.3.0\"}\n";
        let probe = parse_runtime_probe_stdout(probe_text).expect("runtime probe");
        assert_eq!(probe.python_version.as_deref(), Some("3.10.12"));
        assert_eq!(
            probe.gpus.expect("gpus")[0].name.as_deref(),
            Some("Tesla T4")
        );
    }
}

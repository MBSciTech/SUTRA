use crate::notebook::manager::{KernelStatusEvent, NotebookExecutionEvent};
use crate::notebook::remote::artifacts::list_remote_directory;
use crate::notebook::remote::credentials::redact_text_secrets;
use crate::notebook::remote::protocol::ParsedRemoteEndpoint;
use crate::notebook::remote::types::{
    RemoteAutoSyncStatusEvent, RemoteConnectionStatusEvent, RemoteConnectionTestResult,
    RemoteKernelSpec, RemoteRunningKernel,
};
use reqwest::Client;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Clone)]
pub enum RemoteEventSink {
    Tauri(AppHandle),
    #[cfg(test)]
    TestChannel(std::sync::mpsc::Sender<RemoteTestEvent>),
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub enum RemoteTestEvent {
    KernelStatus(KernelStatusEvent),
    Execution(NotebookExecutionEvent),
    Connection(Box<RemoteConnectionStatusEvent>),
    AutoSyncStatus(RemoteAutoSyncStatusEvent),
}

impl RemoteEventSink {
    pub fn emit_kernel_status(&self, payload: KernelStatusEvent) {
        match self {
            RemoteEventSink::Tauri(app) => {
                let _ = app.emit("notebook://kernel-status", payload);
            }
            #[cfg(test)]
            RemoteEventSink::TestChannel(tx) => {
                let _ = tx.send(RemoteTestEvent::KernelStatus(payload));
            }
        }
    }

    pub fn emit_execution(&self, payload: NotebookExecutionEvent) {
        match self {
            RemoteEventSink::Tauri(app) => {
                let _ = app.emit("notebook://execution-event", payload);
            }
            #[cfg(test)]
            RemoteEventSink::TestChannel(tx) => {
                let _ = tx.send(RemoteTestEvent::Execution(payload));
            }
        }
    }

    pub fn emit_connection_status(&self, payload: RemoteConnectionStatusEvent) {
        match self {
            RemoteEventSink::Tauri(app) => {
                let _ = app.emit("remote://connection-status", payload);
            }
            #[cfg(test)]
            RemoteEventSink::TestChannel(tx) => {
                let _ = tx.send(RemoteTestEvent::Connection(Box::new(payload)));
            }
        }
    }

    pub fn emit_auto_sync_status(&self, payload: RemoteAutoSyncStatusEvent) {
        match self {
            RemoteEventSink::Tauri(app) => {
                let _ = app.emit("remote://auto-sync-status", payload);
            }
            #[cfg(test)]
            RemoteEventSink::TestChannel(tx) => {
                let _ = tx.send(RemoteTestEvent::AutoSyncStatus(payload));
            }
        }
    }
}

pub fn build_http_client() -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(90))
        .build()
        .map_err(|err| format!("Failed to initialize HTTPS client: {err}"))
}

fn map_http_error(context: &str, status: reqwest::StatusCode, body: &str) -> String {
    let clean_body = redact_text_secrets(body);
    let snippet = clean_body.chars().take(180).collect::<String>();
    match status.as_u16() {
        401 | 403 => format!(
            "{context}: Authentication rejected or Kaggle session token expired (HTTP {status}). Copy a fresh VS Code-Compatible URL from Kaggle -> Run -> Kaggle Jupyter Server."
        ),
        404 => format!(
            "{context}: Jupyter endpoint or kernel session not found (HTTP 404). Verify the Kaggle interactive session is running and URL ends cleanly (e.g. .../proxy)."
        ),
        502..=504 => format!(
            "{context}: Kaggle proxy or container timed out / unavailable (HTTP {status}). Ensure your interactive Kaggle session is active."
        ),
        _ => format!("{context}: Server returned HTTP {status}: {snippet}"),
    }
}

pub async fn test_remote_endpoint(
    http: &Client,
    endpoint: &ParsedRemoteEndpoint,
) -> Result<RemoteConnectionTestResult, String> {
    let mut api_req = http.get(endpoint.api_url("api"));
    if let Some(ref tok) = endpoint.auth_token {
        api_req = api_req.header("Authorization", format!("token {tok}"));
    }

    let api_resp = api_req.send().await.map_err(|err| {
        redact_text_secrets(&format!(
            "Unable to reach {}: {err}. Verify network access and that the Kaggle session is running.",
            endpoint.sanitized_display_url
        ))
    })?;

    if !api_resp.status().is_success() {
        let status = api_resp.status();
        let body = api_resp.text().await.unwrap_or_default();
        return Err(map_http_error("Jupyter Server check failed", status, &body));
    }

    let api_json: serde_json::Value = api_resp.json().await.unwrap_or_default();
    let server_version = api_json
        .get("version")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);

    // Fetch available kernelspecs
    let mut ks_req = http.get(endpoint.api_url("api/kernelspecs"));
    if let Some(ref tok) = endpoint.auth_token {
        ks_req = ks_req.header("Authorization", format!("token {tok}"));
    }
    let mut kernelspecs = Vec::new();
    if let Ok(ks_resp) = ks_req.send().await {
        if ks_resp.status().is_success() {
            if let Ok(ks_json) = ks_resp.json::<serde_json::Value>().await {
                if let Some(specs_obj) = ks_json.get("kernelspecs").and_then(|v| v.as_object()) {
                    for (name, entry) in specs_obj {
                        let spec = entry.get("spec");
                        let display_name = spec
                            .and_then(|s| s.get("display_name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or(name)
                            .to_string();
                        let language = spec
                            .and_then(|s| s.get("language"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("python")
                            .to_string();
                        kernelspecs.push(RemoteKernelSpec {
                            name: name.clone(),
                            display_name,
                            language,
                        });
                    }
                }
            }
        }
    }
    kernelspecs.sort_by(|a, b| a.display_name.cmp(&b.display_name));

    // Fetch currently running kernels
    let mut kr_req = http.get(endpoint.api_url("api/kernels"));
    if let Some(ref tok) = endpoint.auth_token {
        kr_req = kr_req.header("Authorization", format!("token {tok}"));
    }
    let mut running_kernels = Vec::new();
    if let Ok(kr_resp) = kr_req.send().await {
        if kr_resp.status().is_success() {
            if let Ok(arr) = kr_resp.json::<Vec<serde_json::Value>>().await {
                for item in arr {
                    let id = item
                        .get("id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if id.is_empty() {
                        continue;
                    }
                    let name = item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("python3")
                        .to_string();
                    let execution_state = item
                        .get("execution_state")
                        .and_then(|v| v.as_str())
                        .unwrap_or("idle")
                        .to_string();
                    let last_activity = item
                        .get("last_activity")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    running_kernels.push(RemoteRunningKernel {
                        id,
                        name,
                        execution_state,
                        last_activity,
                    });
                }
            }
        }
    }

    // Probe root contents to detect whether root is `/kaggle` or `/kaggle/working`
    let mut detected_working_dir = Some("sutra-project".to_string());
    let mut read_only_inputs = Vec::new();
    if let Ok(root_entries) = list_remote_directory(
        http,
        &endpoint.rest_base_url,
        endpoint.auth_token.as_deref(),
        "",
    )
    .await
    {
        let has_working = root_entries
            .iter()
            .any(|e| e.name == "working" && e.kind == "directory");
        if has_working {
            detected_working_dir = Some("working/sutra-project".to_string());
        }
        if let Some(input_dir) = root_entries
            .iter()
            .find(|e| e.name == "input" && e.kind == "directory")
        {
            if let Ok(inputs) = list_remote_directory(
                http,
                &endpoint.rest_base_url,
                endpoint.auth_token.as_deref(),
                &input_dir.path,
            )
            .await
            {
                read_only_inputs = inputs.into_iter().map(|i| i.path).collect();
            }
        }
    }

    Ok(RemoteConnectionTestResult {
        reachable: true,
        provider_id: endpoint.provider_id,
        sanitized_endpoint: endpoint.sanitized_display_url.clone(),
        server_version,
        kernelspecs,
        running_kernels,
        detected_working_dir,
        read_only_inputs,
        message: "Connected to remote Jupyter Server successfully.".to_string(),
    })
}

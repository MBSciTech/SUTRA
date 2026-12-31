use crate::filesystem::path_guard::canonicalize_clean;
use crate::notebook::manager::{KernelStatusEvent, NotebookExecutionEvent};
use crate::notebook::remote::artifacts::{
    detect_changed_artifacts, download_artifacts, list_remote_directory,
    snapshot_remote_directories,
};
use crate::notebook::remote::client::{build_http_client, test_remote_endpoint, RemoteEventSink};
use crate::notebook::remote::credentials::{
    redact_text_secrets, RemoteCredentialStore, StoredRemoteSecret,
};
use crate::notebook::remote::path_resolver::{now_unix_secs, plan_transparent_cell_execution};
use crate::notebook::remote::path_transform::rewrite_python_literals;
use crate::notebook::remote::protocol::{
    build_execute_request_json, normalize_iopub_output, parse_remote_endpoint,
    parse_runtime_probe_stdout, JupyterWireMessage, ParsedRemoteEndpoint, PendingCellRequest,
    REMOTE_INSPECT_PYTHON_SCRIPT,
};
use crate::notebook::remote::sync::{
    build_sync_plan, default_exclusions_vec, execute_sync_plan, upload_file_to_remote_contents,
    verify_remote_file_exists, SyncTransferCtx,
};
use crate::notebook::remote::types::{
    ArtifactDownloadRequest, ArtifactDownloadResult, AutoArtifactRetrievalResult, ConflictPolicy,
    PathReferenceStatus, PreparedExecutionRequest, PreparedExecutionResult,
    RemoteArtifactSnapshotEntry, RemoteAutoSyncPreferences, RemoteAutoSyncStatusEvent,
    RemoteConnectRequest, RemoteConnectionStatus, RemoteConnectionStatusEvent,
    RemoteConnectionTestResult, RemoteFileEntry, RemoteGpuInfo, RemotePathMapping,
    RemoteProviderId, RemoteRuntimeInfo, RemoteSyncConfig, RemoteTransferProgressEvent,
    SyncExecutionResult, SyncManifestEntry, TrustedLocalRoot,
};
use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot, Mutex as AsyncMutex};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

#[derive(Clone)]
pub struct ActiveRemoteSession {
    pub profile_id: String,
    pub endpoint: ParsedRemoteEndpoint,
    pub runtime: Arc<AsyncMutex<RemoteRuntimeInfo>>,
    pub ws_channels: Arc<AsyncMutex<HashMap<String, ActiveRemoteKernelChannel>>>,
}

pub struct ActiveRemoteKernelChannel {
    pub kernel_id: String,
    pub kernel_name: String,
    pub session_key: String,
    pub jupyter_session_id: String,
    pub tx: mpsc::UnboundedSender<String>,
    pub pending: Arc<AsyncMutex<HashMap<String, PendingCellRequest>>>,
    pub inspect_waiters: Arc<AsyncMutex<HashMap<String, oneshot::Sender<String>>>>,
    pub disconnect_tx: Option<oneshot::Sender<()>>,
}

pub struct RemoteComputeManagerState {
    runtime: Runtime,
    http: Client,
    pub credentials: RemoteCredentialStore,
    sessions: StdMutex<HashMap<String, Arc<ActiveRemoteSession>>>,
    transfer_cancels: StdMutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Default for RemoteComputeManagerState {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteComputeManagerState {
    pub fn new() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(4)
            .build()
            .expect("create Tokio runtime for remote compute");
        let http = build_http_client().expect("build reqwest client");
        Self {
            runtime,
            http,
            credentials: RemoteCredentialStore::new(),
            sessions: StdMutex::new(HashMap::new()),
            transfer_cancels: StdMutex::new(HashMap::new()),
        }
    }

    #[cfg(test)]
    pub fn block_on<F: std::future::Future>(&self, fut: F) -> F::Output {
        self.runtime.block_on(fut)
    }

    pub async fn test_connection_async(
        &self,
        provider_id: RemoteProviderId,
        raw_url: &str,
        auth_token: Option<&str>,
    ) -> Result<RemoteConnectionTestResult, String> {
        let parsed = parse_remote_endpoint(provider_id, raw_url, auth_token)?;
        test_remote_endpoint(&self.http, &parsed).await
    }

    pub fn http_client(&self) -> &Client {
        &self.http
    }

    pub fn resolve_endpoint_from_request(
        &self,
        req: &RemoteConnectRequest,
    ) -> Result<(String, ParsedRemoteEndpoint, StoredRemoteSecret), String> {
        let profile_id = req
            .profile_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("{}:default", req.provider_id.as_str()));

        let cred_key = RemoteCredentialStore::credential_key_for_profile(&profile_id);
        let raw_url_opt = req
            .connection_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let raw_tok_opt = req
            .auth_token
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        let secret = if let Some(url) = raw_url_opt {
            StoredRemoteSecret {
                connection_url: url,
                auth_token: raw_tok_opt,
            }
        } else if req.use_saved_credentials {
            self.credentials.load_secret(&cred_key).ok_or_else(|| {
                "No saved connection URL/credentials found in OS credential storage for this profile. Paste a fresh VS Code-Compatible URL.".to_string()
            })?
        } else {
            return Err("Remote Jupyter Server connection URL is required.".to_string());
        };

        let parsed = parse_remote_endpoint(
            req.provider_id,
            &secret.connection_url,
            secret.auth_token.as_deref(),
        )?;

        Ok((profile_id, parsed, secret))
    }

    pub async fn connect_profile_async(
        &self,
        sink: RemoteEventSink,
        req: &RemoteConnectRequest,
    ) -> Result<(String, RemoteRuntimeInfo, RemoteConnectionTestResult, bool), String> {
        let (profile_id, endpoint, secret) = self.resolve_endpoint_from_request(req)?;
        let cred_key = RemoteCredentialStore::credential_key_for_profile(&profile_id);

        sink.emit_connection_status(RemoteConnectionStatusEvent {
            profile_id: profile_id.clone(),
            provider_id: endpoint.provider_id,
            status: RemoteConnectionStatus::Connecting,
            message: Some("Connecting to remote Jupyter Server...".to_string()),
            runtime: None,
        });

        let test_res = match test_remote_endpoint(&self.http, &endpoint).await {
            Ok(res) => res,
            Err(err) => {
                sink.emit_connection_status(RemoteConnectionStatusEvent {
                    profile_id: profile_id.clone(),
                    provider_id: endpoint.provider_id,
                    status: RemoteConnectionStatus::Error,
                    message: Some(err.clone()),
                    runtime: None,
                });
                return Err(err);
            }
        };

        let saved_in_os = self.credentials.store_secret(&cred_key, &secret)?;

        let remote_working_dir = req
            .remote_working_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .or_else(|| test_res.detected_working_dir.clone())
            .unwrap_or_else(|| "sutra-project".to_string());

        let initial_kernel = test_res.running_kernels.first();
        let runtime_info = RemoteRuntimeInfo {
            profile_id: profile_id.clone(),
            provider_id: endpoint.provider_id,
            connection_status: RemoteConnectionStatus::Connected,
            sanitized_endpoint: endpoint.sanitized_display_url.clone(),
            server_version: test_res.server_version.clone(),
            kernel_id: initial_kernel.map(|k| k.id.clone()),
            kernel_name: initial_kernel
                .map(|k| k.name.clone())
                .or_else(|| test_res.kernelspecs.first().map(|k| k.name.clone())),
            python_version: None,
            python_executable: None,
            platform_info: None,
            gpu_available: false,
            gpu_count: 0,
            gpus: Vec::new(),
            cuda_available: false,
            cuda_version: None,
            torch_version: None,
            system_memory_total_mb: None,
            system_memory_available_mb: None,
            remote_working_dir: remote_working_dir.clone(),
            remote_cwd: None,
            read_only_inputs: test_res.read_only_inputs.clone(),
            session_status: "Connected".to_string(),
            last_error: None,
        };

        let session = Arc::new(ActiveRemoteSession {
            profile_id: profile_id.clone(),
            endpoint,
            runtime: Arc::new(AsyncMutex::new(runtime_info.clone())),
            ws_channels: Arc::new(AsyncMutex::new(HashMap::new())),
        });

        self.disconnect_profile_async(&sink, &profile_id).await;

        if let Ok(mut guard) = self.sessions.lock() {
            guard.insert(profile_id.clone(), session);
        }

        sink.emit_connection_status(RemoteConnectionStatusEvent {
            profile_id: profile_id.clone(),
            provider_id: runtime_info.provider_id,
            status: RemoteConnectionStatus::Connected,
            message: Some("Remote Jupyter connection ready.".to_string()),
            runtime: Some(runtime_info.clone()),
        });

        Ok((profile_id, runtime_info, test_res, saved_in_os))
    }

    pub async fn disconnect_profile_async(&self, sink: &RemoteEventSink, profile_id: &str) {
        let removed = if let Ok(mut guard) = self.sessions.lock() {
            guard.remove(profile_id)
        } else {
            None
        };

        if let Some(sess) = removed {
            let mut channels = sess.ws_channels.lock().await;
            for (_key, mut ch) in channels.drain() {
                if let Some(stop) = ch.disconnect_tx.take() {
                    let _ = stop.send(());
                }
                sink.emit_kernel_status(KernelStatusEvent {
                    session_key: ch.session_key,
                    status: "stopped".to_string(),
                    kernel_name: Some(ch.kernel_name),
                    message: Some("Disconnected from remote session.".to_string()),
                });
            }
            drop(channels);
            let mut rt = sess.runtime.lock().await;
            rt.connection_status = RemoteConnectionStatus::Disconnected;
            rt.session_status = "Disconnected".to_string();

            sink.emit_connection_status(RemoteConnectionStatusEvent {
                profile_id: profile_id.to_string(),
                provider_id: sess.endpoint.provider_id,
                status: RemoteConnectionStatus::Disconnected,
                message: Some(
                    "Disconnected from SUTRA (remote Kaggle session left running).".to_string(),
                ),
                runtime: None,
            });
        }
    }

    pub fn get_session(&self, profile_id: &str) -> Result<Arc<ActiveRemoteSession>, String> {
        self.sessions
            .lock()
            .map_err(|_| "Remote session state lock poisoned".to_string())?
            .get(profile_id)
            .cloned()
            .ok_or_else(|| {
                "Remote compute session is not connected. Connect to Kaggle first.".to_string()
            })
    }

    pub async fn get_runtime_info_async(
        &self,
        profile_id: &str,
    ) -> Result<RemoteRuntimeInfo, String> {
        let sess = self.get_session(profile_id)?;
        let rt = sess.runtime.lock().await.clone();
        Ok(rt)
    }

    pub fn get_runtime_info(&self, profile_id: &str) -> Result<RemoteRuntimeInfo, String> {
        let sess = self.get_session(profile_id)?;
        if let Ok(guard) = sess.runtime.try_lock() {
            return Ok(guard.clone());
        }
        Err("Runtime state temporarily busy".to_string())
    }

    pub async fn start_remote_kernel_async(
        &self,
        sink: RemoteEventSink,
        profile_id: &str,
        session_key: &str,
        kernel_name: Option<&str>,
        reuse_kernel_id: Option<&str>,
    ) -> Result<RemoteRuntimeInfo, String> {
        let sess = self.get_session(profile_id)?;
        let requested_name = kernel_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("python3")
            .to_string();

        sink.emit_kernel_status(KernelStatusEvent {
            session_key: session_key.to_string(),
            status: "starting".to_string(),
            kernel_name: Some(requested_name.clone()),
            message: None,
        });

        let mut target_id = reuse_kernel_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);
        let mut resolved_name = requested_name.clone();

        if let Some(ref kid) = target_id {
            let mut check_req = self
                .http
                .get(sess.endpoint.api_url(&format!("api/kernels/{kid}")));
            if let Some(ref tok) = sess.endpoint.auth_token {
                check_req = check_req.header("Authorization", format!("token {tok}"));
            }
            match check_req.send().await {
                Ok(resp) if resp.status().is_success() => {
                    if let Ok(val) = resp.json::<serde_json::Value>().await {
                        if let Some(n) = val.get("name").and_then(|v| v.as_str()) {
                            resolved_name = n.to_string();
                        }
                    }
                }
                _ => {
                    target_id = None;
                }
            }
        }

        if target_id.is_none() {
            let mut list_req = self.http.get(sess.endpoint.api_url("api/kernels"));
            if let Some(ref tok) = sess.endpoint.auth_token {
                list_req = list_req.header("Authorization", format!("token {tok}"));
            }
            if let Ok(resp) = list_req.send().await {
                if resp.status().is_success() {
                    if let Ok(arr) = resp.json::<Vec<serde_json::Value>>().await {
                        if let Some(found) = arr
                            .iter()
                            .find(|k| {
                                k.get("name").and_then(|v| v.as_str())
                                    == Some(resolved_name.as_str())
                            })
                            .or_else(|| arr.first())
                        {
                            if let Some(id) = found.get("id").and_then(|v| v.as_str()) {
                                target_id = Some(id.to_string());
                                if let Some(n) = found.get("name").and_then(|v| v.as_str()) {
                                    resolved_name = n.to_string();
                                }
                            }
                        }
                    }
                }
            }
        }

        if target_id.is_none() {
            let mut create_req = self
                .http
                .post(sess.endpoint.api_url("api/kernels"))
                .json(&serde_json::json!({ "name": resolved_name }));
            if let Some(ref tok) = sess.endpoint.auth_token {
                create_req = create_req.header("Authorization", format!("token {tok}"));
            }
            let resp = create_req.send().await.map_err(|err| {
                redact_text_secrets(&format!("Failed starting remote kernel: {err}"))
            })?;
            if !resp.status().is_success() {
                let st = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(redact_text_secrets(&format!(
                    "Failed starting remote kernel (HTTP {st}): {body}"
                )));
            }
            let val: serde_json::Value = resp
                .json()
                .await
                .map_err(|err| format!("Invalid kernel start response JSON: {err}"))?;
            let id = val
                .get("id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Remote kernel creation did not return kernel id.".to_string())?
                .to_string();
            target_id = Some(id);
        }

        let kernel_id = target_id.unwrap();
        let actual_kernel_name = resolved_name;
        self.attach_websocket_channel(
            &sess,
            sink.clone(),
            session_key,
            &kernel_id,
            &actual_kernel_name,
        )
        .await?;

        {
            let mut rt = sess.runtime.lock().await;
            rt.kernel_id = Some(kernel_id);
            rt.kernel_name = Some(actual_kernel_name.clone());
            rt.session_status = "Idle".to_string();
            rt.last_error = None;
        }

        sink.emit_kernel_status(KernelStatusEvent {
            session_key: session_key.to_string(),
            status: "idle".to_string(),
            kernel_name: Some(actual_kernel_name),
            message: None,
        });

        let _ = self
            .inspect_runtime_internal_async(&sess, &sink, session_key)
            .await;
        let final_rt = sess.runtime.lock().await.clone();
        sink.emit_connection_status(RemoteConnectionStatusEvent {
            profile_id: profile_id.to_string(),
            provider_id: final_rt.provider_id,
            status: final_rt.connection_status,
            message: None,
            runtime: Some(final_rt.clone()),
        });
        Ok(final_rt)
    }

    async fn attach_websocket_channel(
        &self,
        sess: &Arc<ActiveRemoteSession>,
        sink: RemoteEventSink,
        session_key: &str,
        kernel_id: &str,
        kernel_name: &str,
    ) -> Result<(), String> {
        {
            let mut channels = sess.ws_channels.lock().await;
            if let Some(mut old) = channels.remove(session_key) {
                if let Some(stop) = old.disconnect_tx.take() {
                    let _ = stop.send(());
                }
            }
        }

        let jupyter_session_id = Uuid::new_v4().to_string();
        let ws_url = sess
            .endpoint
            .ws_channels_url(kernel_id, &jupyter_session_id);
        let mut ws_req = ws_url
            .into_client_request()
            .map_err(|err| redact_text_secrets(&format!("Invalid WebSocket URL: {err}")))?;
        if let Some(ref tok) = sess.endpoint.auth_token {
            if let Ok(header_val) = format!("token {tok}").parse() {
                ws_req.headers_mut().insert("Authorization", header_val);
            }
        }

        let (ws_stream, _) = tokio_tungstenite::connect_async(ws_req)
            .await
            .map_err(|err| {
                redact_text_secrets(&format!(
                    "Failed connecting to remote Jupyter kernel WebSocket channels: {err}"
                ))
            })?;

        let (mut ws_sink, mut ws_read) = ws_stream.split();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();

        let pending_map: Arc<AsyncMutex<HashMap<String, PendingCellRequest>>> =
            Arc::new(AsyncMutex::new(HashMap::new()));
        let inspect_map: Arc<AsyncMutex<HashMap<String, oneshot::Sender<String>>>> =
            Arc::new(AsyncMutex::new(HashMap::new()));

        let channel_record = ActiveRemoteKernelChannel {
            kernel_id: kernel_id.to_string(),
            kernel_name: kernel_name.to_string(),
            session_key: session_key.to_string(),
            jupyter_session_id,
            tx: out_tx,
            pending: Arc::clone(&pending_map),
            inspect_waiters: Arc::clone(&inspect_map),
            disconnect_tx: Some(stop_tx),
        };

        {
            let mut channels = sess.ws_channels.lock().await;
            channels.insert(session_key.to_string(), channel_record);
        }

        let sk = session_key.to_string();
        let kname = kernel_name.to_string();
        let prof_id = sess.profile_id.clone();
        let prov_id = sess.endpoint.provider_id;
        let rt_arc = Arc::clone(&sess.runtime);

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = &mut stop_rx => {
                        let _ = ws_sink.close().await;
                        break;
                    }
                    maybe_msg = out_rx.recv() => {
                        match maybe_msg {
                            Some(text) => {
                                if ws_sink.send(Message::Text(text.into())).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                    incoming = ws_read.next() => {
                        match incoming {
                            Some(Ok(Message::Text(txt))) => {
                                Self::handle_ws_frame(
                                    &txt,
                                    &sk,
                                    &kname,
                                    &sink,
                                    &pending_map,
                                    &inspect_map,
                                ).await;
                            }
                            Some(Ok(Message::Ping(payload))) => {
                                let _ = ws_sink.send(Message::Pong(payload)).await;
                            }
                            Some(Ok(Message::Close(_))) | None => {
                                {
                                    let mut rt = rt_arc.lock().await;
                                    rt.connection_status = RemoteConnectionStatus::Expired;
                                    rt.session_status = "Channel disconnected / expired".to_string();
                                }
                                sink.emit_kernel_status(KernelStatusEvent {
                                    session_key: sk.clone(),
                                    status: "error".to_string(),
                                    kernel_name: Some(kname.clone()),
                                    message: Some("Remote kernel WebSocket disconnected or session expired. Use Reconnect to reattach or start a fresh Kaggle session.".to_string()),
                                });
                                sink.emit_connection_status(RemoteConnectionStatusEvent {
                                    profile_id: prof_id.clone(),
                                    provider_id: prov_id,
                                    status: RemoteConnectionStatus::Expired,
                                    message: Some("Remote kernel channel disconnected.".to_string()),
                                    runtime: None,
                                });
                                break;
                            }
                            Some(Err(err)) => {
                                let msg = redact_text_secrets(&format!("Remote WebSocket error: {err}"));
                                {
                                    let mut rt = rt_arc.lock().await;
                                    rt.connection_status = RemoteConnectionStatus::Error;
                                    rt.last_error = Some(msg.clone());
                                    rt.session_status = "Connection interrupted".to_string();
                                }
                                sink.emit_kernel_status(KernelStatusEvent {
                                    session_key: sk.clone(),
                                    status: "error".to_string(),
                                    kernel_name: Some(kname.clone()),
                                    message: Some(msg.clone()),
                                });
                                sink.emit_connection_status(RemoteConnectionStatusEvent {
                                    profile_id: prof_id.clone(),
                                    provider_id: prov_id,
                                    status: RemoteConnectionStatus::Error,
                                    message: Some(msg),
                                    runtime: None,
                                });
                                break;
                            }
                            _ => {}
                        }
                    }
                }
            }
        });

        Ok(())
    }

    async fn handle_ws_frame(
        raw_text: &str,
        session_key: &str,
        kernel_name: &str,
        sink: &RemoteEventSink,
        pending_map: &Arc<AsyncMutex<HashMap<String, PendingCellRequest>>>,
        inspect_map: &Arc<AsyncMutex<HashMap<String, oneshot::Sender<String>>>>,
    ) {
        let Ok(msg) = serde_json::from_str::<JupyterWireMessage>(raw_text) else {
            return;
        };
        let parent_id = msg
            .parent_header
            .get("msg_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let msg_type = msg.header.msg_type.as_str();

        if msg_type == "status" {
            let exec_state = msg
                .content
                .get("execution_state")
                .and_then(|v| v.as_str())
                .unwrap_or("idle");
            let mapped = match exec_state {
                "busy" => "busy",
                "starting" => "starting",
                _ => "idle",
            };
            sink.emit_kernel_status(KernelStatusEvent {
                session_key: session_key.to_string(),
                status: mapped.to_string(),
                kernel_name: Some(kernel_name.to_string()),
                message: None,
            });
            return;
        }

        if parent_id.is_empty() {
            return;
        }

        if msg_type == "execute_reply" {
            let removed = {
                let mut guard = pending_map.lock().await;
                guard.remove(&parent_id)
            };
            if let Some(req) = removed {
                if req.is_internal {
                    if let Some(waiter) = inspect_map.lock().await.remove(&parent_id) {
                        let _ = waiter.send(req.stdout_buf);
                    }
                } else {
                    let status = msg
                        .content
                        .get("status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("ok")
                        .to_string();
                    let execution_count =
                        msg.content.get("execution_count").and_then(|v| v.as_i64());
                    let error = msg
                        .content
                        .get("evalue")
                        .and_then(|v| v.as_str())
                        .map(ToString::to_string);
                    sink.emit_execution(NotebookExecutionEvent {
                        session_key: session_key.to_string(),
                        kind: "execute_reply".to_string(),
                        request_id: req.request_id,
                        cell_id: req.cell_id,
                        output: None,
                        execution_count,
                        status: Some(status),
                        error,
                        wait: None,
                    });
                }
            }
            return;
        }

        if msg_type == "clear_output" {
            let info = {
                let guard = pending_map.lock().await;
                guard
                    .get(&parent_id)
                    .filter(|r| !r.is_internal)
                    .map(|r| (r.request_id.clone(), r.cell_id.clone()))
            };
            if let Some((request_id, cell_id)) = info {
                let wait = msg.content.get("wait").and_then(|v| v.as_bool());
                sink.emit_execution(NotebookExecutionEvent {
                    session_key: session_key.to_string(),
                    kind: "clear_output".to_string(),
                    request_id,
                    cell_id,
                    output: None,
                    execution_count: None,
                    status: None,
                    error: None,
                    wait,
                });
            }
            return;
        }

        if let Some(normalized) = normalize_iopub_output(msg_type, &msg.content) {
            let mut guard = pending_map.lock().await;
            if let Some(req) = guard.get_mut(&parent_id) {
                if req.is_internal {
                    if msg_type == "stream" {
                        if let Some(txt) = msg.content.get("text").and_then(|v| v.as_str()) {
                            req.stdout_buf.push_str(txt);
                        }
                    }
                    return;
                }
                sink.emit_execution(NotebookExecutionEvent {
                    session_key: session_key.to_string(),
                    kind: "output".to_string(),
                    request_id: req.request_id.clone(),
                    cell_id: req.cell_id.clone(),
                    output: Some(normalized),
                    execution_count: None,
                    status: None,
                    error: None,
                    wait: None,
                });
            }
        }
    }

    pub async fn execute_remote_cell_async(
        &self,
        profile_id: &str,
        session_key: &str,
        request_id: &str,
        cell_id: &str,
        code: &str,
    ) -> Result<(), String> {
        let sess = self.get_session(profile_id)?;
        let channels = sess.ws_channels.lock().await;
        let ch = channels.get(session_key).ok_or_else(|| {
            "No connected remote kernel channel for this notebook. Start or reconnect the remote kernel first.".to_string()
        })?;
        let (msg_id, raw_json) =
            build_execute_request_json(&ch.jupyter_session_id, code, false, true);
        {
            let mut pending = ch.pending.lock().await;
            pending.insert(
                msg_id,
                PendingCellRequest {
                    request_id: request_id.to_string(),
                    cell_id: cell_id.to_string(),
                    is_internal: false,
                    stdout_buf: String::new(),
                },
            );
        }
        ch.tx
            .send(raw_json)
            .map_err(|_| "Remote kernel channel closed. Reconnect before executing.".to_string())?;
        Ok(())
    }

    async fn inspect_runtime_internal_async(
        &self,
        sess: &Arc<ActiveRemoteSession>,
        sink: &RemoteEventSink,
        session_key: &str,
    ) -> Result<RemoteRuntimeInfo, String> {
        let (tx, wait_tx, rx_wait, jsid, pending_arc, inspect_arc) = {
            let channels = sess.ws_channels.lock().await;
            let ch = channels.get(session_key).ok_or_else(|| {
                "Start a remote kernel first to inspect GPU/Python specifications.".to_string()
            })?;
            let (wait_tx, wait_rx) = oneshot::channel::<String>();
            (
                ch.tx.clone(),
                wait_tx,
                wait_rx,
                ch.jupyter_session_id.clone(),
                Arc::clone(&ch.pending),
                Arc::clone(&ch.inspect_waiters),
            )
        };

        let (msg_id, raw_json) =
            build_execute_request_json(&jsid, REMOTE_INSPECT_PYTHON_SCRIPT, false, false);
        {
            let mut pending = pending_arc.lock().await;
            pending.insert(
                msg_id.clone(),
                PendingCellRequest {
                    request_id: format!("__sutra_inspect__{msg_id}"),
                    cell_id: "__sutra_inspect__".to_string(),
                    is_internal: true,
                    stdout_buf: String::new(),
                },
            );
        }
        {
            let mut waiters = inspect_arc.lock().await;
            waiters.insert(msg_id.clone(), wait_tx);
        }

        if tx.send(raw_json).is_err() {
            return Err("Remote kernel channel closed during runtime inspection.".to_string());
        }

        let stdout_result = match tokio::time::timeout(Duration::from_secs(12), rx_wait).await {
            Ok(Ok(stdout)) => stdout,
            Ok(Err(_)) => return Err("Runtime inspection was cancelled.".to_string()),
            Err(_) => return Err("Timed out waiting for remote GPU inspection.".to_string()),
        };

        let probe = parse_runtime_probe_stdout(&stdout_result).ok_or_else(|| {
            "Remote runtime did not emit structured hardware metadata.".to_string()
        })?;

        let updated = {
            let mut rt = sess.runtime.lock().await;
            rt.python_version = probe.python_version;
            rt.python_executable = probe.python_executable;
            rt.platform_info = probe.platform;
            rt.remote_cwd = probe.cwd;
            rt.gpu_available = probe.gpu_available.unwrap_or(false);
            rt.gpu_count = probe.gpu_count.unwrap_or(0);
            rt.gpus = probe
                .gpus
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(i, g)| RemoteGpuInfo {
                    index: g.index.unwrap_or(i),
                    name: g.name.unwrap_or_else(|| format!("GPU {i}")),
                    total_memory_mb: g.total_memory_mb,
                    free_memory_mb: g.free_memory_mb,
                })
                .collect();
            rt.cuda_available = probe.cuda_available.unwrap_or(false);
            rt.cuda_version = probe.cuda_version;
            rt.torch_version = probe.torch_version;
            rt.system_memory_total_mb = probe.system_memory_total_mb;
            rt.system_memory_available_mb = probe.system_memory_available_mb;
            if let Some(inputs) = probe.read_only_inputs {
                if !inputs.is_empty() {
                    rt.read_only_inputs = inputs;
                }
            }
            rt.clone()
        };

        sink.emit_connection_status(RemoteConnectionStatusEvent {
            profile_id: updated.profile_id.clone(),
            provider_id: updated.provider_id,
            status: updated.connection_status,
            message: None,
            runtime: Some(updated.clone()),
        });

        Ok(updated)
    }

    pub async fn inspect_runtime_async(
        &self,
        sink: RemoteEventSink,
        profile_id: &str,
        session_key: &str,
    ) -> Result<RemoteRuntimeInfo, String> {
        let sess = self.get_session(profile_id)?;
        self.inspect_runtime_internal_async(&sess, &sink, session_key)
            .await
    }

    pub async fn interrupt_remote_kernel_async(
        &self,
        profile_id: &str,
        session_key: &str,
    ) -> Result<(), String> {
        let sess = self.get_session(profile_id)?;
        let kernel_id = {
            let channels = sess.ws_channels.lock().await;
            channels
                .get(session_key)
                .map(|c| c.kernel_id.clone())
                .ok_or_else(|| "No active remote kernel to interrupt.".to_string())?
        };
        let mut req = self.http.post(
            sess.endpoint
                .api_url(&format!("api/kernels/{kernel_id}/interrupt")),
        );
        if let Some(ref tok) = sess.endpoint.auth_token {
            req = req.header("Authorization", format!("token {tok}"));
        }
        let resp = req.send().await.map_err(|err| {
            redact_text_secrets(&format!("Failed interrupting remote kernel: {err}"))
        })?;
        if !resp.status().is_success() {
            return Err(format!(
                "Remote kernel interrupt failed (HTTP {})",
                resp.status()
            ));
        }
        Ok(())
    }

    pub async fn restart_remote_kernel_async(
        &self,
        sink: RemoteEventSink,
        profile_id: &str,
        session_key: &str,
    ) -> Result<(), String> {
        let sess = self.get_session(profile_id)?;
        let (kernel_id, kernel_name) = {
            let channels = sess.ws_channels.lock().await;
            let ch = channels
                .get(session_key)
                .ok_or_else(|| "No active remote kernel to restart.".to_string())?;
            (ch.kernel_id.clone(), ch.kernel_name.clone())
        };

        sink.emit_kernel_status(KernelStatusEvent {
            session_key: session_key.to_string(),
            status: "restarting".to_string(),
            kernel_name: Some(kernel_name.clone()),
            message: None,
        });

        let mut req = self.http.post(
            sess.endpoint
                .api_url(&format!("api/kernels/{kernel_id}/restart")),
        );
        if let Some(ref tok) = sess.endpoint.auth_token {
            req = req.header("Authorization", format!("token {tok}"));
        }
        let resp = req.send().await.map_err(|err| {
            redact_text_secrets(&format!("Failed restarting remote kernel: {err}"))
        })?;
        if !resp.status().is_success() {
            return Err(format!(
                "Remote kernel restart failed (HTTP {})",
                resp.status()
            ));
        }

        {
            let channels = sess.ws_channels.lock().await;
            if let Some(ch) = channels.get(session_key) {
                let mut pending = ch.pending.lock().await;
                for (_msg_id, item) in pending.drain() {
                    if !item.is_internal {
                        sink.emit_execution(NotebookExecutionEvent {
                            session_key: session_key.to_string(),
                            kind: "execute_reply".to_string(),
                            request_id: item.request_id,
                            cell_id: item.cell_id,
                            output: None,
                            execution_count: None,
                            status: Some("aborted".to_string()),
                            error: Some("Remote kernel restarted.".to_string()),
                            wait: None,
                        });
                    }
                }
            }
        }

        self.attach_websocket_channel(&sess, sink.clone(), session_key, &kernel_id, &kernel_name)
            .await?;

        sink.emit_kernel_status(KernelStatusEvent {
            session_key: session_key.to_string(),
            status: "idle".to_string(),
            kernel_name: Some(kernel_name),
            message: None,
        });
        Ok(())
    }

    pub async fn shutdown_remote_kernel_async(
        &self,
        sink: &RemoteEventSink,
        profile_id: &str,
        session_key: &str,
    ) -> Result<(), String> {
        let sess = self.get_session(profile_id)?;
        let removed = {
            let mut channels = sess.ws_channels.lock().await;
            channels.remove(session_key)
        };
        if let Some(mut ch) = removed {
            let kernel_id = ch.kernel_id.clone();
            if let Some(stop) = ch.disconnect_tx.take() {
                let _ = stop.send(());
            }
            let mut req = self
                .http
                .delete(sess.endpoint.api_url(&format!("api/kernels/{kernel_id}")));
            if let Some(ref tok) = sess.endpoint.auth_token {
                req = req.header("Authorization", format!("token {tok}"));
            }
            let resp = req.send().await.map_err(|err| {
                redact_text_secrets(&format!("Failed shutting down remote kernel: {err}"))
            })?;
            if !resp.status().is_success() && resp.status().as_u16() != 404 {
                return Err(format!(
                    "Remote kernel shutdown failed (HTTP {})",
                    resp.status()
                ));
            }
            sink.emit_kernel_status(KernelStatusEvent {
                session_key: session_key.to_string(),
                status: "stopped".to_string(),
                kernel_name: Some(ch.kernel_name),
                message: Some("Remote kernel shut down.".to_string()),
            });
        }
        Ok(())
    }

    pub async fn run_sync_async<F>(
        &self,
        profile_id: &str,
        workspace_root: &str,
        config: &RemoteSyncConfig,
        transfer_id: &str,
        on_progress: F,
    ) -> Result<(SyncExecutionResult, HashMap<String, SyncManifestEntry>), String>
    where
        F: FnMut(RemoteTransferProgressEvent),
    {
        if config.paused {
            return Err(
                "Synchronization is currently paused. Resume synchronization to upload files."
                    .to_string(),
            );
        }
        let sess = self.get_session(profile_id)?;
        let plan = build_sync_plan(workspace_root, config)?;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.transfer_cancels.lock() {
            guard.insert(transfer_id.to_string(), Arc::clone(&cancel_flag));
        }

        let mut next_manifest = config.manifest.clone();
        let transfer_ctx = SyncTransferCtx {
            http: &self.http,
            rest_base_url: &sess.endpoint.rest_base_url,
            auth_token: sess.endpoint.auth_token.as_deref(),
            transfer_id,
            cancel_flag: &cancel_flag,
        };
        let result = execute_sync_plan(&transfer_ctx, &plan, &mut next_manifest, on_progress).await;

        if let Ok(mut guard) = self.transfer_cancels.lock() {
            guard.remove(transfer_id);
        }

        Ok((result, next_manifest))
    }

    pub async fn sync_single_notebook_file_async(
        &self,
        profile_id: &str,
        local_notebook_path: &str,
        remote_working_dir: &str,
    ) -> Result<String, String> {
        let sess = self.get_session(profile_id)?;
        let path = Path::new(local_notebook_path);
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Invalid notebook path.".to_string())?;
        let remote_path = format!("{}/{}", remote_working_dir.trim_matches('/'), file_name);
        let mut created_dirs = HashSet::new();
        upload_file_to_remote_contents(
            &self.http,
            &sess.endpoint.rest_base_url,
            sess.endpoint.auth_token.as_deref(),
            path,
            &remote_path,
            &mut created_dirs,
        )
        .await?;
        Ok(remote_path)
    }

    pub async fn list_remote_files_async(
        &self,
        profile_id: &str,
        remote_dir: &str,
    ) -> Result<Vec<RemoteFileEntry>, String> {
        let sess = self.get_session(profile_id)?;
        list_remote_directory(
            &self.http,
            &sess.endpoint.rest_base_url,
            sess.endpoint.auth_token.as_deref(),
            remote_dir,
        )
        .await
    }

    pub async fn download_remote_artifacts_async<F>(
        &self,
        profile_id: &str,
        request: &ArtifactDownloadRequest,
        transfer_id: &str,
        on_progress: F,
    ) -> Result<ArtifactDownloadResult, String>
    where
        F: FnMut(RemoteTransferProgressEvent),
    {
        let sess = self.get_session(profile_id)?;
        let cancel_flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.transfer_cancels.lock() {
            guard.insert(transfer_id.to_string(), Arc::clone(&cancel_flag));
        }

        let result = download_artifacts(
            &self.http,
            &sess.endpoint.rest_base_url,
            sess.endpoint.auth_token.as_deref(),
            transfer_id,
            request,
            &cancel_flag,
            on_progress,
        )
        .await;

        if let Ok(mut guard) = self.transfer_cancels.lock() {
            guard.remove(transfer_id);
        }

        result
    }

    /// Resolves local path references in a remote notebook cell, synchronizes only
    /// missing/modified files inside workspace or trusted roots, verifies remote presence,
    /// and returns a temporary transformed execution script without modifying saved code.
    #[allow(clippy::too_many_arguments)]
    pub async fn prepare_and_sync_cell_async<F>(
        &self,
        sink: &RemoteEventSink,
        request: &PreparedExecutionRequest,
        trusted_roots: &[TrustedLocalRoot],
        existing_mappings: &[RemotePathMapping],
        sync_manifest: &HashMap<String, SyncManifestEntry>,
        prefs: &RemoteAutoSyncPreferences,
        mut on_transfer_progress: F,
    ) -> Result<(PreparedExecutionResult, Vec<RemotePathMapping>), String>
    where
        F: FnMut(RemoteTransferProgressEvent),
    {
        if !prefs.auto_sync_enabled {
            return Ok((
                PreparedExecutionResult {
                    ready: true,
                    transformed_code: request.code.clone(),
                    original_code_preserved: true,
                    status_label: "Auto-sync disabled".to_string(),
                    references: Vec::new(),
                    uploaded_count: 0,
                    reused_count: 0,
                    total_uploaded_bytes: 0,
                    needs_trust_roots: Vec::new(),
                    needs_sensitive_paths: Vec::new(),
                    needs_large_confirm: Vec::new(),
                    warnings: Vec::new(),
                    error_message: None,
                },
                Vec::new(),
            ));
        }

        sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
            session_key: request.session_key.clone(),
            cell_id: request.cell_id.clone(),
            phase: "resolving".to_string(),
            label: "Resolving paths...".to_string(),
            completed_files: 0,
            total_files: 0,
            message: None,
        });

        let sess = self.get_session(&request.profile_id)?;
        let remote_cwd = {
            let rt = sess.runtime.lock().await;
            rt.remote_cwd.clone()
        };

        let mut plan = plan_transparent_cell_execution(
            &request.code,
            request.workspace_root.as_deref(),
            request.notebook_dir.as_deref(),
            &request.remote_working_dir,
            remote_cwd.as_deref(),
            trusted_roots,
            &request.session_approved_roots,
            &request.approved_sensitive_paths,
            &request.approved_large_paths,
            existing_mappings,
            sync_manifest,
            prefs,
        )?;

        if !plan.ready_to_sync {
            let status_label = if plan.error_message.is_some() {
                "Path not found".to_string()
            } else {
                "Approval required".to_string()
            };
            sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
                session_key: request.session_key.clone(),
                cell_id: request.cell_id.clone(),
                phase: "error".to_string(),
                label: status_label.clone(),
                completed_files: 0,
                total_files: 0,
                message: plan.error_message.clone(),
            });
            return Ok((
                PreparedExecutionResult {
                    ready: false,
                    transformed_code: request.code.clone(),
                    original_code_preserved: true,
                    status_label,
                    references: plan.references,
                    uploaded_count: 0,
                    reused_count: plan.reused_count,
                    total_uploaded_bytes: 0,
                    needs_trust_roots: plan.needs_trust_roots,
                    needs_sensitive_paths: plan.needs_sensitive_paths,
                    needs_large_confirm: plan.needs_large_confirm,
                    warnings: plan.warnings,
                    error_message: plan.error_message,
                },
                Vec::new(),
            ));
        }

        let mut new_mappings: Vec<RemotePathMapping> = Vec::new();
        let mut uploaded_count = 0usize;
        let mut uploaded_bytes = 0u64;

        if !plan.upload_tasks.is_empty() {
            let total_files = plan.upload_tasks.len();
            let total_bytes: u64 = plan.upload_tasks.iter().map(|t| t.size_bytes).sum();
            let transfer_id = format!("autosync-{}", Uuid::new_v4());
            let mut created_dirs = HashSet::new();

            sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
                session_key: request.session_key.clone(),
                cell_id: request.cell_id.clone(),
                phase: "uploading".to_string(),
                label: if total_files == 1 {
                    "Uploading 1 file...".to_string()
                } else {
                    format!("Uploading {total_files} files...")
                },
                completed_files: 0,
                total_files,
                message: None,
            });

            for (idx, task) in plan.upload_tasks.iter().enumerate() {
                on_transfer_progress(RemoteTransferProgressEvent {
                    transfer_id: transfer_id.clone(),
                    direction: "upload".to_string(),
                    status: "running".to_string(),
                    current_file: Some(task.relative_key.clone()),
                    completed_files: idx,
                    total_files,
                    bytes_transferred: uploaded_bytes,
                    total_bytes,
                    message: Some("Transparent auto-sync".to_string()),
                });

                sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
                    session_key: request.session_key.clone(),
                    cell_id: request.cell_id.clone(),
                    phase: "uploading".to_string(),
                    label: format!("Uploading {}/{}...", idx + 1, total_files),
                    completed_files: idx,
                    total_files,
                    message: Some(task.relative_key.clone()),
                });

                let upload_res = upload_file_to_remote_contents(
                    &self.http,
                    &sess.endpoint.rest_base_url,
                    sess.endpoint.auth_token.as_deref(),
                    &task.local_file,
                    &task.remote_contents_path,
                    &mut created_dirs,
                )
                .await;

                if let Err(err) = upload_res {
                    let msg = format!(
                        "Remote execution was not started.\n\nSUTRA could not synchronize:\n{}\n(expected remote: {})\n\nReason: upload failed — {err}\n\nRetry synchronization or inspect connection details.",
                        task.local_file.display(),
                        task.remote_fs_path
                    );
                    on_transfer_progress(RemoteTransferProgressEvent {
                        transfer_id: transfer_id.clone(),
                        direction: "upload".to_string(),
                        status: "failed".to_string(),
                        current_file: Some(task.relative_key.clone()),
                        completed_files: idx,
                        total_files,
                        bytes_transferred: uploaded_bytes,
                        total_bytes,
                        message: Some(err.clone()),
                    });
                    for r in &mut plan.references {
                        if r.remote_contents_path == task.remote_contents_path {
                            r.status = PathReferenceStatus::Failed;
                            r.error = Some(err.clone());
                        }
                    }
                    sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
                        session_key: request.session_key.clone(),
                        cell_id: request.cell_id.clone(),
                        phase: "error".to_string(),
                        label: "Upload failed".to_string(),
                        completed_files: idx,
                        total_files,
                        message: Some(msg.clone()),
                    });
                    return Ok((
                        PreparedExecutionResult {
                            ready: false,
                            transformed_code: request.code.clone(),
                            original_code_preserved: true,
                            status_label: "Upload failed".to_string(),
                            references: plan.references,
                            uploaded_count,
                            reused_count: plan.reused_count,
                            total_uploaded_bytes: uploaded_bytes,
                            needs_trust_roots: Vec::new(),
                            needs_sensitive_paths: Vec::new(),
                            needs_large_confirm: Vec::new(),
                            warnings: plan.warnings,
                            error_message: Some(msg),
                        },
                        new_mappings,
                    ));
                }

                // Verify the uploaded remote path actually exists on Jupyter server
                let verified = verify_remote_file_exists(
                    &self.http,
                    &sess.endpoint.rest_base_url,
                    sess.endpoint.auth_token.as_deref(),
                    &task.remote_contents_path,
                )
                .await
                .unwrap_or(false);

                if !verified {
                    let msg = format!(
                        "Remote execution was not started.\n\nUploaded file could not be verified on remote server:\nLocal path: {}\nExpected remote path: {}\n\nVerify Kaggle session state and retry.",
                        task.local_file.display(),
                        task.remote_fs_path
                    );
                    for r in &mut plan.references {
                        if r.remote_contents_path == task.remote_contents_path {
                            r.status = PathReferenceStatus::Failed;
                            r.error = Some("Missing on remote server after upload.".to_string());
                        }
                    }
                    sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
                        session_key: request.session_key.clone(),
                        cell_id: request.cell_id.clone(),
                        phase: "error".to_string(),
                        label: "Upload failed".to_string(),
                        completed_files: idx,
                        total_files,
                        message: Some(msg.clone()),
                    });
                    return Ok((
                        PreparedExecutionResult {
                            ready: false,
                            transformed_code: request.code.clone(),
                            original_code_preserved: true,
                            status_label: "Upload failed".to_string(),
                            references: plan.references,
                            uploaded_count,
                            reused_count: plan.reused_count,
                            total_uploaded_bytes: uploaded_bytes,
                            needs_trust_roots: Vec::new(),
                            needs_sensitive_paths: Vec::new(),
                            needs_large_confirm: Vec::new(),
                            warnings: plan.warnings,
                            error_message: Some(msg),
                        },
                        new_mappings,
                    ));
                }

                uploaded_count += 1;
                uploaded_bytes += task.size_bytes;
                let now = now_unix_secs();
                let canon_local = canonicalize_clean(&task.local_file)
                    .unwrap_or_else(|_| task.local_file.clone())
                    .to_string_lossy()
                    .into_owned();
                new_mappings.push(RemotePathMapping {
                    profile_id: request.profile_id.clone(),
                    scope_key: request.scope_key.clone(),
                    local_path: canon_local.clone(),
                    remote_path: task.remote_fs_path.clone(),
                    kind: "file".to_string(),
                    sha256: task.sha256.clone(),
                    size_bytes: task.size_bytes,
                    last_synced_at: now,
                });
                for r in &mut plan.references {
                    if r.remote_contents_path == task.remote_contents_path {
                        r.status = PathReferenceStatus::Uploaded;
                        r.last_synced_at = Some(now);
                    }
                }
            }

            on_transfer_progress(RemoteTransferProgressEvent {
                transfer_id,
                direction: "upload".to_string(),
                status: "completed".to_string(),
                current_file: None,
                completed_files: total_files,
                total_files,
                bytes_transferred: uploaded_bytes,
                total_bytes,
                message: None,
            });
        }

        let transformed_code = rewrite_python_literals(&request.code, plan.literal_replacements);
        let status_label = if uploaded_count > 0 {
            "Sync complete".to_string()
        } else {
            "Files ready".to_string()
        };

        sink.emit_auto_sync_status(RemoteAutoSyncStatusEvent {
            session_key: request.session_key.clone(),
            cell_id: request.cell_id.clone(),
            phase: "ready".to_string(),
            label: status_label.clone(),
            completed_files: uploaded_count,
            total_files: uploaded_count,
            message: None,
        });

        Ok((
            PreparedExecutionResult {
                ready: true,
                transformed_code,
                original_code_preserved: true,
                status_label,
                references: plan.references,
                uploaded_count,
                reused_count: plan.reused_count,
                total_uploaded_bytes: uploaded_bytes,
                needs_trust_roots: Vec::new(),
                needs_sensitive_paths: Vec::new(),
                needs_large_confirm: Vec::new(),
                warnings: plan.warnings,
                error_message: None,
            },
            new_mappings,
        ))
    }

    pub async fn snapshot_remote_workspace_async(
        &self,
        profile_id: &str,
        remote_working_dir: &str,
    ) -> Result<Vec<RemoteArtifactSnapshotEntry>, String> {
        let sess = self.get_session(profile_id)?;
        let clean_wd = remote_working_dir.trim_matches('/').to_string();
        let mut roots = vec!["".to_string()];
        if !clean_wd.is_empty() {
            roots.push(clean_wd.clone());
        }
        if clean_wd.starts_with("working/") {
            roots.push("working".to_string());
        }
        Ok(snapshot_remote_directories(
            &self.http,
            &sess.endpoint.rest_base_url,
            sess.endpoint.auth_token.as_deref(),
            &roots,
        )
        .await)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn collect_new_remote_artifacts_async<F>(
        &self,
        profile_id: &str,
        remote_working_dir: &str,
        before_snapshot: &[RemoteArtifactSnapshotEntry],
        ignored_contents_paths: &[String],
        local_destination_dir: &str,
        conflict_policy: ConflictPolicy,
        max_auto_download_mb: u64,
        mut on_progress: F,
    ) -> Result<AutoArtifactRetrievalResult, String>
    where
        F: FnMut(RemoteTransferProgressEvent),
    {
        let sess = self.get_session(profile_id)?;
        let after = self
            .snapshot_remote_workspace_async(profile_id, remote_working_dir)
            .await?;
        let ignore_set: HashSet<String> = ignored_contents_paths
            .iter()
            .map(|s| s.trim_matches('/').to_string())
            .collect();
        let changed = detect_changed_artifacts(before_snapshot, &after, &ignore_set);
        if changed.is_empty() {
            return Ok(AutoArtifactRetrievalResult {
                detected_count: 0,
                downloaded: Vec::new(),
                failed: Vec::new(),
                pending_manual: Vec::new(),
                message: None,
            });
        }

        let limit_bytes = max_auto_download_mb.max(1) * 1024 * 1024;
        let mut auto_paths = Vec::new();
        let mut pending_manual = Vec::new();
        for item in &changed {
            if item.size.unwrap_or(0) <= limit_bytes {
                auto_paths.push(item.path.clone());
            } else {
                pending_manual.push(item.clone());
            }
        }

        if auto_paths.is_empty() {
            return Ok(AutoArtifactRetrievalResult {
                detected_count: changed.len(),
                downloaded: Vec::new(),
                failed: Vec::new(),
                pending_manual,
                message: Some(format!(
                    "{} generated remote artifact(s) exceed automatic retrieval threshold; download manually from Sync & Artifacts.",
                    changed.len()
                )),
            });
        }

        let transfer_id = format!("auto-dl-{}", Uuid::new_v4());
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let strip_prefix = remote_working_dir.trim_matches('/').to_string();
        let dl_req = ArtifactDownloadRequest {
            profile_id: profile_id.to_string(),
            remote_paths: auto_paths,
            local_destination_dir: local_destination_dir.to_string(),
            conflict_policy,
            preserve_structure: true,
            remote_base_strip: if strip_prefix.is_empty() {
                None
            } else {
                Some(strip_prefix)
            },
        };

        let dl_res = download_artifacts(
            &self.http,
            &sess.endpoint.rest_base_url,
            sess.endpoint.auth_token.as_deref(),
            &transfer_id,
            &dl_req,
            &cancel_flag,
            &mut on_progress,
        )
        .await?;

        Ok(AutoArtifactRetrievalResult {
            detected_count: changed.len(),
            downloaded: dl_res.items,
            failed: dl_res.failed,
            pending_manual,
            message: None,
        })
    }

    pub fn cancel_transfer(&self, transfer_id: &str) -> bool {
        if let Ok(guard) = self.transfer_cancels.lock() {
            if let Some(flag) = guard.get(transfer_id) {
                flag.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    /// Cleanly disconnects all local WebSocket client channels on SUTRA exit
    /// without destroying remote Kaggle sessions unexpectedly.
    pub fn shutdown_all(&self) {
        let profile_ids: Vec<String> = self
            .sessions
            .lock()
            .map(|guard| guard.keys().cloned().collect())
            .unwrap_or_default();

        if let Ok(cancels) = self.transfer_cancels.lock() {
            for flag in cancels.values() {
                flag.store(true, Ordering::Relaxed);
            }
        }

        for pid in profile_ids {
            if let Ok(mut guard) = self.sessions.lock() {
                if let Some(sess) = guard.remove(&pid) {
                    self.runtime.block_on(async {
                        let mut channels = sess.ws_channels.lock().await;
                        for (_k, mut ch) in channels.drain() {
                            if let Some(stop) = ch.disconnect_tx.take() {
                                let _ = stop.send(());
                            }
                        }
                    });
                }
            }
        }
    }
}

pub fn emit_transfer_progress(app: &AppHandle, event: RemoteTransferProgressEvent) {
    let _ = app.emit("remote://transfer-progress", event);
}

pub fn default_sync_config(
    scope_key: &str,
    profile_id: &str,
    remote_working_dir: &str,
) -> RemoteSyncConfig {
    RemoteSyncConfig {
        scope_key: scope_key.to_string(),
        profile_id: profile_id.to_string(),
        remote_working_dir: remote_working_dir.to_string(),
        selected_paths: Vec::new(),
        exclusions: default_exclusions_vec(),
        max_file_size_mb: 100,
        auto_sync_notebook: true,
        paused: false,
        allow_sensitive_paths: Vec::new(),
        last_synced_at: None,
        manifest: HashMap::new(),
    }
}

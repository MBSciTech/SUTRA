pub mod artifacts;
pub mod client;
pub mod credentials;
pub mod manager;
pub mod path_resolver;
pub mod path_transform;
pub mod protocol;
pub mod sync;
pub mod types;

#[cfg(test)]
mod integration_tests {
    use crate::notebook::remote::client::{RemoteEventSink, RemoteTestEvent};
    use crate::notebook::remote::manager::{default_sync_config, RemoteComputeManagerState};
    use crate::notebook::remote::types::{
        ArtifactDownloadRequest, ConflictPolicy, RemoteConnectRequest, RemoteProviderId,
    };
    use futures_util::{SinkExt, StreamExt};
    use std::fs;
    use std::net::SocketAddr;
    use std::sync::{mpsc, Arc};
    use std::time::{SystemTime, UNIX_EPOCH};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};
    use tokio::sync::Mutex as AsyncMutex;
    use tokio_tungstenite::tungstenite::handshake::server::{Request, Response};
    use tokio_tungstenite::tungstenite::Message;

    #[derive(Default)]
    struct MockJupyterServerState {
        files: std::collections::HashMap<String, (String, Vec<u8>)>,
        interrupted: bool,
        restarted: bool,
        kernel_deleted: bool,
        fail_uploads: bool,
        last_executed_code: Option<String>,
    }

    async fn read_http_request(stream: &mut TcpStream) -> (String, String, String, Vec<u8>) {
        let mut buf = Vec::new();
        let mut temp = [0u8; 4096];
        let mut header_end = None;
        while header_end.is_none() {
            let n = stream.read(&mut temp).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&temp[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
            }
        }
        let Some(hend) = header_end else {
            return (String::new(), String::new(), String::new(), vec![]);
        };
        let header_str = String::from_utf8_lossy(&buf[..hend]).to_string();
        let mut content_len = 0usize;
        for line in header_str.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("Content-Length") {
                    content_len = v.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = buf[hend..].to_vec();
        while body.len() < content_len {
            let n = stream.read(&mut temp).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            body.extend_from_slice(&temp[..n]);
        }
        body.truncate(content_len);

        let first_line = header_str.lines().next().unwrap_or("");
        let mut parts = first_line.split_whitespace();
        let method = parts.next().unwrap_or("").to_string();
        let target = parts.next().unwrap_or("").to_string();
        let path_only = target.split('?').next().unwrap_or("").to_string();
        (method, path_only, header_str, body)
    }

    async fn send_http_json(stream: &mut TcpStream, status: &str, json: serde_json::Value) {
        let body = json.to_string();
        let resp = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes()).await;
    }

    async fn send_http_bytes(stream: &mut TcpStream, status: &str, bytes: &[u8]) {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        let _ = stream.write_all(head.as_bytes()).await;
        let _ = stream.write_all(bytes).await;
    }

    fn spawn_mock_jupyter_server() -> (
        SocketAddr,
        Arc<AsyncMutex<MockJupyterServerState>>,
        tokio::runtime::Runtime,
    ) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("test server rt");
        let state = Arc::new(AsyncMutex::new(MockJupyterServerState::default()));

        let listener = rt
            .block_on(TcpListener::bind("127.0.0.1:0"))
            .expect("bind mock jupyter tcp");
        let addr = listener.local_addr().expect("local addr");
        let server_state = Arc::clone(&state);

        rt.spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let st = Arc::clone(&server_state);
                tokio::spawn(async move {
                    let mut peek_buf = [0u8; 2048];
                    let n = stream.peek(&mut peek_buf).await.unwrap_or(0);
                    let peek_str = String::from_utf8_lossy(&peek_buf[..n]);
                    if peek_str.contains("Upgrade: websocket") || peek_str.contains("Upgrade: WebSocket") {
                        let Ok(ws_stream) = tokio_tungstenite::accept_hdr_async(
                            stream,
                            |_req: &Request, resp: Response| Ok(resp),
                        )
                        .await
                        else {
                            return;
                        };
                        let (mut write, mut read) = ws_stream.split();
                        let mut exec_counter = 0i64;
                        while let Some(Ok(Message::Text(txt))) = read.next().await {
                            let Ok(val) = serde_json::from_str::<serde_json::Value>(&txt) else {
                                continue;
                            };
                            let msg_id = val["header"]["msg_id"].as_str().unwrap_or("").to_string();
                            let code = val["content"]["code"].as_str().unwrap_or("");
                            let silent = val["content"]["silent"].as_bool().unwrap_or(false);
                            let store_history = val["content"]["store_history"].as_bool().unwrap_or(true);
                            if !code.contains("__SUTRA_RUNTIME_INFO__") {
                                st.lock().await.last_executed_code = Some(code.to_string());
                            }
                            if !silent && store_history {
                                exec_counter += 1;
                            }

                            let busy = serde_json::json!({
                                "header": { "msg_id": "b1", "session": "s", "username": "k", "date": "", "msg_type": "status", "version": "5.3" },
                                "parent_header": { "msg_id": msg_id },
                                "metadata": {},
                                "content": { "execution_state": "busy" },
                                "channel": "iopub"
                            });
                            let _ = write.send(Message::Text(busy.to_string().into())).await;

                            if code.contains("__SUTRA_RUNTIME_INFO__") {
                                let probe_json = serde_json::json!({
                                    "python_version": "3.10.12",
                                    "python_executable": "/opt/conda/bin/python",
                                    "platform": "Linux 6.6 (x86_64)",
                                    "cwd": "/kaggle/working",
                                    "gpu_available": true,
                                    "gpu_count": 1,
                                    "gpus": [{"index": 0, "name": "Tesla T4", "total_memory_mb": 15102, "free_memory_mb": 14900}],
                                    "cuda_available": true,
                                    "cuda_version": "12.1",
                                    "torch_version": "2.3.0",
                                    "system_memory_total_mb": 30000,
                                    "system_memory_available_mb": 26000,
                                    "read_only_inputs": ["input/demo-dataset"]
                                });
                                let stream_msg = serde_json::json!({
                                    "header": { "msg_id": "p1", "session": "s", "username": "k", "date": "", "msg_type": "stream", "version": "5.3" },
                                    "parent_header": { "msg_id": msg_id },
                                    "metadata": {},
                                    "content": { "name": "stdout", "text": format!("__SUTRA_RUNTIME_INFO__{probe_json}\n") },
                                    "channel": "iopub"
                                });
                                let _ = write.send(Message::Text(stream_msg.to_string().into())).await;
                            } else {
                                let stream_msg = serde_json::json!({
                                    "header": { "msg_id": "o1", "session": "s", "username": "k", "date": "", "msg_type": "stream", "version": "5.3" },
                                    "parent_header": { "msg_id": msg_id },
                                    "metadata": {},
                                    "content": { "name": "stdout", "text": "REMOTE_EXEC_OK_42\n" },
                                    "channel": "iopub"
                                });
                                let _ = write.send(Message::Text(stream_msg.to_string().into())).await;
                            }

                            let reply = serde_json::json!({
                                "header": { "msg_id": "r1", "session": "s", "username": "k", "date": "", "msg_type": "execute_reply", "version": "5.3" },
                                "parent_header": { "msg_id": msg_id },
                                "metadata": {},
                                "content": { "status": "ok", "execution_count": exec_counter },
                                "channel": "shell"
                            });
                            let _ = write.send(Message::Text(reply.to_string().into())).await;

                            let idle = serde_json::json!({
                                "header": { "msg_id": "i1", "session": "s", "username": "k", "date": "", "msg_type": "status", "version": "5.3" },
                                "parent_header": { "msg_id": msg_id },
                                "metadata": {},
                                "content": { "execution_state": "idle" },
                                "channel": "iopub"
                            });
                            let _ = write.send(Message::Text(idle.to_string().into())).await;
                        }
                        return;
                    }

                    let (method, path, _headers, body) = read_http_request(&mut stream).await;
                    let prefix = "/k/1234/secretjwt/proxy";
                    let rel = path.strip_prefix(prefix).unwrap_or(&path);

                    if method == "GET" && rel == "/api" {
                        send_http_json(&mut stream, "200 OK", serde_json::json!({ "version": "2.14.0" })).await;
                    } else if method == "GET" && rel == "/api/kernelspecs" {
                        send_http_json(&mut stream, "200 OK", serde_json::json!({
                            "default": "python3",
                            "kernelspecs": {
                                "python3": { "name": "python3", "spec": { "display_name": "Python 3 (Kaggle Mock)", "language": "python" } }
                            }
                        })).await;
                    } else if method == "GET" && rel == "/api/kernels" {
                        send_http_json(&mut stream, "200 OK", serde_json::json!([])).await;
                    } else if method == "POST" && rel == "/api/kernels" {
                        send_http_json(&mut stream, "201 Created", serde_json::json!({ "id": "kern-99", "name": "python3" })).await;
                    } else if method == "POST" && rel == "/api/kernels/kern-99/interrupt" {
                        st.lock().await.interrupted = true;
                        send_http_json(&mut stream, "204 No Content", serde_json::json!({})).await;
                    } else if method == "POST" && rel == "/api/kernels/kern-99/restart" {
                        st.lock().await.restarted = true;
                        send_http_json(&mut stream, "200 OK", serde_json::json!({ "id": "kern-99", "name": "python3" })).await;
                    } else if method == "DELETE" && rel == "/api/kernels/kern-99" {
                        st.lock().await.kernel_deleted = true;
                        send_http_json(&mut stream, "204 No Content", serde_json::json!({})).await;
                    } else if let Some(frel) = rel.strip_prefix("/files/") {
                        let guard = st.lock().await;
                        if let Some((_kind, bytes)) = guard.files.get(frel) {
                            send_http_bytes(&mut stream, "200 OK", bytes).await;
                        } else {
                            send_http_json(&mut stream, "404 Not Found", serde_json::json!({})).await;
                        }
                    } else if rel == "/api/contents" && method == "GET" {
                        let guard = st.lock().await;
                        let mut content: Vec<serde_json::Value> = vec![
                            serde_json::json!({ "name": "working", "path": "working", "type": "directory", "writable": true }),
                            serde_json::json!({ "name": "input", "path": "input", "type": "directory", "writable": false }),
                        ];
                        for (k, (kind, bytes)) in &guard.files {
                            if !k.contains('/') {
                                content.push(serde_json::json!({
                                    "name": k, "path": k, "type": kind, "size": bytes.len(), "writable": true
                                }));
                            }
                        }
                        send_http_json(&mut stream, "200 OK", serde_json::json!({ "name": "", "path": "", "type": "directory", "content": content })).await;
                    } else if let Some(crel) = rel.strip_prefix("/api/contents/") {
                        if method == "PUT" {
                            if st.lock().await.fail_uploads {
                                send_http_json(&mut stream, "500 Internal Server Error", serde_json::json!({ "message": "Simulated upload failure" })).await;
                                return;
                            }
                            let val: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
                            let kind = val["type"].as_str().unwrap_or("file").to_string();
                            let bytes = if kind == "directory" {
                                vec![]
                            } else {
                                use base64::Engine;
                                base64::engine::general_purpose::STANDARD
                                    .decode(val["content"].as_str().unwrap_or(""))
                                    .unwrap_or_default()
                            };
                            st.lock().await.files.insert(crel.to_string(), (kind, bytes));
                            send_http_json(&mut stream, "201 Created", serde_json::json!({ "name": crel, "path": crel })).await;
                        } else if method == "GET" {
                            let guard = st.lock().await;
                            let dir_prefix = format!("{crel}/");
                            let immediate_children: Vec<serde_json::Value> = guard
                                .files
                                .iter()
                                .filter_map(|(k, (kind, bytes))| {
                                    let rest = k.strip_prefix(&dir_prefix)?;
                                    if rest.is_empty() || rest.contains('/') {
                                        return None;
                                    }
                                    Some(serde_json::json!({
                                        "name": rest, "path": k, "type": kind, "size": bytes.len(), "writable": true
                                    }))
                                })
                                .collect();
                            if crel == "input" {
                                send_http_json(&mut stream, "200 OK", serde_json::json!({
                                    "name": "input", "path": "input", "type": "directory",
                                    "content": [{ "name": "demo-dataset", "path": "input/demo-dataset", "type": "directory", "writable": false }]
                                })).await;
                            } else if let Some((kind, bytes)) = guard.files.get(crel) {
                                if kind == "directory" {
                                    send_http_json(&mut stream, "200 OK", serde_json::json!({
                                        "name": crel.rsplit('/').next().unwrap_or(crel),
                                        "path": crel,
                                        "type": "directory",
                                        "writable": true,
                                        "content": immediate_children
                                    })).await;
                                } else {
                                    send_http_json(&mut stream, "200 OK", serde_json::json!({
                                        "name": crel.rsplit('/').next().unwrap_or(crel),
                                        "path": crel,
                                        "type": kind,
                                        "size": bytes.len(),
                                        "writable": true
                                    })).await;
                                }
                            } else if !immediate_children.is_empty() || crel == "working" {
                                send_http_json(&mut stream, "200 OK", serde_json::json!({
                                    "name": crel, "path": crel, "type": "directory", "content": immediate_children
                                })).await;
                            } else {
                                send_http_json(&mut stream, "404 Not Found", serde_json::json!({})).await;
                            }
                        }
                    } else {
                        send_http_json(&mut stream, "404 Not Found", serde_json::json!({})).await;
                    }
                });
            }
        });

        (addr, state, rt)
    }

    #[test]
    fn full_remote_jupyter_protocol_roundtrip_against_mock_server() {
        let (addr, server_state, _srv_rt) = spawn_mock_jupyter_server();
        let manager = RemoteComputeManagerState::new();
        let (tx, rx) = mpsc::channel();
        let sink = RemoteEventSink::TestChannel(tx);

        let url = format!("http://{addr}/k/1234/secretjwt/proxy");
        let (pid, rt_info, test_res, _) = manager
            .block_on(manager.connect_profile_async(
                sink.clone(),
                &RemoteConnectRequest {
                    profile_id: Some("kaggle:mock".to_string()),
                    provider_id: RemoteProviderId::Kaggle,
                    profile_name: "Mock Kaggle".to_string(),
                    connection_url: Some(url),
                    auth_token: Some("tok_mock".to_string()),
                    remote_working_dir: None,
                    use_saved_credentials: false,
                },
            ))
            .expect("connect mock kaggle server");

        assert!(test_res.reachable);
        assert_eq!(rt_info.remote_working_dir, "working/sutra-project");
        assert_eq!(rt_info.read_only_inputs, vec!["input/demo-dataset"]);

        // Start kernel & verify GPU inspection populated
        let updated_rt = manager
            .block_on(manager.start_remote_kernel_async(
                sink.clone(),
                &pid,
                "nb-sess-1",
                Some("python3"),
                None,
            ))
            .expect("start remote kernel");
        assert!(updated_rt.gpu_available);
        assert_eq!(updated_rt.gpus[0].name, "Tesla T4");
        assert_eq!(updated_rt.python_version.as_deref(), Some("3.10.12"));

        // Execute cell & verify stream + execute_reply
        manager
            .block_on(manager.execute_remote_cell_async(
                &pid,
                "nb-sess-1",
                "req-1",
                "cell-1",
                "print(6*7)",
            ))
            .expect("execute cell");

        let mut saw_stream = false;
        let mut saw_reply = false;
        let mut saw_idle = false;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline && (!saw_stream || !saw_reply) {
            if let Ok(event) = rx.recv_timeout(std::time::Duration::from_millis(250)) {
                match event {
                    RemoteTestEvent::Execution(ev) => {
                        if ev.kind == "output" {
                            if let Some(out) = ev.output {
                                if out["text"]
                                    .as_str()
                                    .unwrap_or("")
                                    .contains("REMOTE_EXEC_OK_42")
                                {
                                    saw_stream = true;
                                }
                            }
                        } else if ev.kind == "execute_reply" && ev.status.as_deref() == Some("ok") {
                            saw_reply = true;
                        }
                    }
                    RemoteTestEvent::KernelStatus(st) => {
                        if st.status == "idle" {
                            saw_idle = true;
                        }
                    }
                    RemoteTestEvent::Connection(conn) => {
                        assert_eq!(conn.profile_id, pid);
                    }
                    RemoteTestEvent::AutoSyncStatus(_) => {}
                }
            }
        }
        assert!(saw_stream && saw_reply && saw_idle);

        // Sync local file -> mock server -> verify uploaded, then download as artifact
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let ws = std::env::temp_dir().join(format!("sutra-remote-e2e-{nanos}"));
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::write(ws.join("src/helper.py"), b"VALUE = 99\n").unwrap();

        let mut cfg = default_sync_config(&ws.to_string_lossy(), &pid, "working/sutra-project");
        cfg.selected_paths = vec!["src".to_string()];
        let (sync_res, _manifest) = manager
            .block_on(manager.run_sync_async(&pid, &ws.to_string_lossy(), &cfg, "tx-up-1", |_| {}))
            .expect("run sync");
        assert_eq!(sync_res.uploaded_files, vec!["src/helper.py"]);

        // Seed remote artifact and download cleanly with conflict KeepBoth
        manager.block_on(async {
            server_state.lock().await.files.insert(
                "working/model.pt".to_string(),
                ("file".to_string(), b"PT_WEIGHTS".to_vec()),
            );
        });
        let dl_dest = ws.join("outputs");
        fs::create_dir_all(&dl_dest).unwrap();
        fs::write(dl_dest.join("model.pt"), b"EXISTING").unwrap();

        let dl_res = manager
            .block_on(manager.download_remote_artifacts_async(
                &pid,
                &ArtifactDownloadRequest {
                    profile_id: pid.clone(),
                    remote_paths: vec!["working/model.pt".to_string()],
                    local_destination_dir: dl_dest.to_string_lossy().into_owned(),
                    conflict_policy: ConflictPolicy::KeepBoth,
                    preserve_structure: false,
                    remote_base_strip: None,
                },
                "tx-dl-1",
                |_| {},
            ))
            .expect("download artifact");
        assert_eq!(dl_res.items.len(), 1);
        assert_eq!(dl_res.items[0].resolution, "kept-both");
        assert_eq!(
            fs::read(dl_dest.join("model (1).pt")).unwrap(),
            b"PT_WEIGHTS"
        );

        // Interrupt, restart, and shutdown
        manager
            .block_on(manager.interrupt_remote_kernel_async(&pid, "nb-sess-1"))
            .expect("interrupt");
        manager
            .block_on(manager.restart_remote_kernel_async(sink.clone(), &pid, "nb-sess-1"))
            .expect("restart");
        manager
            .block_on(manager.shutdown_remote_kernel_async(&sink, &pid, "nb-sess-1"))
            .expect("shutdown");

        manager.block_on(async {
            let st = server_state.lock().await;
            assert!(st.interrupted);
            assert!(st.restarted);
            assert!(st.kernel_deleted);
        });

        let _ = fs::remove_dir_all(ws);
    }

    #[test]
    fn transparent_rdd_acceptance_roundtrip_and_auto_artifact_retrieval() {
        use crate::filesystem::path_guard::canonicalize_clean;
        use crate::notebook::remote::sync::default_exclusions_vec;
        use crate::notebook::remote::types::{
            PreparedExecutionRequest, RemoteAutoSyncPreferences, TrustedLocalRoot,
        };
        use std::collections::HashMap;

        let (addr, server_state, _srv_rt) = spawn_mock_jupyter_server();
        let manager = RemoteComputeManagerState::new();
        let (tx, rx) = mpsc::channel();
        let sink = RemoteEventSink::TestChannel(tx);
        let url = format!("http://{addr}/k/1234/secretjwt/proxy");

        let (pid, _rt, _test, _saved) = manager
            .block_on(manager.connect_profile_async(
                sink.clone(),
                &RemoteConnectRequest {
                    profile_id: Some("kaggle:rdd".to_string()),
                    provider_id: RemoteProviderId::Kaggle,
                    profile_name: "Kaggle RDD Acceptance".to_string(),
                    connection_url: Some(url),
                    auth_token: None,
                    remote_working_dir: Some("working/sutra-project".to_string()),
                    use_saved_credentials: false,
                },
            ))
            .expect("connect");

        manager
            .block_on(manager.start_remote_kernel_async(
                sink.clone(),
                &pid,
                "nb-rdd",
                Some("python3"),
                None,
            ))
            .expect("start kernel");

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("sutra-rdd-e2e-{nanos}"));
        let ws = base.join("ws");
        let rdd = base.join("RDD");
        fs::create_dir_all(&ws).unwrap();
        fs::create_dir_all(rdd.join("models/potholes")).unwrap();
        fs::create_dir_all(rdd.join("inputs/WithGPX/road_73")).unwrap();

        let pt_file = rdd.join("models/potholes/pothole_detection_v1.pt");
        let mp4_file = rdd.join("inputs/WithGPX/road_73/road_footage_73.mp4");
        fs::write(&pt_file, b"YOLO_WEIGHTS_V1").unwrap();
        fs::write(&mp4_file, b"ROAD_VIDEO_DATA").unwrap();

        let original_code = format!(
            "from ultralytics import YOLO\n\nmodel = YOLO(\n    r\"{}\"\n)\n\nresults = model.predict(\n    r\"{}\",\n    conf=0.25\n)\n",
            pt_file.display(),
            mp4_file.display(),
        );

        let prefs = RemoteAutoSyncPreferences {
            auto_sync_enabled: true,
            large_file_confirm_mb: 250,
            exclusions: default_exclusions_vec(),
            auto_retrieve_outputs: true,
            output_destination_dir: None,
            conflict_policy: ConflictPolicy::KeepBoth,
        };

        let req = PreparedExecutionRequest {
            profile_id: pid.clone(),
            session_key: "nb-rdd".to_string(),
            cell_id: "cell-1".to_string(),
            scope_key: ws.to_string_lossy().into_owned(),
            workspace_root: Some(ws.to_string_lossy().into_owned()),
            notebook_dir: Some(ws.to_string_lossy().into_owned()),
            remote_working_dir: "working/sutra-project".to_string(),
            code: original_code.clone(),
            session_approved_roots: vec![],
            approved_sensitive_paths: vec![],
            approved_large_paths: vec![],
        };

        // Step 1: Without trusting RDD -> prompts approval, does not upload anything
        let (untrusted_res, _) = manager
            .block_on(manager.prepare_and_sync_cell_async(
                &sink,
                &req,
                &[],
                &[],
                &HashMap::new(),
                &prefs,
                |_| {},
            ))
            .expect("untrusted prep");
        assert!(!untrusted_res.ready);
        assert_eq!(untrusted_res.needs_trust_roots.len(), 1);
        assert_eq!(untrusted_res.transformed_code, original_code);

        // Step 2: Trust RDD -> first run uploads both files & transforms temporary execution code
        let rdd_canon = canonicalize_clean(&rdd)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let trusted = vec![TrustedLocalRoot {
            id: "trust-rdd".to_string(),
            root_path: rdd_canon,
            label: "RDD".to_string(),
            remote_subdir: "RDD".to_string(),
            added_at: 1765000000,
        }];

        let (prep1, mappings1) = manager
            .block_on(manager.prepare_and_sync_cell_async(
                &sink,
                &req,
                &trusted,
                &[],
                &HashMap::new(),
                &prefs,
                |_| {},
            ))
            .expect("first trusted prep");
        assert!(prep1.ready);
        assert_eq!(prep1.uploaded_count, 2);
        assert!(prep1
            .transformed_code
            .contains("/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt"));
        assert!(prep1.transformed_code.contains(
            "/kaggle/working/sutra-project/RDD/inputs/WithGPX/road_73/road_footage_73.mp4"
        ));
        assert!(original_code.contains("pothole_detection_v1.pt"));

        // Execute prepared remote code on mock kernel
        let before_snap = manager
            .block_on(manager.snapshot_remote_workspace_async(&pid, "working/sutra-project"))
            .expect("before snap");
        manager
            .block_on(manager.execute_remote_cell_async(
                &pid,
                "nb-rdd",
                "req-rdd-1",
                "cell-1",
                &prep1.transformed_code,
            ))
            .expect("exec remote");

        // Simulate remote prediction output generated inside working/sutra-project/outputs
        manager.block_on(async {
            let mut st = server_state.lock().await;
            st.files.insert(
                "working/sutra-project/runs".to_string(),
                ("directory".to_string(), vec![]),
            );
            st.files.insert(
                "working/sutra-project/runs/pred_road_73.mp4".to_string(),
                ("file".to_string(), b"PREDICTED_VIDEO".to_vec()),
            );
        });

        let ignored: Vec<String> = prep1
            .references
            .iter()
            .map(|r| r.remote_contents_path.clone())
            .collect();
        let ws_out = ws.join("outputs");
        let retrieved = manager
            .block_on(manager.collect_new_remote_artifacts_async(
                &pid,
                "working/sutra-project",
                &before_snap,
                &ignored,
                &ws_out.to_string_lossy(),
                ConflictPolicy::KeepBoth,
                250,
                |_| {},
            ))
            .expect("collect artifacts");
        assert_eq!(retrieved.downloaded.len(), 1);
        assert_eq!(
            fs::read(ws_out.join("runs/pred_road_73.mp4")).unwrap(),
            b"PREDICTED_VIDEO"
        );

        // Step 3: Repeat without modification -> 0 re-uploads!
        let (prep2, _) = manager
            .block_on(manager.prepare_and_sync_cell_async(
                &sink,
                &req,
                &trusted,
                &mappings1,
                &HashMap::new(),
                &prefs,
                |_| {},
            ))
            .expect("second trusted prep");
        assert!(prep2.ready);
        assert_eq!(prep2.uploaded_count, 0);
        assert_eq!(prep2.reused_count, 2);

        // Step 4: Modify model weights -> re-uploads ONLY modified model!
        fs::write(&pt_file, b"YOLO_WEIGHTS_V2_UPDATED").unwrap();
        let (prep3, _) = manager
            .block_on(manager.prepare_and_sync_cell_async(
                &sink,
                &req,
                &trusted,
                &mappings1,
                &HashMap::new(),
                &prefs,
                |_| {},
            ))
            .expect("third trusted prep");
        assert!(prep3.ready);
        assert_eq!(prep3.uploaded_count, 1);
        assert_eq!(prep3.reused_count, 1);

        // Step 5: Simulate upload failure -> returns actionable error and ready=false
        fs::write(&mp4_file, b"MODIFIED_VIDEO_FOR_FAIL_TEST").unwrap();
        manager.block_on(async {
            server_state.lock().await.fail_uploads = true;
        });
        let (prep_fail, _) = manager
            .block_on(manager.prepare_and_sync_cell_async(
                &sink,
                &req,
                &trusted,
                &mappings1,
                &HashMap::new(),
                &prefs,
                |_| {},
            ))
            .expect("fail upload prep");
        assert!(!prep_fail.ready);
        assert_eq!(prep_fail.status_label, "Upload failed");
        assert!(prep_fail
            .error_message
            .as_deref()
            .unwrap_or("")
            .contains("Remote execution was not started"));

        let mut saw_sync_phase_label = false;
        while let Ok(ev) = rx.try_recv() {
            if let RemoteTestEvent::AutoSyncStatus(st) = ev {
                if !st.label.is_empty() && st.session_key == "nb-rdd" {
                    saw_sync_phase_label = true;
                }
            }
        }
        assert!(saw_sync_phase_label);

        let _ = fs::remove_dir_all(base);
    }
}

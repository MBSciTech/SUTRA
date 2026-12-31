use crate::ai::credentials::redact_sensitive_text;
use crate::ai::gemini::errors::{
    map_http_status_error, map_transport_error, GeminiApiError, GeminiErrorKind,
};
use crate::ai::gemini::stream::{parse_non_streaming_interaction, GeminiSseAccumulator};
use crate::ai::gemini::types::{
    CreateInteractionRequest, GeminiFunctionResultBlock, GeminiGenerationConfig,
    GeminiInteractionInput, GeminiToolDeclaration,
};
use crate::ai::provider::{
    AiModelProvider, ProviderFuture, ProviderStreamDelta, ProviderTurnInput, ProviderTurnRequest,
    ProviderTurnResponse,
};
use crate::ai::types::DEFAULT_GEMINI_INTERACTIONS_ENDPOINT;
use futures_util::StreamExt;
use reqwest::Client;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
pub struct GeminiInteractionsClient {
    http: Client,
    endpoint_url: String,
}

impl Default for GeminiInteractionsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl GeminiInteractionsClient {
    pub fn new() -> Self {
        Self::with_endpoint(DEFAULT_GEMINI_INTERACTIONS_ENDPOINT)
    }

    pub fn with_endpoint(endpoint_url: impl Into<String>) -> Self {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(180))
            .build()
            .expect("build Gemini HTTP client");
        Self {
            http,
            endpoint_url: endpoint_url.into(),
        }
    }

    fn build_payload(req: &ProviderTurnRequest, stream: bool) -> CreateInteractionRequest {
        let input = match &req.input {
            ProviderTurnInput::Text(text) => GeminiInteractionInput::Text(text.clone()),
            ProviderTurnInput::FunctionResults(results) => GeminiInteractionInput::Blocks(
                results
                    .iter()
                    .map(|r| GeminiFunctionResultBlock {
                        kind: "function_result".to_string(),
                        call_id: r.call_id.clone(),
                        name: r.name.clone(),
                        result: r.result.clone(),
                        is_error: if r.is_error { Some(true) } else { None },
                    })
                    .collect(),
            ),
        };

        let tools = if req.tools.is_empty() {
            None
        } else {
            Some(
                req.tools
                    .iter()
                    .map(|t| GeminiToolDeclaration {
                        kind: "function".to_string(),
                        name: t.name.clone(),
                        description: t.description.clone(),
                        parameters: t.parameters_schema.clone(),
                    })
                    .collect(),
            )
        };

        CreateInteractionRequest {
            model: req.model.clone(),
            input,
            previous_interaction_id: req.previous_interaction_id.clone(),
            system_instruction: if req.system_instruction.trim().is_empty() {
                None
            } else {
                Some(req.system_instruction.clone())
            },
            tools,
            generation_config: Some(GeminiGenerationConfig {
                thinking_level: req.thinking_level.as_str().to_string(),
                thinking_summaries: Some("auto".to_string()),
            }),
            stream,
        }
    }

    async fn send_streaming_attempt(
        &self,
        api_key: &str,
        payload: &CreateInteractionRequest,
        timeout_secs: u64,
        cancel_flag: &AtomicBool,
        on_delta: &(dyn Fn(ProviderStreamDelta) + Send + Sync),
    ) -> Result<ProviderTurnResponse, GeminiApiError> {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(GeminiApiError {
                kind: GeminiErrorKind::BadRequest,
                retry_after_secs: None,
                message: "Request cancelled by user.".to_string(),
            });
        }

        let resp = self
            .http
            .post(&self.endpoint_url)
            .header("x-goog-api-key", api_key)
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream")
            .timeout(Duration::from_secs(timeout_secs.max(15)))
            .json(payload)
            .send()
            .await
            .map_err(|err| map_transport_error(&err, Some(api_key)))?;

        let status = resp.status();
        let retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .map(|secs| secs.clamp(1, 20));

        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(map_http_status_error(
                status,
                &body,
                retry_after,
                Some(api_key),
            ));
        }

        let is_json_fallback = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .map(|ct| ct.to_ascii_lowercase().contains("application/json"))
            .unwrap_or(false);

        if is_json_fallback {
            let body_text = resp
                .text()
                .await
                .map_err(|err| map_transport_error(&err, Some(api_key)))?;
            let val: serde_json::Value =
                serde_json::from_str(&body_text).map_err(|err| GeminiApiError {
                    kind: GeminiErrorKind::InvalidStream,
                    retry_after_secs: None,
                    message: redact_sensitive_text(
                        &format!("Malformed JSON response from AI API: {err}"),
                        Some(api_key),
                    ),
                })?;
            let parsed = parse_non_streaming_interaction(&val).map_err(|msg| GeminiApiError {
                kind: GeminiErrorKind::InvalidStream,
                retry_after_secs: None,
                message: redact_sensitive_text(&msg, Some(api_key)),
            })?;
            if let Some(ref th) = parsed.thinking_summary {
                on_delta(ProviderStreamDelta::Thought(th.clone()));
            }
            if !parsed.text.is_empty() {
                on_delta(ProviderStreamDelta::Text(parsed.text.clone()));
            }
            return Ok(parsed);
        }

        let mut acc = GeminiSseAccumulator::new();
        let mut bytes_stream = resp.bytes_stream();
        let mut utf8_leftover: Vec<u8> = Vec::new();

        while let Some(chunk_res) = bytes_stream.next().await {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(GeminiApiError {
                    kind: GeminiErrorKind::BadRequest,
                    retry_after_secs: None,
                    message: "Generation stopped by user.".to_string(),
                });
            }
            let chunk = chunk_res.map_err(|err| map_transport_error(&err, Some(api_key)))?;
            utf8_leftover.extend_from_slice(&chunk);

            let valid_up_to = match std::str::from_utf8(&utf8_leftover) {
                Ok(_) => utf8_leftover.len(),
                Err(e) => e.valid_up_to(),
            };
            if valid_up_to > 0 {
                let valid_str = String::from_utf8_lossy(&utf8_leftover[..valid_up_to]).into_owned();
                utf8_leftover.drain(..valid_up_to);
                acc.push_chunk(&valid_str, on_delta);
            }
        }
        if !utf8_leftover.is_empty() {
            let tail = String::from_utf8_lossy(&utf8_leftover).into_owned();
            acc.push_chunk(&tail, on_delta);
        }
        acc.flush(on_delta);
        acc.finalize().map_err(|msg| GeminiApiError {
            kind: GeminiErrorKind::InvalidStream,
            retry_after_secs: None,
            message: redact_sensitive_text(&msg, Some(api_key)),
        })
    }
}

impl AiModelProvider for GeminiInteractionsClient {
    fn provider_id(&self) -> &'static str {
        "gemini-interactions"
    }

    fn execute_turn_streaming<'a>(
        &'a self,
        api_key: &'a str,
        req: ProviderTurnRequest,
        cancel_flag: Arc<AtomicBool>,
        on_delta: Arc<dyn Fn(ProviderStreamDelta) + Send + Sync + 'a>,
    ) -> ProviderFuture<'a, ProviderTurnResponse> {
        Box::pin(async move {
            let payload = Self::build_payload(&req, true);
            let max_attempts = req.max_retries.min(4) + 1;

            for attempt in 0..max_attempts {
                if cancel_flag.load(Ordering::Relaxed) {
                    return Err("Generation stopped by user.".to_string());
                }

                match self
                    .send_streaming_attempt(
                        api_key,
                        &payload,
                        req.request_timeout_secs,
                        &cancel_flag,
                        on_delta.as_ref(),
                    )
                    .await
                {
                    Ok(resp) => return Ok(resp),
                    Err(err) => {
                        let is_last = attempt + 1 >= max_attempts;
                        if !err.is_retryable() || is_last || cancel_flag.load(Ordering::Relaxed) {
                            return Err(err.message);
                        }
                        let backoff_secs = err
                            .retry_after_secs
                            .unwrap_or_else(|| (1u64 << attempt).min(8));
                        for _ in 0..(backoff_secs * 10) {
                            if cancel_flag.load(Ordering::Relaxed) {
                                return Err("Generation stopped by user.".to_string());
                            }
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                    }
                }
            }
            Err("AI request exceeded retry budget.".to_string())
        })
    }

    fn test_connection<'a>(
        &'a self,
        api_key: &'a str,
        model: &'a str,
    ) -> ProviderFuture<'a, (Option<String>, String)> {
        Box::pin(async move {
            let payload = CreateInteractionRequest {
                model: model.to_string(),
                input: GeminiInteractionInput::Text("Reply strictly with: SUTRA_OK".to_string()),
                previous_interaction_id: None,
                system_instruction: Some("Respond concisely with SUTRA_OK.".to_string()),
                tools: None,
                generation_config: Some(GeminiGenerationConfig {
                    thinking_level: "low".to_string(),
                    thinking_summaries: None,
                }),
                stream: false,
            };

            let resp = self
                .http
                .post(&self.endpoint_url)
                .header("x-goog-api-key", api_key)
                .header("Content-Type", "application/json")
                .timeout(Duration::from_secs(20))
                .json(&payload)
                .send()
                .await
                .map_err(|err| map_transport_error(&err, Some(api_key)).message)?;

            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            if !status.is_success() {
                return Err(map_http_status_error(status, &body, None, Some(api_key)).message);
            }
            let val: serde_json::Value = serde_json::from_str(&body).map_err(|err| {
                redact_sensitive_text(
                    &format!("Invalid JSON response from AI API: {err}"),
                    Some(api_key),
                )
            })?;
            let parsed = parse_non_streaming_interaction(&val)?;
            Ok((
                parsed.interaction_id,
                "Verified live connection to SUTRA AI.".to_string(),
            ))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::types::ThinkingLevel;
    use std::sync::Mutex;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn spawn_mock_http_server(
        responses: Vec<(&'static str, String)>,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let captured = Arc::new(Mutex::new(Vec::new()));
        let captured_clone = Arc::clone(&captured);
        let queue = Arc::new(Mutex::new(responses.into_iter().collect::<Vec<_>>()));
        let queue_clone = Arc::clone(&queue);

        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let mut content_length = None;
                let mut header_end = None;

                loop {
                    let n = stream.read(&mut chunk).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if header_end.is_none() {
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            let head_str = String::from_utf8_lossy(&buf[..pos + 4]);
                            for line in head_str.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_length = v.trim().parse::<usize>().ok();
                                    }
                                }
                            }
                        }
                    }
                    if let (Some(he), Some(cl)) = (header_end, content_length) {
                        if buf.len() >= he + cl {
                            break;
                        }
                    } else if header_end.is_some() && content_length.is_none() {
                        break;
                    }
                }

                let raw_req = String::from_utf8_lossy(&buf).into_owned();
                captured_clone.lock().unwrap().push(raw_req);

                let next = {
                    let mut q = queue_clone.lock().unwrap();
                    if q.is_empty() {
                        break;
                    }
                    q.remove(0)
                };
                let _ = stream.write_all(next.1.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
        });

        (format!("http://{addr}/v1beta/interactions"), captured)
    }

    #[tokio::test]
    async fn test_connection_verifies_header_model_and_parses_response() {
        let body = serde_json::json!({
            "id": "int-conn-1",
            "status": "completed",
            "outputs": [{"type": "text", "text": "SUTRA_OK"}],
            "usage": {"total_input_tokens": 5, "total_output_tokens": 2}
        })
        .to_string();
        let http_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let (url, captured) = spawn_mock_http_server(vec![("conn", http_resp)]).await;
        let client = GeminiInteractionsClient::with_endpoint(url);
        let (iid, msg) = client
            .test_connection("test-secret-key-1234", "gemini-4-neon")
            .await
            .expect("connection should succeed");

        assert_eq!(iid.as_deref(), Some("int-conn-1"));
        assert!(msg.contains("SUTRA AI"));
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0]
            .to_ascii_lowercase()
            .contains("x-goog-api-key: test-secret-key-1234"));
        assert!(reqs[0].contains("\"model\":\"gemini-4-neon\""));
        assert!(reqs[0].contains("\"stream\":false"));
    }

    #[tokio::test]
    async fn streaming_multi_turn_handles_thought_text_tool_call_and_429_retry() {
        let err_429_body = r#"{"error":{"message":"Quota burst"}}"#;
        let resp_429 = format!(
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            err_429_body.len(),
            err_429_body
        );

        let sse_turn1 = concat!(
            "data: {\"event_type\":\"interaction.start\",\"interaction\":{\"id\":\"int-turn-1\",\"status\":\"in_progress\"}}\n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":0,\"delta\":{\"type\":\"thought\",\"thought\":\"Checking file layout\"}}\n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":1,\"delta\":{\"type\":\"text\",\"text\":\"Let me inspect README.\"}}\n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":2,\"delta\":{\"type\":\"function_call\",\"id\":\"call-1\",\"name\":\"read_file\",\"arguments\":{\"path\":\"README.md\"}}}\n\n",
            "data: {\"event_type\":\"interaction.complete\",\"interaction\":{\"id\":\"int-turn-1\",\"status\":\"requires_action\",\"usage\":{\"total_input_tokens\":100,\"total_output_tokens\":25,\"total_cached_tokens\":40,\"total_thought_tokens\":10}}}\n\n"
        );
        let resp_turn1 = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            sse_turn1.len(),
            sse_turn1
        );

        let sse_turn2 = concat!(
            "data: {\"event_type\":\"interaction.start\",\"interaction\":{\"id\":\"int-turn-2\",\"status\":\"in_progress\"}}\n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":0,\"delta\":{\"type\":\"text\",\"text\":\"README verified.\"}}\n\n",
            "data: {\"event_type\":\"interaction.complete\",\"interaction\":{\"id\":\"int-turn-2\",\"status\":\"completed\",\"usage\":{\"total_input_tokens\":140,\"total_output_tokens\":15}}}\n\n"
        );
        let resp_turn2 = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            sse_turn2.len(),
            sse_turn2
        );

        let (url, captured) = spawn_mock_http_server(vec![
            ("429", resp_429),
            ("t1", resp_turn1),
            ("t2", resp_turn2),
        ])
        .await;

        let client = GeminiInteractionsClient::with_endpoint(url);
        let deltas = Arc::new(Mutex::new(Vec::<String>::new()));
        let deltas_cb = Arc::clone(&deltas);
        let cancel = Arc::new(AtomicBool::new(false));

        let turn1 = client
            .execute_turn_streaming(
                "secret-abc",
                ProviderTurnRequest {
                    model: "gemini-4-neon".to_string(),
                    thinking_level: ThinkingLevel::Xhigh,
                    system_instruction: "Sys".to_string(),
                    previous_interaction_id: None,
                    input: ProviderTurnInput::Text("Inspect README".to_string()),
                    tools: vec![],
                    request_timeout_secs: 10,
                    max_retries: 2,
                },
                Arc::clone(&cancel),
                Arc::new(move |d| {
                    let mut g = deltas_cb.lock().unwrap();
                    match d {
                        ProviderStreamDelta::Thought(t) => g.push(format!("T:{t}")),
                        ProviderStreamDelta::Text(t) => g.push(format!("M:{t}")),
                    }
                }),
            )
            .await
            .expect("turn 1 succeeds after 429 retry");

        assert_eq!(turn1.interaction_id.as_deref(), Some("int-turn-1"));
        assert_eq!(turn1.function_calls.len(), 1);
        assert_eq!(turn1.function_calls[0].name, "read_file");
        assert_eq!(turn1.usage.input_tokens, 100);
        assert_eq!(turn1.usage.cached_tokens, 40);
        assert_eq!(
            deltas.lock().unwrap().clone(),
            vec![
                "T:Checking file layout".to_string(),
                "M:Let me inspect README.".to_string()
            ]
        );

        let turn2 = client
            .execute_turn_streaming(
                "secret-abc",
                ProviderTurnRequest {
                    model: "gemini-4-neon".to_string(),
                    thinking_level: ThinkingLevel::Medium,
                    system_instruction: "Sys".to_string(),
                    previous_interaction_id: turn1.interaction_id.clone(),
                    input: ProviderTurnInput::FunctionResults(vec![
                        crate::ai::provider::ProviderFunctionResult {
                            call_id: "call-1".to_string(),
                            name: "read_file".to_string(),
                            result: serde_json::json!({"content": "Hello"}),
                            is_error: false,
                        },
                    ]),
                    tools: vec![],
                    request_timeout_secs: 10,
                    max_retries: 1,
                },
                cancel,
                Arc::new(|_| {}),
            )
            .await
            .expect("turn 2 succeeds");

        assert_eq!(turn2.interaction_id.as_deref(), Some("int-turn-2"));
        assert_eq!(turn2.text, "README verified.");
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 3);
        assert!(reqs[1].contains("\"thinking_level\":\"xhigh\""));
        assert!(reqs[2].contains("\"previous_interaction_id\":\"int-turn-1\""));
        assert!(reqs[2].contains("\"type\":\"function_result\""));
    }

    #[tokio::test]
    async fn unauthorized_fails_without_retry_and_redacts_api_key() {
        let key = "AIzaSuperSecretTestKey9999";
        let body = format!(r#"{{"error":{{"message":"Bad key {key}"}}}}"#);
        let resp = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let (url, captured) = spawn_mock_http_server(vec![("401", resp)]).await;
        let client = GeminiInteractionsClient::with_endpoint(url);
        let err = client
            .test_connection(key, "gemini-4-neon")
            .await
            .expect_err("401 should fail");
        assert!(!err.contains(key));
        assert!(err.contains("HTTP 401"));
        assert_eq!(captured.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn model_unavailable_returns_distinct_404_error_without_silent_fallback() {
        let body = r#"{"error":{"message":"models/gemini-missing-x is not found for API version v1beta"}}"#;
        let resp = format!(
            "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let (url, captured) = spawn_mock_http_server(vec![("404", resp)]).await;
        let client = GeminiInteractionsClient::with_endpoint(url);
        let err = client
            .test_connection("test-key", "gemini-missing-x")
            .await
            .expect_err("404 model should fail without substitution");
        assert!(err.contains("unavailable or unsupported"));
        assert!(err.contains("HTTP 404"));
        let reqs = captured.lock().unwrap();
        assert_eq!(reqs.len(), 1);
        assert!(reqs[0].contains("\"model\":\"gemini-missing-x\""));
    }
}

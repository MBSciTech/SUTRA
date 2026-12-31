use crate::ai::gemini::types::GeminiUsageMetadata;
use crate::ai::provider::{ProviderStreamDelta, ProviderTurnResponse, ProviderUsage};
use crate::ai::types::ToolCallInvocation;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Default)]
struct PartialFunctionCall {
    id: String,
    name: String,
    args_buf: String,
    parsed_args: Option<Value>,
    has_args: bool,
}

#[derive(Debug, Default)]
pub struct GeminiSseAccumulator {
    interaction_id: Option<String>,
    status: String,
    text_buf: String,
    thought_buf: String,
    calls_order: Vec<String>,
    calls_by_id: HashMap<String, PartialFunctionCall>,
    calls_by_index: HashMap<u64, String>,
    active_call_key: Option<String>,
    usage: ProviderUsage,
    stream_error: Option<String>,
    raw_sse_buffer: String,
}

impl GeminiSseAccumulator {
    pub fn new() -> Self {
        Self {
            status: "completed".to_string(),
            ..Default::default()
        }
    }

    /// Feeds raw UTF-8 text chunks from the SSE HTTP response stream and processes complete SSE events.
    pub fn push_chunk<F>(&mut self, chunk: &str, mut on_delta: F)
    where
        F: FnMut(ProviderStreamDelta),
    {
        let normalized = chunk.replace("\r\n", "\n");
        self.raw_sse_buffer.push_str(&normalized);

        while let Some(sep_idx) = self.raw_sse_buffer.find("\n\n") {
            let block = self.raw_sse_buffer[..sep_idx].to_string();
            self.raw_sse_buffer.drain(..sep_idx + 2);
            self.process_sse_block(&block, &mut on_delta);
        }
    }

    pub fn flush<F>(&mut self, mut on_delta: F)
    where
        F: FnMut(ProviderStreamDelta),
    {
        let trailing = std::mem::take(&mut self.raw_sse_buffer);
        if !trailing.trim().is_empty() {
            self.process_sse_block(trailing.trim(), &mut on_delta);
        }
    }

    fn process_sse_block<F>(&mut self, block: &str, on_delta: &mut F)
    where
        F: FnMut(ProviderStreamDelta),
    {
        let mut event_name: Option<String> = None;
        let mut data_lines: Vec<String> = Vec::new();

        for line in block.lines() {
            if let Some(ev) = line.strip_prefix("event:") {
                event_name = Some(ev.trim().to_string());
            } else if let Some(dat) = line.strip_prefix("data:") {
                data_lines.push(dat.trim_start().to_string());
            }
        }

        if data_lines.is_empty() {
            return;
        }
        let raw_data = data_lines.join("\n");
        if raw_data.trim() == "[DONE]" {
            return;
        }

        let Ok(payload) = serde_json::from_str::<Value>(&raw_data) else {
            return;
        };

        let resolved_event = event_name
            .or_else(|| {
                payload
                    .get("event_type")
                    .and_then(|v| v.as_str())
                    .map(ToString::to_string)
            })
            .unwrap_or_default();

        self.apply_event(&resolved_event, &payload, on_delta);
    }

    fn record_usage(&mut self, val: &Value) {
        if let Ok(u) = serde_json::from_value::<GeminiUsageMetadata>(val.clone()) {
            if let Some(v) = u.total_input_tokens.or(u.input_tokens) {
                self.usage.input_tokens = v;
            }
            if let Some(v) = u.total_output_tokens.or(u.output_tokens) {
                self.usage.output_tokens = v;
            }
            if let Some(v) = u.total_cached_tokens {
                self.usage.cached_tokens = v;
            }
            if let Some(v) = u.total_thought_tokens {
                self.usage.thought_tokens = v;
            }
        }
    }

    fn ensure_call_entry(&mut self, call_id: &str, name: &str, block_index: Option<u64>) {
        let key = if !call_id.is_empty() {
            call_id.to_string()
        } else if let Some(idx) = block_index {
            if let Some(existing) = self.calls_by_index.get(&idx) {
                existing.clone()
            } else {
                format!("call_{}", self.calls_order.len())
            }
        } else if let Some(ref active) = self.active_call_key {
            active.clone()
        } else {
            format!("call_{}", self.calls_order.len())
        };

        if let Some(idx) = block_index {
            self.calls_by_index.insert(idx, key.clone());
        }

        if !self.calls_by_id.contains_key(&key) {
            self.calls_order.push(key.clone());
            self.calls_by_id.insert(
                key.clone(),
                PartialFunctionCall {
                    id: key.clone(),
                    name: name.to_string(),
                    args_buf: String::new(),
                    parsed_args: None,
                    has_args: false,
                },
            );
        } else if !name.is_empty() {
            if let Some(entry) = self.calls_by_id.get_mut(&key) {
                if entry.name.is_empty() {
                    entry.name = name.to_string();
                }
            }
        }
        self.active_call_key = Some(key);
    }

    fn resolve_target_call_key(&self, cid: &str, block_index: Option<u64>) -> Option<String> {
        if !cid.is_empty() && self.calls_by_id.contains_key(cid) {
            return Some(cid.to_string());
        }
        if let Some(idx) = block_index {
            if let Some(k) = self.calls_by_index.get(&idx) {
                return Some(k.clone());
            }
        }
        self.active_call_key.clone()
    }

    fn apply_raw_arguments_field(entry: &mut PartialFunctionCall, args_val: &Value) {
        entry.has_args = true;
        if let Some(chunk) = args_val.as_str() {
            entry.args_buf.push_str(chunk);
        } else if !args_val.is_null() {
            entry.parsed_args = Some(args_val.clone());
        }
    }

    fn apply_event<F>(&mut self, event_name: &str, payload: &Value, on_delta: &mut F)
    where
        F: FnMut(ProviderStreamDelta),
    {
        if let Some(id) = payload.get("id").and_then(|v| v.as_str()).or_else(|| {
            payload
                .get("interaction")
                .and_then(|i| i.get("id"))
                .and_then(|v| v.as_str())
        }) {
            if !id.is_empty() {
                self.interaction_id = Some(id.to_string());
            }
        }

        if let Some(st) = payload.get("status").and_then(|v| v.as_str()).or_else(|| {
            payload
                .get("interaction")
                .and_then(|i| i.get("status"))
                .and_then(|v| v.as_str())
        }) {
            self.status = st.to_string();
        }

        if let Some(usage) = payload
            .get("usage")
            .or_else(|| payload.get("interaction").and_then(|i| i.get("usage")))
        {
            self.record_usage(usage);
        }

        if event_name == "error" || payload.get("error").is_some() {
            if let Some(msg) = payload
                .get("error")
                .and_then(|e| e.get("message").or(Some(e)))
                .and_then(|v| v.as_str())
            {
                self.stream_error = Some(msg.to_string());
                return;
            }
        }

        let block_index = payload.get("index").and_then(|v| v.as_u64());

        // Start of step / content block
        if matches!(
            event_name,
            "step.start" | "content.start" | "content_block_start"
        ) {
            if let Some(block) = payload.get("step").or_else(|| payload.get("content")) {
                let kind = block.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "function_call" {
                    let cid = block.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let name = block.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    self.ensure_call_entry(cid, name, block_index);
                    if let Some(args_val) = block
                        .get("arguments")
                        .or_else(|| block.get("partial_arguments"))
                        .or_else(|| block.get("arguments_delta"))
                    {
                        if let Some(ref k) = self.resolve_target_call_key(cid, block_index) {
                            if let Some(entry) = self.calls_by_id.get_mut(k) {
                                Self::apply_raw_arguments_field(entry, args_val);
                            }
                        }
                    }
                }
            }
            return;
        }

        // Incremental delta (`step.delta` or `content.delta`)
        if matches!(event_name, "step.delta" | "content.delta") {
            let delta = payload.get("delta").unwrap_or(payload);
            let dtype = delta.get("type").and_then(|v| v.as_str()).unwrap_or("");

            if dtype == "function_call"
                || dtype == "arguments_delta"
                || delta.get("arguments").is_some()
                || delta.get("partial_arguments").is_some()
                || delta.get("arguments_delta").is_some()
            {
                let cid = delta.get("id").and_then(|v| v.as_str()).unwrap_or("");
                let name = delta.get("name").and_then(|v| v.as_str()).unwrap_or("");
                if !cid.is_empty() || !name.is_empty() {
                    self.ensure_call_entry(cid, name, block_index);
                }
                if let Some(raw_args) = delta
                    .get("arguments")
                    .or_else(|| delta.get("arguments_delta"))
                    .or_else(|| delta.get("partial_arguments"))
                {
                    if let Some(ref key) = self.resolve_target_call_key(cid, block_index) {
                        if let Some(entry) = self.calls_by_id.get_mut(key) {
                            Self::apply_raw_arguments_field(entry, raw_args);
                        }
                    }
                }
                return;
            }

            if dtype == "thought" || dtype == "thought_summary" {
                if let Some(t) = delta
                    .get("thought")
                    .or_else(|| delta.get("text"))
                    .and_then(|v| v.as_str())
                {
                    if !t.is_empty() {
                        self.thought_buf.push_str(t);
                        on_delta(ProviderStreamDelta::Thought(t.to_string()));
                    }
                }
                return;
            }

            if let Some(text) = delta.get("text").and_then(|v| v.as_str()) {
                if !text.is_empty() {
                    self.text_buf.push_str(text);
                    on_delta(ProviderStreamDelta::Text(text.to_string()));
                }
                return;
            }
        }

        // Completed step / content block
        if matches!(event_name, "step.stop" | "content.stop") {
            if let Some(block) = payload.get("step").or_else(|| payload.get("content")) {
                let kind = block.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if kind == "function_call" {
                    let cid = block.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let name = block.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    self.ensure_call_entry(cid, name, block_index);
                    if let Some(args) = block.get("arguments") {
                        if let Some(ref key) = self.resolve_target_call_key(cid, block_index) {
                            if let Some(entry) = self.calls_by_id.get_mut(key) {
                                Self::apply_raw_arguments_field(entry, args);
                            }
                        }
                    }
                }
            }
            self.active_call_key = None;
            return;
        }

        // Interaction completion (`interaction.completed` / `interaction.complete`): pick up final outputs if non-streamed
        if matches!(event_name, "interaction.completed" | "interaction.complete") {
            let root = payload.get("interaction").unwrap_or(payload);
            if let Some(steps) = root
                .get("outputs")
                .or_else(|| root.get("steps"))
                .and_then(|v| v.as_array())
            {
                for (i, item) in steps.iter().enumerate() {
                    let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if kind == "function_call" {
                        let cid = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
                        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        self.ensure_call_entry(cid, name, Some(i as u64));
                        if let Some(args) = item.get("arguments") {
                            if let Some(ref key) = self.resolve_target_call_key(cid, Some(i as u64))
                            {
                                if let Some(entry) = self.calls_by_id.get_mut(key) {
                                    // Prefer full complete outputs over partial buffered chunks if object
                                    Self::apply_raw_arguments_field(entry, args);
                                }
                            }
                        }
                    } else if kind == "text" && self.text_buf.is_empty() {
                        if let Some(txt) = item.get("text").and_then(|v| v.as_str()) {
                            self.text_buf.push_str(txt);
                            on_delta(ProviderStreamDelta::Text(txt.to_string()));
                        }
                    }
                }
            }
        }
    }

    pub fn finalize(self) -> Result<ProviderTurnResponse, String> {
        if let Some(err) = self.stream_error {
            return Err(format!("Gemini streaming error: {err}"));
        }

        let mut function_calls = Vec::new();
        for key in &self.calls_order {
            if let Some(partial) = self.calls_by_id.get(key) {
                if partial.name.trim().is_empty() {
                    return Err(
                        "Received incomplete function_call without function name.".to_string()
                    );
                }
                let args_val = if let Some(ref parsed) = partial.parsed_args {
                    if let Some(raw_str) = parsed.as_str() {
                        serde_json::from_str::<Value>(raw_str).map_err(|err| {
                            format!(
                                "Malformed JSON arguments for tool '{}': {err}",
                                partial.name
                            )
                        })?
                    } else {
                        parsed.clone()
                    }
                } else if !partial.args_buf.trim().is_empty() {
                    serde_json::from_str::<Value>(&partial.args_buf).map_err(|err| {
                        format!(
                            "Interrupted or incomplete JSON arguments for tool '{}': {err}",
                            partial.name
                        )
                    })?
                } else if partial.has_args {
                    return Err(format!(
                        "Received empty JSON arguments string for tool '{}'.",
                        partial.name
                    ));
                } else {
                    Value::Object(serde_json::Map::new())
                };

                function_calls.push(ToolCallInvocation {
                    call_id: partial.id.clone(),
                    name: partial.name.clone(),
                    arguments: args_val,
                });
            }
        }

        let status = if !function_calls.is_empty() && self.status != "requires_action" {
            "requires_action".to_string()
        } else {
            self.status
        };

        Ok(ProviderTurnResponse {
            interaction_id: self.interaction_id,
            status,
            text: self.text_buf,
            thinking_summary: if self.thought_buf.trim().is_empty() {
                None
            } else {
                Some(self.thought_buf)
            },
            function_calls,
            usage: self.usage,
        })
    }
}

/// Parses a non-streaming JSON interaction response (e.g. from connection test or fallback).
pub fn parse_non_streaming_interaction(raw: &Value) -> Result<ProviderTurnResponse, String> {
    let root = raw.get("interaction").unwrap_or(raw);
    let interaction_id = root
        .get("id")
        .and_then(|v| v.as_str())
        .map(ToString::to_string);
    let status = root
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("completed")
        .to_string();

    let mut acc = GeminiSseAccumulator::new();
    acc.interaction_id = interaction_id;
    acc.status = status;
    if let Some(usage) = root.get("usage") {
        acc.record_usage(usage);
    }

    if let Some(arr) = root
        .get("outputs")
        .or_else(|| root.get("steps"))
        .and_then(|v| v.as_array())
    {
        for item in arr {
            let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match kind {
                "text" | "model_output" => {
                    if let Some(txt) = item.get("text").and_then(|v| v.as_str()) {
                        acc.text_buf.push_str(txt);
                    }
                }
                "thought" | "thought_summary" => {
                    if let Some(th) = item
                        .get("thought")
                        .or_else(|| item.get("summary"))
                        .and_then(|v| v.as_str())
                    {
                        acc.thought_buf.push_str(th);
                    }
                }
                "function_call" => {
                    let cid = item.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    acc.ensure_call_entry(cid, name, None);
                    if let Some(args) = item.get("arguments") {
                        if let Some(ref key) = acc.resolve_target_call_key(cid, None) {
                            if let Some(entry) = acc.calls_by_id.get_mut(key) {
                                GeminiSseAccumulator::apply_raw_arguments_field(entry, args);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    acc.finalize()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accumulates_streamed_text_thoughts_and_validates_partial_function_arguments() {
        let mut acc = GeminiSseAccumulator::new();
        let mut deltas = Vec::new();
        let sse = concat!(
            "event: interaction.created\n",
            "data: {\"id\":\"int_42\",\"status\":\"in_progress\"}\n\n",
            "event: step.delta\n",
            "data: {\"delta\":{\"type\":\"thought\",\"thought\":\"Inspecting crate...\"}}\n\n",
            "event: step.delta\n",
            "data: {\"delta\":{\"type\":\"text\",\"text\":\"Let me check \"}}\n\n",
            "event: step.delta\n",
            "data: {\"delta\":{\"type\":\"function_call\",\"id\":\"call_1\",\"name\":\"read_file\",\"arguments_delta\":\"{\\\"path\\\": \"}}\n\n",
            "event: step.delta\n",
            "data: {\"delta\":{\"type\":\"function_call\",\"id\":\"call_1\",\"name\":\"read_file\",\"arguments_delta\":\"\\\"src/main.rs\\\"}\"}}\n\n",
            "event: step.stop\n",
            "data: {\"step\":{\"type\":\"function_call\",\"id\":\"call_1\",\"name\":\"read_file\"}}\n\n",
            "event: interaction.completed\n",
            "data: {\"id\":\"int_42\",\"status\":\"requires_action\",\"usage\":{\"total_input_tokens\":100,\"total_output_tokens\":25,\"total_cached_tokens\":40,\"total_thought_tokens\":15}}\n\n"
        );
        acc.push_chunk(sse, |d| deltas.push(d));
        acc.flush(|d| deltas.push(d));
        let res = acc.finalize().expect("valid finalized turn");
        assert_eq!(res.interaction_id.as_deref(), Some("int_42"));
        assert_eq!(res.status, "requires_action");
        assert_eq!(res.text, "Let me check ");
        assert_eq!(res.thinking_summary.as_deref(), Some("Inspecting crate..."));
        assert_eq!(res.function_calls.len(), 1);
        assert_eq!(res.function_calls[0].call_id, "call_1");
        assert_eq!(res.function_calls[0].name, "read_file");
        assert_eq!(res.function_calls[0].arguments["path"], "src/main.rs");
        assert_eq!(res.usage.input_tokens, 100);
        assert_eq!(res.usage.thought_tokens, 15);
    }

    #[test]
    fn rejects_incomplete_truncated_function_call_arguments() {
        let mut acc = GeminiSseAccumulator::new();
        acc.push_chunk(
            "event: step.delta\ndata: {\"delta\":{\"type\":\"function_call\",\"id\":\"c1\",\"name\":\"edit_file\",\"arguments_delta\":\"{\\\"path\\\": \\\"bad\"}}\n\n",
            |_| {},
        );
        acc.flush(|_| {});
        let err = acc
            .finalize()
            .expect_err("truncated args must fail cleanly");
        assert!(err.contains("JSON arguments"));
    }

    #[test]
    fn parses_fragmented_interactions_api_delta_arguments_and_nested_plan_arrays() {
        let mut acc = GeminiSseAccumulator::new();
        // Simulates exact Gemini v1beta/interactions SSE format:
        // 1) content.start registers function_call id/name at index 0
        // 2) content.delta emits delta.type = "arguments_delta" with delta.arguments fragments (WITHOUT repeating id/name!)
        // 3) index 1 emits content.delta function_call with inline JSON object arguments
        let sse = concat!(
            "data: {\"event_type\":\"interaction.start\",\"interaction\":{\"id\":\"int_real_1\",\"status\":\"in_progress\"}}\n\n",
            "data: {\"event_type\":\"content.start\",\"index\":0,\"content\":{\"type\":\"function_call\",\"id\":\"call_plan_1\",\"name\":\"update_task_plan\"}}\n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":0,\"delta\":{\"type\":\"arguments_delta\",\"arguments\":\"{\\\"planTitle\\\":\\\"Audit repo\\\",\\\"steps\\\":[{\"}} \n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":0,\"delta\":{\"type\":\"arguments_delta\",\"arguments\":\"\\\"title\\\":\\\"Inspect src\\\",\\\"status\\\":\\\"in_progress\\\",\\\"details\\\":\\\"Reading tree\\\"}]}\"}}\n\n",
            "data: {\"event_type\":\"content.stop\",\"index\":0,\"content\":{\"type\":\"function_call\",\"id\":\"call_plan_1\",\"name\":\"update_task_plan\"}}\n\n",
            "data: {\"event_type\":\"content.delta\",\"index\":1,\"delta\":{\"type\":\"function_call\",\"id\":\"call_list_2\",\"name\":\"list_files\",\"arguments\":{\"query\":\"orchestrator.rs\",\"limit\":5}}}\n\n",
            "data: {\"event_type\":\"interaction.complete\",\"interaction\":{\"id\":\"int_real_1\",\"status\":\"requires_action\"}}\n\n"
        );
        acc.push_chunk(sse, |_| {});
        acc.flush(|_| {});
        let res = acc.finalize().expect("valid nested plan & args");

        assert_eq!(res.interaction_id.as_deref(), Some("int_real_1"));
        assert_eq!(res.function_calls.len(), 2);

        let plan_call = &res.function_calls[0];
        assert_eq!(plan_call.call_id, "call_plan_1");
        assert_eq!(plan_call.name, "update_task_plan");
        assert_eq!(plan_call.arguments["planTitle"], "Audit repo");
        let steps = plan_call.arguments["steps"]
            .as_array()
            .expect("steps array");
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0]["title"], "Inspect src");
        assert_eq!(steps[0]["status"], "in_progress");

        let list_call = &res.function_calls[1];
        assert_eq!(list_call.call_id, "call_list_2");
        assert_eq!(list_call.arguments["query"], "orchestrator.rs");
        assert_eq!(list_call.arguments["limit"], 5);
    }
}

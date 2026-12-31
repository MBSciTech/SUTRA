use crate::ai::types::{ThinkingLevel, ToolCallInvocation, ToolDefinition};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderFunctionResult {
    pub call_id: String,
    pub name: String,
    pub result: Value,
    pub is_error: bool,
}

#[derive(Debug, Clone)]
pub enum ProviderTurnInput {
    Text(String),
    FunctionResults(Vec<ProviderFunctionResult>),
}

#[derive(Debug, Clone)]
pub struct ProviderTurnRequest {
    pub model: String,
    pub thinking_level: ThinkingLevel,
    pub system_instruction: String,
    pub previous_interaction_id: Option<String>,
    pub input: ProviderTurnInput,
    pub tools: Vec<ToolDefinition>,
    pub request_timeout_secs: u64,
    pub max_retries: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsage {
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: i64,
    pub thought_tokens: i64,
}

#[derive(Debug, Clone)]
pub struct ProviderTurnResponse {
    pub interaction_id: Option<String>,
    pub status: String, // "completed" | "requires_action" | ...
    pub text: String,
    pub thinking_summary: Option<String>,
    pub function_calls: Vec<ToolCallInvocation>,
    pub usage: ProviderUsage,
}

#[derive(Debug, Clone)]
pub enum ProviderStreamDelta {
    Text(String),
    Thought(String),
}

pub type ProviderFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

/// Isolated model provider boundary enabling Gemini 4 Neon and future LLM
/// providers to share SUTRA's orchestration, tools, permissions, and UI.
pub trait AiModelProvider: Send + Sync {
    #[allow(dead_code)]
    fn provider_id(&self) -> &'static str;

    fn execute_turn_streaming<'a>(
        &'a self,
        api_key: &'a str,
        req: ProviderTurnRequest,
        cancel_flag: Arc<AtomicBool>,
        on_delta: Arc<dyn Fn(ProviderStreamDelta) + Send + Sync + 'a>,
    ) -> ProviderFuture<'a, ProviderTurnResponse>;

    fn test_connection<'a>(
        &'a self,
        api_key: &'a str,
        model: &'a str,
    ) -> ProviderFuture<'a, (Option<String>, String)>;
}

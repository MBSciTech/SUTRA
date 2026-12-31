use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct GeminiToolDeclaration {
    #[serde(rename = "type")]
    pub kind: String, // "function"
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeminiGenerationConfig {
    pub thinking_level: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking_summaries: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GeminiFunctionResultBlock {
    #[serde(rename = "type")]
    pub kind: String, // "function_result"
    pub call_id: String,
    pub name: String,
    pub result: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_error: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum GeminiInteractionInput {
    Text(String),
    Blocks(Vec<GeminiFunctionResultBlock>),
}

#[derive(Debug, Clone, Serialize)]
pub struct CreateInteractionRequest {
    pub model: String,
    pub input: GeminiInteractionInput,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous_interaction_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_instruction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<GeminiToolDeclaration>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation_config: Option<GeminiGenerationConfig>,
    pub stream: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct GeminiUsageMetadata {
    pub total_input_tokens: Option<i64>,
    pub input_tokens: Option<i64>,
    pub total_output_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub total_cached_tokens: Option<i64>,
    pub total_thought_tokens: Option<i64>,
}

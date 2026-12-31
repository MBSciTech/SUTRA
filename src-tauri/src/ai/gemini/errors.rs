use crate::ai::credentials::redact_sensitive_text;
use reqwest::StatusCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeminiErrorKind {
    Unauthorized,
    ModelUnavailable,
    RateLimited,
    ServerError,
    Network,
    Timeout,
    BadRequest,
    InvalidStream,
}

#[derive(Debug, Clone)]
pub struct GeminiApiError {
    pub kind: GeminiErrorKind,
    pub retry_after_secs: Option<u64>,
    pub message: String,
}

impl GeminiApiError {
    pub fn is_retryable(&self) -> bool {
        matches!(
            self.kind,
            GeminiErrorKind::RateLimited | GeminiErrorKind::ServerError | GeminiErrorKind::Network
        )
    }
}

pub fn map_http_status_error(
    status: StatusCode,
    raw_body: &str,
    retry_after_secs: Option<u64>,
    active_key: Option<&str>,
) -> GeminiApiError {
    let scrubbed = redact_sensitive_text(raw_body, active_key);
    let snippet: String = scrubbed.chars().take(280).collect();

    // Surface JSON error message cleanly if Google returned `{"error": {"message": "..."}}`
    let extracted_msg = serde_json::from_str::<serde_json::Value>(&scrubbed)
        .ok()
        .and_then(|v| {
            v.get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .map(ToString::to_string)
        })
        .unwrap_or(snippet);

    let code = status.as_u16();
    let lower_msg = extracted_msg.to_ascii_lowercase();
    let looks_like_missing_model = code == 404
        || ((code == 400 || code == 404)
            && lower_msg.contains("model")
            && (lower_msg.contains("not found")
                || lower_msg.contains("not supported")
                || lower_msg.contains("unknown")
                || lower_msg.contains("unavailable")
                || lower_msg.contains("does not exist")));

    let (kind, message) = match code {
        401 | 403 => (
            GeminiErrorKind::Unauthorized,
            format!(
                "AI authentication failed (HTTP {code}). Verify your API key in Agent Settings: {extracted_msg}"
            ),
        ),
        _ if looks_like_missing_model => (
            GeminiErrorKind::ModelUnavailable,
            format!(
                "Selected AI engine is unavailable or unsupported (HTTP {code}): {extracted_msg}"
            ),
        ),
        429 => (
            GeminiErrorKind::RateLimited,
            format!("AI API rate limit reached (HTTP 429): {extracted_msg}"),
        ),
        500..=599 => (
            GeminiErrorKind::ServerError,
            format!("AI API server error (HTTP {code}): {extracted_msg}"),
        ),
        _ => (
            GeminiErrorKind::BadRequest,
            format!("AI API rejected request (HTTP {code}): {extracted_msg}"),
        ),
    };

    GeminiApiError {
        kind,
        retry_after_secs,
        message,
    }
}

pub fn map_transport_error(err: &reqwest::Error, active_key: Option<&str>) -> GeminiApiError {
    let scrubbed = redact_sensitive_text(&err.to_string(), active_key);
    if err.is_timeout() {
        return GeminiApiError {
            kind: GeminiErrorKind::Timeout,
            retry_after_secs: None,
            message: format!("AI request timed out: {scrubbed}"),
        };
    }
    GeminiApiError {
        kind: GeminiErrorKind::Network,
        retry_after_secs: None,
        message: format!("Unable to reach SUTRA AI endpoint: {scrubbed}"),
    }
}

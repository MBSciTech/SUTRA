use keyring::Entry;
use std::sync::Mutex;

const AI_KEYRING_SERVICE: &str = "dev.sutra.ai-agent";
const GEMINI_API_ACCOUNT: &str = "gemini-api-key";

/// Manages the Gemini API credential strictly inside the host OS credential
/// manager (`keyring`), with non-persistent process-memory fallback if an OS
/// keyring backend is unavailable. Never writes secrets to SQLite or frontend storage.
pub struct AiCredentialStore {
    memory_fallback: Mutex<Option<String>>,
    persisted_in_keyring: Mutex<bool>,
    use_keyring: bool,
}

impl Default for AiCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

impl AiCredentialStore {
    pub fn new() -> Self {
        Self {
            memory_fallback: Mutex::new(None),
            persisted_in_keyring: Mutex::new(false),
            use_keyring: true,
        }
    }

    #[cfg(test)]
    pub fn new_ephemeral(test_key: Option<&str>) -> Self {
        Self {
            memory_fallback: Mutex::new(test_key.map(ToString::to_string)),
            persisted_in_keyring: Mutex::new(false),
            use_keyring: false,
        }
    }

    pub fn store_gemini_api_key(&self, raw_key: &str) -> Result<bool, String> {
        let trimmed = raw_key.trim();
        if trimmed.is_empty() {
            return Err("API key must not be empty.".to_string());
        }
        if trimmed.chars().any(char::is_whitespace) {
            return Err("API key must not contain whitespace.".to_string());
        }

        if let Ok(mut guard) = self.memory_fallback.lock() {
            *guard = Some(trimmed.to_string());
        }

        let stored = if self.use_keyring {
            match Entry::new(AI_KEYRING_SERVICE, GEMINI_API_ACCOUNT) {
                Ok(entry) => entry.set_password(trimmed).is_ok(),
                Err(_) => false,
            }
        } else {
            false
        };
        if let Ok(mut flag) = self.persisted_in_keyring.lock() {
            *flag = stored;
        }
        Ok(stored)
    }

    pub fn load_gemini_api_key(&self) -> Option<String> {
        if self.use_keyring {
            if let Ok(entry) = Entry::new(AI_KEYRING_SERVICE, GEMINI_API_ACCOUNT) {
                if let Ok(secret) = entry.get_password() {
                    let trimmed = secret.trim().to_string();
                    if !trimmed.is_empty() {
                        if let Ok(mut guard) = self.memory_fallback.lock() {
                            *guard = Some(trimmed.clone());
                        }
                        if let Ok(mut flag) = self.persisted_in_keyring.lock() {
                            *flag = true;
                        }
                        return Some(trimmed);
                    }
                }
            }
        }
        self.memory_fallback.lock().ok().and_then(|g| g.clone())
    }

    pub fn is_stored_in_os_keyring(&self) -> bool {
        if self.use_keyring {
            if let Ok(entry) = Entry::new(AI_KEYRING_SERVICE, GEMINI_API_ACCOUNT) {
                if entry.get_password().is_ok() {
                    return true;
                }
            }
        }
        *self
            .persisted_in_keyring
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    pub fn masked_preview(&self) -> Option<String> {
        let key = self.load_gemini_api_key()?;
        Some(mask_api_key(&key))
    }

    pub fn delete_gemini_api_key(&self) {
        if let Ok(mut guard) = self.memory_fallback.lock() {
            *guard = None;
        }
        if let Ok(mut flag) = self.persisted_in_keyring.lock() {
            *flag = false;
        }
        if let Ok(entry) = Entry::new(AI_KEYRING_SERVICE, GEMINI_API_ACCOUNT) {
            let _ = entry.delete_credential();
        }
    }
}

pub fn mask_api_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let head: String = chars.iter().take(4).collect();
    let tail: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{head}••••{tail}")
}

/// Scrubs Google API keys (`AIza...`), query `?key=...`, and any explicit secret values from strings.
pub fn redact_sensitive_text(input: &str, active_key: Option<&str>) -> String {
    let mut out = input.to_string();
    if let Some(k) = active_key {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            out = out.replace(trimmed, "***REDACTED_API_KEY***");
        }
    }
    out = redact_prefixed_token(&out, "AIza");
    out = redact_prefixed_token(&out, "sk-");
    out = redact_prefixed_token(&out, "ghp_");
    out = redact_prefixed_token(&out, "x-goog-api-key:");
    out = crate::notebook::remote::credentials::redact_text_secrets(&out);
    out
}

fn redact_prefixed_token(text: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(idx) = rest.find(prefix) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + prefix.len()..];
        let tok_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
            .unwrap_or(after.len());
        if tok_len >= 6 {
            out.push_str("***REDACTED***");
            rest = &after[tok_len..];
        } else {
            out.push_str(prefix);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_and_redacts_api_keys_cleanly() {
        assert_eq!(mask_api_key("AIzaSyDUMMY1234567890"), "AIza••••7890");
        assert_eq!(mask_api_key("short"), "••••••••");
        let leaked =
            "Error calling API with key AIzaSySECRET987654321 and header x-goog-api-key:abcd";
        let scrubbed = redact_sensitive_text(leaked, Some("AIzaSySECRET987654321"));
        assert!(!scrubbed.contains("AIzaSySECRET987654321"));
        assert!(scrubbed.contains("REDACTED"));
    }
}

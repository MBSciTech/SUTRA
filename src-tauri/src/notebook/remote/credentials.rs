use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use url::Url;

const KEYRING_SERVICE: &str = "dev.sutra.remote-compute";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredRemoteSecret {
    pub connection_url: String,
    pub auth_token: Option<String>,
}

/// Manages sensitive remote connection URLs and tokens using the host OS
/// credential store (`keyring`), falling back strictly to non-persistent
/// process memory if an OS keyring daemon is unavailable.
pub struct RemoteCredentialStore {
    memory_fallback: Mutex<HashMap<String, StoredRemoteSecret>>,
}

impl Default for RemoteCredentialStore {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteCredentialStore {
    pub fn new() -> Self {
        Self {
            memory_fallback: Mutex::new(HashMap::new()),
        }
    }

    pub fn credential_key_for_profile(profile_id: &str) -> String {
        format!("sutra.remote.{profile_id}")
    }

    pub fn store_secret(
        &self,
        credential_key: &str,
        secret: &StoredRemoteSecret,
    ) -> Result<bool, String> {
        let serialized = serde_json::to_string(secret)
            .map_err(|err| format!("Failed to serialize remote credentials: {err}"))?;

        if let Ok(mut guard) = self.memory_fallback.lock() {
            guard.insert(credential_key.to_string(), secret.clone());
        }

        match Entry::new(KEYRING_SERVICE, credential_key) {
            Ok(entry) => match entry.set_password(&serialized) {
                Ok(()) => Ok(true),
                Err(_) => Ok(false),
            },
            Err(_) => Ok(false),
        }
    }

    pub fn load_secret(&self, credential_key: &str) -> Option<StoredRemoteSecret> {
        if let Ok(entry) = Entry::new(KEYRING_SERVICE, credential_key) {
            if let Ok(raw) = entry.get_password() {
                if let Ok(parsed) = serde_json::from_str::<StoredRemoteSecret>(&raw) {
                    if let Ok(mut guard) = self.memory_fallback.lock() {
                        guard.insert(credential_key.to_string(), parsed.clone());
                    }
                    return Some(parsed);
                }
            }
        }

        self.memory_fallback
            .lock()
            .ok()
            .and_then(|guard| guard.get(credential_key).cloned())
    }

    pub fn has_secret(&self, credential_key: &str) -> bool {
        self.load_secret(credential_key).is_some()
    }

    pub fn delete_secret(&self, credential_key: &str) {
        if let Ok(mut guard) = self.memory_fallback.lock() {
            guard.remove(credential_key);
        }
        if let Ok(entry) = Entry::new(KEYRING_SERVICE, credential_key) {
            let _ = entry.delete_credential();
        }
    }
}

/// Strips embedded authentication secrets (Kaggle proxy JWTs, query `?token=`,
/// URL userinfo, etc.) before saving metadata to SQLite or surfacing URLs to logs/UI.
pub fn redact_url_secrets(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let Ok(mut parsed) = Url::parse(trimmed) else {
        return redact_text_secrets(trimmed);
    };

    if !parsed.username().is_empty() {
        let _ = parsed.set_username("***");
    }
    if parsed.password().is_some() {
        let _ = parsed.set_password(Some("***"));
    }

    // Redact Kaggle `/k/<kernel_id>/<jwt_or_secret>/proxy` path tokens.
    let segs: Vec<String> = parsed
        .path_segments()
        .map(|s| s.map(ToString::to_string).collect())
        .unwrap_or_default();
    if segs.len() >= 4 && segs[0] == "k" && segs[3] == "proxy" {
        let masked_path = format!("/k/{}/***/{}", segs[1], segs[3..].join("/"));
        parsed.set_path(&masked_path);
    }

    // Strip `?token=...` and `?auth=...` query parameters.
    let kept_pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .map(|(k, v)| {
            let lower = k.to_ascii_lowercase();
            if lower == "token"
                || lower == "auth"
                || lower == "secret"
                || lower == "key"
                || lower == "t"
            {
                (k.into_owned(), "***".to_string())
            } else {
                (k.into_owned(), v.into_owned())
            }
        })
        .collect();

    if kept_pairs.is_empty() {
        parsed.set_query(None);
    } else {
        let mut pairs = parsed.query_pairs_mut();
        pairs.clear();
        for (k, v) in kept_pairs {
            pairs.append_pair(&k, &v);
        }
    }

    parsed.to_string()
}

/// Redacts inline `?token=...`, `token <secret>`, `Bearer <jwt>`, and Kaggle `/k/<id>/<secret>/proxy`
/// substrings inside error messages before sending to frontend notifications/logs.
pub fn redact_text_secrets(input: &str) -> String {
    let mut out = input.to_string();

    // Redact `/k/<id>/<jwt>/proxy` segments.
    let mut result = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(idx) = rest.find("/k/") {
        result.push_str(&rest[..idx]);
        let after = &rest[idx + 3..];
        let mut parts = after.splitn(3, '/');
        if let (Some(kid), Some(tok), Some(tail)) = (parts.next(), parts.next(), parts.next()) {
            if !kid.is_empty() && !tok.is_empty() && tail.starts_with("proxy") {
                result.push_str(&format!("/k/{kid}/***/"));
                rest = tail;
                continue;
            }
        }
        result.push_str("/k/");
        rest = after;
    }
    result.push_str(rest);
    out = result;

    // Redact `token=...`
    for prefix in ["token=", "auth=", "Bearer ", "token "] {
        let mut rebuilt = String::with_capacity(out.len());
        let mut cursor = out.as_str();
        while let Some(pos) = cursor.find(prefix) {
            rebuilt.push_str(&cursor[..pos + prefix.len()]);
            let tail = &cursor[pos + prefix.len()..];
            let end = tail
                .find(|c: char| c.is_whitespace() || c == '&' || c == '"' || c == '\'' || c == ')')
                .unwrap_or(tail.len());
            if end > 0 {
                rebuilt.push_str("***");
            }
            cursor = &tail[end..];
        }
        rebuilt.push_str(cursor);
        out = rebuilt;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_kaggle_jwt_and_query_tokens() {
        let kaggle_url = "https://kkb-production.jupyter-proxy.kaggle.net/k/987654/eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.abc.def/proxy/?token=supersecret123";
        let masked = redact_url_secrets(kaggle_url);
        assert!(!masked.contains("eyJhbGci"));
        assert!(!masked.contains("supersecret123"));
        assert!(masked.contains("/k/987654/***/proxy/"));
        assert!(masked.contains("token=***"));
    }

    #[test]
    fn redacts_inline_secrets_in_errors() {
        let msg = "HTTP 403 connecting to https://kkb-production.jupyter-proxy.kaggle.net/k/111/secret_jwt_blob/proxy/api with Bearer my_secret_token";
        let masked = redact_text_secrets(msg);
        assert!(!masked.contains("secret_jwt_blob"));
        assert!(!masked.contains("my_secret_token"));
        assert!(masked.contains("***"));
    }
}

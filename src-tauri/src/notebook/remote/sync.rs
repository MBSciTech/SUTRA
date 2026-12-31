use crate::filesystem::path_guard::{canonicalize_clean, resolve_within_workspace};
use crate::notebook::remote::credentials::redact_text_secrets;
use crate::notebook::remote::protocol::encode_contents_api_path;
use crate::notebook::remote::types::{
    RemoteSyncConfig, RemoteTransferProgressEvent, SyncExecutionResult, SyncFailureItem,
    SyncItemDisposition, SyncManifestEntry, SyncPlanItem, SyncPlanResult,
};
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const DEFAULT_SYNC_EXCLUSIONS: &[&str] = &[
    ".git",
    ".venv",
    "venv",
    "node_modules",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".idea",
    ".vscode",
    "dist",
    "build",
    "target",
    ".DS_Store",
    "Thumbs.db",
];

pub fn default_exclusions_vec() -> Vec<String> {
    DEFAULT_SYNC_EXCLUSIONS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

pub fn sanitize_remote_relative_path(raw: &str) -> Result<String, String> {
    let normalized = raw.replace('\\', "/");
    let trimmed = normalized.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Err("Remote path must not be empty.".to_string());
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains('\0') || seg.contains(':') {
            return Err(format!("Unsafe remote path segment rejected: '{seg}'"));
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err("Remote path must not be empty.".to_string());
    }
    Ok(parts.join("/"))
}

pub fn normalize_rel_path(rel: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if s.contains('\0') {
                    return Err("Path contains invalid null character.".to_string());
                }
                parts.push(s.into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Path traversal or absolute path component is not allowed.".to_string());
            }
        }
    }
    if parts.is_empty() {
        return Err("Empty relative path.".to_string());
    }
    Ok(parts.join("/"))
}

pub fn matches_exclusion(rel_path: &str, exclusions: &[String]) -> Option<String> {
    let lower_path = rel_path.to_ascii_lowercase();
    let segments: Vec<&str> = lower_path.split('/').collect();
    for raw_pat in exclusions {
        let pat = raw_pat.trim().replace('\\', "/").to_ascii_lowercase();
        if pat.is_empty() {
            continue;
        }
        if let Some(ext) = pat.strip_prefix("*.") {
            if lower_path.ends_with(&format!(".{ext}")) {
                return Some(raw_pat.clone());
            }
        } else if pat.contains('/') {
            let trimmed = pat.trim_matches('/');
            if lower_path == trimmed || lower_path.starts_with(&format!("{trimmed}/")) {
                return Some(raw_pat.clone());
            }
        } else if segments.iter().any(|seg| *seg == pat) {
            return Some(raw_pat.clone());
        }
    }
    None
}

pub fn is_sensitive_filename(rel_path: &str) -> bool {
    let file_name = rel_path
        .rsplit('/')
        .next()
        .unwrap_or(rel_path)
        .to_ascii_lowercase();

    if file_name == ".env"
        || file_name.starts_with(".env.")
        || file_name == "kaggle.json"
        || file_name == ".npmrc"
        || file_name == ".pypirc"
        || file_name == ".netrc"
        || file_name.starts_with("id_rsa")
        || file_name.starts_with("id_ed25519")
        || file_name.starts_with("id_ecdsa")
    {
        return true;
    }

    for ext in [
        ".pem",
        ".key",
        ".p12",
        ".pfx",
        ".keystore",
        ".jks",
        ".token",
    ] {
        if file_name.ends_with(ext) {
            return true;
        }
    }

    file_name.contains("secret") || file_name.contains("credential")
}

pub fn to_lower_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

pub fn compute_file_sha256(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path)
        .map_err(|err| format!("Failed to open '{}' for hashing: {err}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|err| format!("Failed reading '{}': {err}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(to_lower_hex(digest.as_slice()))
}

fn collect_files_recursive(
    workspace_root: &Path,
    current_dir: &Path,
    exclusions: &[String],
    out: &mut Vec<(PathBuf, String, u64)>,
) -> Result<(), String> {
    let entries = fs::read_dir(current_dir).map_err(|err| {
        format!(
            "Unable to scan directory '{}': {err}",
            current_dir.display()
        )
    })?;

    for entry in entries.flatten() {
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            // Reject symlinks escaping workspace_root cleanly
            if canonicalize_clean(&path)
                .map(|resolved| !resolved.starts_with(workspace_root))
                .unwrap_or(true)
            {
                continue;
            }
        }
        let rel_raw = path
            .strip_prefix(workspace_root)
            .map_err(|_| "Selected path escapes workspace root.".to_string())?;
        let rel = normalize_rel_path(rel_raw)?;
        if matches_exclusion(&rel, exclusions).is_some() {
            continue;
        }
        if meta.is_dir() {
            collect_files_recursive(workspace_root, &path, exclusions, out)?;
        } else if meta.is_file() {
            out.push((path, rel, meta.len()));
        }
    }
    Ok(())
}

pub fn build_sync_plan(
    workspace_root: &str,
    config: &RemoteSyncConfig,
) -> Result<SyncPlanResult, String> {
    let canonical_root = canonicalize_clean(Path::new(workspace_root))?;
    let remote_base = sanitize_remote_relative_path(&config.remote_working_dir)?;
    let max_bytes = config.max_file_size_mb.max(1) * 1024 * 1024;
    let allow_sensitive: HashSet<String> = config
        .allow_sensitive_paths
        .iter()
        .map(|s| s.replace('\\', "/").to_ascii_lowercase())
        .collect();

    let mut discovered: Vec<(PathBuf, String, u64)> = Vec::new();
    let mut seen_rel = HashSet::new();

    for raw_sel in &config.selected_paths {
        let trimmed = raw_sel.trim();
        if trimmed.is_empty() {
            continue;
        }
        let target = if Path::new(trimmed).is_absolute() {
            PathBuf::from(trimmed)
        } else {
            canonical_root.join(trimmed)
        };
        let resolved = resolve_within_workspace(&canonical_root, &target.to_string_lossy(), true)?;
        let meta = fs::metadata(&resolved)
            .map_err(|err| format!("Unable to inspect '{}': {err}", resolved.display()))?;

        if meta.is_dir() {
            let mut sub_files = Vec::new();
            collect_files_recursive(
                &canonical_root,
                &resolved,
                &config.exclusions,
                &mut sub_files,
            )?;
            for item in sub_files {
                if seen_rel.insert(item.1.clone()) {
                    discovered.push(item);
                }
            }
        } else if meta.is_file() {
            let rel_raw = resolved
                .strip_prefix(&canonical_root)
                .map_err(|_| "Selected file escapes workspace root.".to_string())?;
            let rel = normalize_rel_path(rel_raw)?;
            if seen_rel.insert(rel.clone()) {
                discovered.push((resolved, rel, meta.len()));
            }
        }
    }

    discovered.sort_by(|a, b| a.1.cmp(&b.1));

    let mut items = Vec::with_capacity(discovered.len());
    let mut upload_count = 0usize;
    let mut upload_bytes = 0u64;
    let mut unchanged_count = 0usize;
    let mut excluded_count = 0usize;
    let mut sensitive_warnings = Vec::new();
    let mut oversized_items = Vec::new();

    for (abs_path, rel_path, size_bytes) in discovered {
        let remote_path = format!("{remote_base}/{rel_path}");
        let local_path_str = abs_path.to_string_lossy().into_owned();

        if let Some(pat) = matches_exclusion(&rel_path, &config.exclusions) {
            excluded_count += 1;
            items.push(SyncPlanItem {
                relative_path: rel_path,
                local_path: local_path_str,
                remote_path,
                size_bytes,
                sha256: None,
                disposition: SyncItemDisposition::Excluded,
                reason: format!("Excluded by rule '{pat}'"),
            });
            continue;
        }

        if is_sensitive_filename(&rel_path)
            && !allow_sensitive.contains(&rel_path.to_ascii_lowercase())
        {
            let warn_item = SyncPlanItem {
                relative_path: rel_path,
                local_path: local_path_str,
                remote_path,
                size_bytes,
                sha256: None,
                disposition: SyncItemDisposition::SensitiveBlocked,
                reason: "Sensitive credential/secret filename blocked by default. Explicitly allow only if intentional.".to_string(),
            };
            sensitive_warnings.push(warn_item.clone());
            items.push(warn_item);
            continue;
        }

        if size_bytes > max_bytes {
            let large_item = SyncPlanItem {
                relative_path: rel_path,
                local_path: local_path_str,
                remote_path,
                size_bytes,
                sha256: None,
                disposition: SyncItemDisposition::TooLarge,
                reason: format!(
                    "Exceeds {} MB single-file transfer limit ({} MB).",
                    config.max_file_size_mb,
                    size_bytes / (1024 * 1024)
                ),
            };
            oversized_items.push(large_item.clone());
            items.push(large_item);
            continue;
        }

        let sha = compute_file_sha256(&abs_path)?;
        if let Some(prev) = config.manifest.get(&rel_path) {
            if prev.sha256 == sha
                && prev.size_bytes == size_bytes
                && prev.remote_path == remote_path
            {
                unchanged_count += 1;
                items.push(SyncPlanItem {
                    relative_path: rel_path,
                    local_path: local_path_str,
                    remote_path,
                    size_bytes,
                    sha256: Some(sha),
                    disposition: SyncItemDisposition::SkipUnchanged,
                    reason: "Matches synced SHA-256 checksum.".to_string(),
                });
                continue;
            }
        }

        upload_count += 1;
        upload_bytes += size_bytes;
        items.push(SyncPlanItem {
            relative_path: rel_path,
            local_path: local_path_str,
            remote_path,
            size_bytes,
            sha256: Some(sha),
            disposition: SyncItemDisposition::Upload,
            reason: "Modified or new file.".to_string(),
        });
    }

    Ok(SyncPlanResult {
        total_files: items.len(),
        upload_count,
        upload_bytes,
        unchanged_count,
        excluded_count,
        sensitive_warnings,
        oversized_items,
        items,
    })
}

async fn ensure_remote_directories(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    remote_dir_paths: &[String],
    created_cache: &mut HashSet<String>,
) -> Result<(), String> {
    for dir in remote_dir_paths {
        let mut prefix = String::new();
        for seg in dir.split('/').filter(|s| !s.is_empty()) {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(seg);
            if !created_cache.insert(prefix.clone()) {
                continue;
            }
            let encoded = encode_contents_api_path(&prefix);
            let url = format!(
                "{}/api/contents/{encoded}",
                rest_base_url.trim_end_matches('/')
            );

            // Check if directory exists before creating to minimize 409 conflicts
            let mut get_req = http.get(&url).query(&[("content", "0")]);
            if let Some(tok) = auth_token {
                get_req = get_req.header("Authorization", format!("token {tok}"));
            }
            if let Ok(resp) = get_req.send().await {
                if resp.status().is_success() {
                    continue;
                }
            }

            let mut put_req = http
                .put(&url)
                .json(&serde_json::json!({ "type": "directory" }));
            if let Some(tok) = auth_token {
                put_req = put_req.header("Authorization", format!("token {tok}"));
            }
            let resp = put_req.send().await.map_err(|err| {
                redact_text_secrets(&format!("Failed creating remote folder '{prefix}': {err}"))
            })?;

            let status = resp.status();
            if !status.is_success() && status.as_u16() != 409 {
                let body = resp.text().await.unwrap_or_default();
                return Err(redact_text_secrets(&format!(
                    "Unable to create remote folder '{prefix}' (HTTP {status}): {body}"
                )));
            }
        }
    }
    Ok(())
}

pub async fn upload_file_to_remote_contents(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    local_file: &Path,
    remote_file_path: &str,
    created_dirs: &mut HashSet<String>,
) -> Result<(), String> {
    let clean_remote = sanitize_remote_relative_path(remote_file_path)?;
    if let Some((parent, _)) = clean_remote.rsplit_once('/') {
        ensure_remote_directories(
            http,
            rest_base_url,
            auth_token,
            &[parent.to_string()],
            created_dirs,
        )
        .await?;
    }

    let bytes = tokio::fs::read(local_file).await.map_err(|err| {
        format!(
            "Failed reading local file '{}': {err}",
            local_file.display()
        )
    })?;
    let b64 = BASE64_STANDARD.encode(&bytes);
    let encoded = encode_contents_api_path(&clean_remote);
    let url = format!(
        "{}/api/contents/{encoded}",
        rest_base_url.trim_end_matches('/')
    );
    let file_name = clean_remote.rsplit('/').next().unwrap_or(&clean_remote);

    let payload = serde_json::json!({
        "name": file_name,
        "type": "file",
        "format": "base64",
        "content": b64,
    });

    let mut last_err = String::new();
    for attempt in 0..3 {
        let mut req = http.put(&url).json(&payload);
        if let Some(tok) = auth_token {
            req = req.header("Authorization", format!("token {tok}"));
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return Ok(());
                }
                let body = resp.text().await.unwrap_or_default();
                last_err = redact_text_secrets(&format!(
                    "Remote upload failed for '{clean_remote}' (HTTP {status}): {body}"
                ));
                if status.as_u16() < 500 && status.as_u16() != 429 {
                    return Err(last_err);
                }
            }
            Err(err) => {
                last_err = redact_text_secrets(&format!(
                    "Network error uploading '{clean_remote}': {err}"
                ));
            }
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(250 * (attempt as u64 + 1))).await;
        }
    }

    Err(last_err)
}

pub async fn verify_remote_file_exists(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    remote_contents_path: &str,
) -> Result<bool, String> {
    let clean_remote = sanitize_remote_relative_path(remote_contents_path)?;
    let encoded = encode_contents_api_path(&clean_remote);
    let url = format!(
        "{}/api/contents/{encoded}",
        rest_base_url.trim_end_matches('/')
    );
    let mut req = http.get(&url).query(&[("content", "0")]);
    if let Some(tok) = auth_token {
        req = req.header("Authorization", format!("token {tok}"));
    }
    let resp = req.send().await.map_err(|err| {
        redact_text_secrets(&format!(
            "Failed verifying remote file '{clean_remote}': {err}"
        ))
    })?;
    Ok(resp.status().is_success())
}

pub struct SyncTransferCtx<'a> {
    pub http: &'a Client,
    pub rest_base_url: &'a str,
    pub auth_token: Option<&'a str>,
    pub transfer_id: &'a str,
    pub cancel_flag: &'a Arc<AtomicBool>,
}

pub async fn execute_sync_plan<F>(
    ctx: &SyncTransferCtx<'_>,
    plan: &SyncPlanResult,
    manifest: &mut HashMap<String, SyncManifestEntry>,
    mut on_progress: F,
) -> SyncExecutionResult
where
    F: FnMut(RemoteTransferProgressEvent),
{
    let upload_items: Vec<&SyncPlanItem> = plan
        .items
        .iter()
        .filter(|i| i.disposition == SyncItemDisposition::Upload)
        .collect();

    let total_files = upload_items.len();
    let total_bytes: u64 = upload_items.iter().map(|i| i.size_bytes).sum();
    let mut completed_files = 0usize;
    let mut uploaded_bytes = 0u64;
    let mut uploaded_files = Vec::new();
    let mut failed_files = Vec::new();
    let mut cancelled = false;
    let mut created_dirs = HashSet::new();

    for item in upload_items {
        if ctx.cancel_flag.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }

        on_progress(RemoteTransferProgressEvent {
            transfer_id: ctx.transfer_id.to_string(),
            direction: "upload".to_string(),
            status: "running".to_string(),
            current_file: Some(item.relative_path.clone()),
            completed_files,
            total_files,
            bytes_transferred: uploaded_bytes,
            total_bytes,
            message: None,
        });

        match upload_file_to_remote_contents(
            ctx.http,
            ctx.rest_base_url,
            ctx.auth_token,
            Path::new(&item.local_path),
            &item.remote_path,
            &mut created_dirs,
        )
        .await
        {
            Ok(()) => {
                completed_files += 1;
                uploaded_bytes += item.size_bytes;
                uploaded_files.push(item.relative_path.clone());
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                if let Some(ref sha) = item.sha256 {
                    manifest.insert(
                        item.relative_path.clone(),
                        SyncManifestEntry {
                            relative_path: item.relative_path.clone(),
                            remote_path: item.remote_path.clone(),
                            sha256: sha.clone(),
                            size_bytes: item.size_bytes,
                            synced_at: now,
                        },
                    );
                }
            }
            Err(err) => {
                completed_files += 1;
                failed_files.push(SyncFailureItem {
                    relative_path: item.relative_path.clone(),
                    error: err,
                });
            }
        }
    }

    let final_status = if cancelled {
        "cancelled"
    } else if !failed_files.is_empty() && uploaded_files.is_empty() {
        "failed"
    } else {
        "completed"
    };

    on_progress(RemoteTransferProgressEvent {
        transfer_id: ctx.transfer_id.to_string(),
        direction: "upload".to_string(),
        status: final_status.to_string(),
        current_file: None,
        completed_files,
        total_files,
        bytes_transferred: uploaded_bytes,
        total_bytes,
        message: None,
    });

    let completed_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    SyncExecutionResult {
        transfer_id: ctx.transfer_id.to_string(),
        uploaded_files,
        skipped_unchanged: plan.unchanged_count,
        failed_files,
        cancelled,
        total_bytes_uploaded: uploaded_bytes,
        completed_at,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_exclusions_sensitive_files_and_path_traversal() {
        assert!(sanitize_remote_relative_path("../escape.py").is_err());
        assert!(sanitize_remote_relative_path("C:\\secret.txt").is_err());
        assert_eq!(
            sanitize_remote_relative_path("/sutra-project/src/model.py").expect("clean"),
            "sutra-project/src/model.py"
        );

        let exclusions = default_exclusions_vec();
        assert!(matches_exclusion(".git/config", &exclusions).is_some());
        assert!(matches_exclusion("src/__pycache__/a.pyc", &exclusions).is_some());
        assert!(matches_exclusion("src/train.py", &exclusions).is_none());

        assert!(is_sensitive_filename(".env"));
        assert!(is_sensitive_filename("secrets/kaggle.json"));
        assert!(is_sensitive_filename("keys/deploy_key.pem"));
        assert!(!is_sensitive_filename("src/model.py"));
    }

    #[test]
    fn builds_incremental_sync_plan_skipping_unchanged_and_blocking_secrets() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sutra-sync-plan-{nanos}"));
        fs::create_dir_all(root.join("src")).expect("mkdir src");
        fs::create_dir_all(root.join("__pycache__")).expect("mkdir pycache");
        fs::write(root.join("src/train.py"), b"print('hi')").expect("write train.py");
        fs::write(root.join("__pycache__/train.pyc"), b"123").expect("write pyc");
        fs::write(root.join(".env"), b"SECRET=1").expect("write .env");

        let sha = compute_file_sha256(&root.join("src/train.py")).expect("sha");
        let mut manifest = HashMap::new();
        manifest.insert(
            "src/train.py".to_string(),
            SyncManifestEntry {
                relative_path: "src/train.py".to_string(),
                remote_path: "sutra-project/src/train.py".to_string(),
                sha256: sha,
                size_bytes: 11,
                synced_at: 1700000000,
            },
        );

        let config = RemoteSyncConfig {
            scope_key: root.to_string_lossy().into_owned(),
            profile_id: "kaggle:default".to_string(),
            remote_working_dir: "sutra-project".to_string(),
            selected_paths: vec!["src".to_string(), ".env".to_string()],
            exclusions: default_exclusions_vec(),
            max_file_size_mb: 50,
            auto_sync_notebook: true,
            paused: false,
            allow_sensitive_paths: vec![],
            last_synced_at: None,
            manifest,
        };

        let plan = build_sync_plan(&root.to_string_lossy(), &config).expect("plan");
        assert_eq!(plan.unchanged_count, 1);
        assert_eq!(plan.upload_count, 0);
        assert_eq!(plan.sensitive_warnings.len(), 1);
        assert_eq!(plan.sensitive_warnings[0].relative_path, ".env");

        let _ = fs::remove_dir_all(root);
    }
}

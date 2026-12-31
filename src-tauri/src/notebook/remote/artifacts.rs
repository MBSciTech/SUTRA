use crate::filesystem::path_guard::validate_entry_name;
use crate::notebook::remote::credentials::redact_text_secrets;
use crate::notebook::remote::protocol::encode_contents_api_path;
use crate::notebook::remote::sync::{sanitize_remote_relative_path, to_lower_hex};
use crate::notebook::remote::types::{
    ArtifactDownloadRequest, ArtifactDownloadResult, ConflictPolicy, DownloadedArtifactItem,
    RemoteArtifactSnapshotEntry, RemoteFileEntry, RemoteTransferProgressEvent, SyncFailureItem,
};
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine;
use futures_util::StreamExt;
use reqwest::Client;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

fn is_read_only_kaggle_input_path(clean_path: &str) -> bool {
    let lower = clean_path.trim_matches('/').to_ascii_lowercase();
    lower == "input"
        || lower.starts_with("input/")
        || lower == "kaggle/input"
        || lower.starts_with("kaggle/input/")
}

pub async fn list_remote_directory(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    remote_dir_path: &str,
) -> Result<Vec<RemoteFileEntry>, String> {
    let clean_dir = remote_dir_path
        .trim()
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();
    let encoded = if clean_dir.is_empty() {
        String::new()
    } else {
        encode_contents_api_path(&clean_dir)
    };
    let url = if encoded.is_empty() {
        format!("{}/api/contents", rest_base_url.trim_end_matches('/'))
    } else {
        format!(
            "{}/api/contents/{encoded}",
            rest_base_url.trim_end_matches('/')
        )
    };

    let mut req = http.get(&url).query(&[("content", "1")]);
    if let Some(tok) = auth_token {
        req = req.header("Authorization", format!("token {tok}"));
    }
    let resp = req.send().await.map_err(|err| {
        redact_text_secrets(&format!(
            "Failed listing remote directory '{clean_dir}': {err}"
        ))
    })?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(redact_text_secrets(&format!(
            "Unable to browse remote path '{clean_dir}' (HTTP {status}): {body}"
        )));
    }

    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Invalid remote contents JSON: {err}"))?;

    let items = val
        .get("content")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();

    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let path = item
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if name.is_empty() || path.is_empty() {
            continue;
        }
        let kind = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("file")
            .to_string();
        let size = item.get("size").and_then(|v| v.as_u64());
        let last_modified = item
            .get("last_modified")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        let is_input = is_read_only_kaggle_input_path(&path);
        let writable = !is_input
            && item
                .get("writable")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

        entries.push(RemoteFileEntry {
            name,
            path,
            kind,
            size,
            last_modified,
            writable,
            is_kaggle_input: is_input,
        });
    }

    entries.sort_by(|a, b| {
        let a_dir = a.kind == "directory";
        let b_dir = b.kind == "directory";
        b_dir.cmp(&a_dir).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });

    Ok(entries)
}

async fn collect_remote_files_recursive(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    remote_path: &str,
    out: &mut Vec<RemoteFileEntry>,
    depth: usize,
) -> Result<(), String> {
    if depth > 12 {
        return Err("Remote folder depth limit (12) exceeded.".to_string());
    }
    let clean = sanitize_remote_relative_path(remote_path)?;
    let encoded = encode_contents_api_path(&clean);
    let url = format!(
        "{}/api/contents/{encoded}",
        rest_base_url.trim_end_matches('/')
    );
    let mut req = http.get(&url).query(&[("content", "0")]);
    if let Some(tok) = auth_token {
        req = req.header("Authorization", format!("token {tok}"));
    }
    let resp = req.send().await.map_err(|err| {
        redact_text_secrets(&format!("Failed checking remote item '{clean}': {err}"))
    })?;
    if !resp.status().is_success() {
        return Err(format!(
            "Remote artifact missing or inaccessible: '{clean}' (HTTP {})",
            resp.status()
        ));
    }
    let meta: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Invalid remote metadata for '{clean}': {err}"))?;
    let kind = meta.get("type").and_then(|v| v.as_str()).unwrap_or("file");

    if kind == "directory" {
        let children = list_remote_directory(http, rest_base_url, auth_token, &clean).await?;
        for child in children {
            if child.kind == "directory" {
                Box::pin(collect_remote_files_recursive(
                    http,
                    rest_base_url,
                    auth_token,
                    &child.path,
                    out,
                    depth + 1,
                ))
                .await?;
            } else {
                out.push(child);
            }
        }
    } else {
        let name = meta
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| clean.rsplit('/').next().unwrap_or(&clean))
            .to_string();
        out.push(RemoteFileEntry {
            name,
            path: clean.clone(),
            kind: kind.to_string(),
            size: meta.get("size").and_then(|v| v.as_u64()),
            last_modified: meta
                .get("last_modified")
                .and_then(|v| v.as_str())
                .map(ToString::to_string),
            writable: !is_read_only_kaggle_input_path(&clean),
            is_kaggle_input: is_read_only_kaggle_input_path(&clean),
        });
    }

    Ok(())
}

pub fn resolve_local_destination_path(
    dest_dir: &Path,
    remote_path: &str,
    preserve_structure: bool,
    strip_prefix: Option<&str>,
) -> Result<PathBuf, String> {
    let clean_remote = sanitize_remote_relative_path(remote_path)?;
    let rel_str = if preserve_structure {
        if let Some(prefix) =
            strip_prefix.map(|s| s.trim().replace('\\', "/").trim_matches('/').to_string())
        {
            if !prefix.is_empty() && clean_remote.starts_with(&format!("{prefix}/")) {
                clean_remote[prefix.len() + 1..].to_string()
            } else {
                clean_remote.clone()
            }
        } else {
            clean_remote.clone()
        }
    } else {
        clean_remote
            .rsplit('/')
            .next()
            .unwrap_or(&clean_remote)
            .to_string()
    };

    let mut out = dest_dir.to_path_buf();
    for seg in rel_str.split('/').filter(|s| !s.is_empty()) {
        let valid = validate_entry_name(seg)?;
        out.push(valid);
    }
    Ok(out)
}

pub fn resolve_conflict_target(
    target: &Path,
    policy: ConflictPolicy,
) -> Option<(PathBuf, &'static str)> {
    if !target.exists() {
        return Some((target.to_path_buf(), "written"));
    }

    match policy {
        ConflictPolicy::Skip => None,
        ConflictPolicy::Replace => Some((target.to_path_buf(), "replaced")),
        ConflictPolicy::KeepBoth => {
            let parent = target.parent().unwrap_or_else(|| Path::new("."));
            let stem = target
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("artifact");
            let ext = target.extension().and_then(|e| e.to_str());
            for idx in 1..10000 {
                let candidate_name = match ext {
                    Some(e) if !e.is_empty() => format!("{stem} ({idx}).{e}"),
                    _ => format!("{stem} ({idx})"),
                };
                let candidate = parent.join(candidate_name);
                if !candidate.exists() {
                    return Some((candidate, "kept-both"));
                }
            }
            None
        }
    }
}

async fn stream_single_artifact_to_disk(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    remote_path: &str,
    dest_path: &Path,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<(u64, String), String> {
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|err| {
            format!(
                "Unable to create destination folder '{}': {err}",
                parent.display()
            )
        })?;
    }

    let clean_remote = sanitize_remote_relative_path(remote_path)?;
    let encoded = encode_contents_api_path(&clean_remote);
    let temp_path = dest_path.with_extension(format!(
        "{}.sutra-dl-tmp",
        dest_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("part")
    ));

    // Prefer `/files/<path>` streaming binary endpoint to avoid base64 overhead on large models.
    let files_url = format!("{}/files/{encoded}", rest_base_url.trim_end_matches('/'));
    let mut files_req = http.get(&files_url);
    if let Some(tok) = auth_token {
        files_req = files_req.header("Authorization", format!("token {tok}"));
    }

    if let Ok(resp) = files_req.send().await {
        if resp.status().is_success() {
            let expected_len = resp.content_length();
            let mut stream = resp.bytes_stream();
            let mut file = tokio::fs::File::create(&temp_path).await.map_err(|err| {
                format!(
                    "Failed creating local file '{}': {err}",
                    temp_path.display()
                )
            })?;
            let mut hasher = Sha256::new();
            let mut written: u64 = 0;

            while let Some(chunk_res) = stream.next().await {
                if cancel_flag.load(Ordering::Relaxed) {
                    let _ = tokio::fs::remove_file(&temp_path).await;
                    return Err("Download cancelled by user.".to_string());
                }
                let chunk = match chunk_res {
                    Ok(c) => c,
                    Err(err) => {
                        let _ = tokio::fs::remove_file(&temp_path).await;
                        return Err(redact_text_secrets(&format!(
                            "Interrupted download of '{clean_remote}': {err}"
                        )));
                    }
                };
                hasher.update(&chunk);
                if let Err(err) = file.write_all(&chunk).await {
                    let _ = tokio::fs::remove_file(&temp_path).await;
                    return Err(format!(
                        "Failed writing local artifact '{}': {err}",
                        dest_path.display()
                    ));
                }
                written += chunk.len() as u64;
            }
            if let Err(err) = file.flush().await {
                let _ = tokio::fs::remove_file(&temp_path).await;
                return Err(format!("Failed flushing local artifact: {err}"));
            }
            drop(file);

            if let Some(expected) = expected_len {
                if written != expected {
                    let _ = tokio::fs::remove_file(&temp_path).await;
                    return Err(format!(
                        "Artifact size verification failed for '{clean_remote}': expected {expected} bytes, received {written}."
                    ));
                }
            }

            if dest_path.exists() {
                let _ = tokio::fs::remove_file(dest_path).await;
            }
            tokio::fs::rename(&temp_path, dest_path)
                .await
                .map_err(|err| {
                    format!(
                        "Failed finalizing local artifact '{}': {err}",
                        dest_path.display()
                    )
                })?;

            let digest = hasher.finalize();
            return Ok((written, to_lower_hex(digest.as_slice())));
        }
    }

    // Fallback to standard Jupyter `/api/contents/<path>?content=1` if `/files/` is blocked by proxy.
    let contents_url = format!(
        "{}/api/contents/{encoded}",
        rest_base_url.trim_end_matches('/')
    );
    let mut contents_req = http.get(&contents_url).query(&[("content", "1")]);
    if let Some(tok) = auth_token {
        contents_req = contents_req.header("Authorization", format!("token {tok}"));
    }

    let resp = contents_req.send().await.map_err(|err| {
        redact_text_secrets(&format!("Failed downloading '{clean_remote}': {err}"))
    })?;
    if !resp.status().is_success() {
        return Err(redact_text_secrets(&format!(
            "Failed downloading '{clean_remote}' (HTTP {})",
            resp.status()
        )));
    }
    let val: serde_json::Value = resp
        .json()
        .await
        .map_err(|err| format!("Invalid contents payload for '{clean_remote}': {err}"))?;
    let format = val.get("format").and_then(|v| v.as_str()).unwrap_or("text");
    let content_str = val.get("content").and_then(|v| v.as_str()).ok_or_else(|| {
        format!("Remote item '{clean_remote}' did not return downloadable content.")
    })?;

    let decoded_bytes = if format == "base64" {
        BASE64_STANDARD
            .decode(content_str.trim())
            .map_err(|err| format!("Failed decoding base64 artifact '{clean_remote}': {err}"))?
    } else {
        content_str.as_bytes().to_vec()
    };

    let mut hasher = Sha256::new();
    hasher.update(&decoded_bytes);
    let digest = hasher.finalize();
    let sha = to_lower_hex(digest.as_slice());
    let len = decoded_bytes.len() as u64;

    tokio::fs::write(&temp_path, &decoded_bytes)
        .await
        .map_err(|err| format!("Failed writing artifact '{}': {err}", dest_path.display()))?;
    if dest_path.exists() {
        let _ = tokio::fs::remove_file(dest_path).await;
    }
    tokio::fs::rename(&temp_path, dest_path)
        .await
        .map_err(|err| format!("Failed placing artifact '{}': {err}", dest_path.display()))?;

    Ok((len, sha))
}

pub async fn download_artifacts<F>(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    transfer_id: &str,
    request: &ArtifactDownloadRequest,
    cancel_flag: &Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<ArtifactDownloadResult, String>
where
    F: FnMut(RemoteTransferProgressEvent),
{
    let dest_root = PathBuf::from(request.local_destination_dir.trim());
    tokio::fs::create_dir_all(&dest_root).await.map_err(|err| {
        format!(
            "Failed creating local destination directory '{}': {err}",
            dest_root.display()
        )
    })?;

    let mut resolved_files = Vec::new();
    for raw in &request.remote_paths {
        if cancel_flag.load(Ordering::Relaxed) {
            return Ok(ArtifactDownloadResult {
                transfer_id: transfer_id.to_string(),
                items: vec![],
                failed: vec![],
                cancelled: true,
                total_bytes_downloaded: 0,
            });
        }
        collect_remote_files_recursive(
            http,
            rest_base_url,
            auth_token,
            raw,
            &mut resolved_files,
            0,
        )
        .await?;
    }

    let total_files = resolved_files.len();
    let total_bytes: u64 = resolved_files.iter().filter_map(|f| f.size).sum();
    let mut completed_files = 0usize;
    let mut downloaded_bytes = 0u64;
    let mut items = Vec::new();
    let mut failed = Vec::new();
    let mut cancelled = false;

    for entry in resolved_files {
        if cancel_flag.load(Ordering::Relaxed) {
            cancelled = true;
            break;
        }

        on_progress(RemoteTransferProgressEvent {
            transfer_id: transfer_id.to_string(),
            direction: "download".to_string(),
            status: "running".to_string(),
            current_file: Some(entry.path.clone()),
            completed_files,
            total_files,
            bytes_transferred: downloaded_bytes,
            total_bytes,
            message: None,
        });

        let planned_target = resolve_local_destination_path(
            &dest_root,
            &entry.path,
            request.preserve_structure,
            request.remote_base_strip.as_deref(),
        )?;

        let Some((final_target, resolution)) =
            resolve_conflict_target(&planned_target, request.conflict_policy)
        else {
            completed_files += 1;
            items.push(DownloadedArtifactItem {
                remote_path: entry.path,
                local_path: planned_target.to_string_lossy().into_owned(),
                size_bytes: 0,
                sha256: String::new(),
                resolution: "skipped".to_string(),
            });
            continue;
        };

        match stream_single_artifact_to_disk(
            http,
            rest_base_url,
            auth_token,
            &entry.path,
            &final_target,
            cancel_flag,
        )
        .await
        {
            Ok((size_bytes, sha256)) => {
                completed_files += 1;
                downloaded_bytes += size_bytes;
                items.push(DownloadedArtifactItem {
                    remote_path: entry.path,
                    local_path: final_target.to_string_lossy().into_owned(),
                    size_bytes,
                    sha256,
                    resolution: resolution.to_string(),
                });
            }
            Err(err) => {
                if cancel_flag.load(Ordering::Relaxed) {
                    cancelled = true;
                    break;
                }
                completed_files += 1;
                failed.push(SyncFailureItem {
                    relative_path: entry.path,
                    error: err,
                });
            }
        }
    }

    on_progress(RemoteTransferProgressEvent {
        transfer_id: transfer_id.to_string(),
        direction: "download".to_string(),
        status: if cancelled {
            "cancelled".to_string()
        } else {
            "completed".to_string()
        },
        current_file: None,
        completed_files,
        total_files,
        bytes_transferred: downloaded_bytes,
        total_bytes,
        message: None,
    });

    Ok(ArtifactDownloadResult {
        transfer_id: transfer_id.to_string(),
        items,
        failed,
        cancelled,
        total_bytes_downloaded: downloaded_bytes,
    })
}

fn should_skip_artifact_scan_segment(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "input"
            | ".git"
            | ".venv"
            | "venv"
            | "node_modules"
            | "__pycache__"
            | ".ipynb_checkpoints"
            | ".cache"
            | "tmp"
            | ".pytest_cache"
            | "wandb"
    ) || lower.ends_with(".tmp")
}

#[allow(clippy::too_many_arguments)]
async fn scan_snapshot_dir(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    remote_dir: &str,
    depth: usize,
    max_depth: usize,
    out: &mut Vec<RemoteArtifactSnapshotEntry>,
    seen: &mut std::collections::HashSet<String>,
) {
    if depth > max_depth || out.len() >= 1500 {
        return;
    }
    let Ok(entries) = list_remote_directory(http, rest_base_url, auth_token, remote_dir).await
    else {
        return;
    };
    for entry in entries {
        if entry.is_kaggle_input || should_skip_artifact_scan_segment(&entry.name) {
            continue;
        }
        if entry.kind == "directory" {
            Box::pin(scan_snapshot_dir(
                http,
                rest_base_url,
                auth_token,
                &entry.path,
                depth + 1,
                max_depth,
                out,
                seen,
            ))
            .await;
        } else if seen.insert(entry.path.clone()) {
            out.push(RemoteArtifactSnapshotEntry {
                path: entry.path,
                kind: entry.kind,
                size: entry.size,
                last_modified: entry.last_modified,
            });
        }
    }
}

pub async fn snapshot_remote_directories(
    http: &Client,
    rest_base_url: &str,
    auth_token: Option<&str>,
    scan_roots: &[String],
) -> Vec<RemoteArtifactSnapshotEntry> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for root in scan_roots {
        scan_snapshot_dir(
            http,
            rest_base_url,
            auth_token,
            root,
            0,
            3,
            &mut out,
            &mut seen,
        )
        .await;
    }
    out
}

pub fn detect_changed_artifacts(
    before: &[RemoteArtifactSnapshotEntry],
    after: &[RemoteArtifactSnapshotEntry],
    ignored_remote_contents_paths: &std::collections::HashSet<String>,
) -> Vec<RemoteFileEntry> {
    let mut prev_by_path: std::collections::HashMap<&str, &RemoteArtifactSnapshotEntry> =
        std::collections::HashMap::new();
    for item in before {
        prev_by_path.insert(item.path.as_str(), item);
    }

    let mut changed = Vec::new();
    for item in after {
        let norm_path = item.path.trim_matches('/').to_string();
        if ignored_remote_contents_paths.contains(&norm_path)
            || is_read_only_kaggle_input_path(&norm_path)
        {
            continue;
        }
        let is_new_or_modified = match prev_by_path.get(item.path.as_str()) {
            None => true,
            Some(prev) => prev.size != item.size || prev.last_modified != item.last_modified,
        };
        if is_new_or_modified {
            let name = item
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&item.path)
                .to_string();
            changed.push(RemoteFileEntry {
                name,
                path: item.path.clone(),
                kind: item.kind.clone(),
                size: item.size,
                last_modified: item.last_modified.clone(),
                writable: true,
                is_kaggle_input: false,
            });
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn resolves_conflicts_and_rejects_local_path_traversal() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-artifacts-{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");

        assert!(resolve_local_destination_path(&dir, "../evil.pt", true, None).is_err());
        let ok_target = resolve_local_destination_path(&dir, "outputs/model.pt", true, None)
            .expect("valid destination");
        assert!(ok_target.ends_with(Path::new("outputs").join("model.pt")));

        let existing = dir.join("weights.pt");
        fs::write(&existing, b"v1").expect("write existing");
        assert!(resolve_conflict_target(&existing, ConflictPolicy::Skip).is_none());
        let (_, rep) =
            resolve_conflict_target(&existing, ConflictPolicy::Replace).expect("replace");
        assert_eq!(rep, "replaced");
        let (renamed, kept) =
            resolve_conflict_target(&existing, ConflictPolicy::KeepBoth).expect("keep-both");
        assert_eq!(kept, "kept-both");
        assert!(renamed
            .file_name()
            .unwrap()
            .to_string_lossy()
            .contains("(1)"));

        let _ = fs::remove_dir_all(dir);
    }
}

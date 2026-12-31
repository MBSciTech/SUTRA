use crate::filesystem::path_guard::canonicalize_clean;
use crate::notebook::remote::path_transform::{
    is_explicit_relative_dot_path, is_file_api_call_context, is_known_file_extension,
    is_posix_absolute_path, is_unc_path, is_windows_drive_path, scan_python_path_candidates,
    PythonStringToken,
};
use crate::notebook::remote::sync::{
    compute_file_sha256, is_sensitive_filename, matches_exclusion, sanitize_remote_relative_path,
};
use crate::notebook::remote::types::{
    DetectedPathReference, LargeFileApprovalPrompt, PathReferenceStatus, RemoteAutoSyncPreferences,
    RemotePathMapping, SyncManifestEntry, TrustApprovalPrompt, TrustedLocalRoot,
};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ResolvedAllowedRoot {
    pub root_path: PathBuf,
    pub remote_subdir: String,
    #[allow(dead_code)]
    pub is_workspace: bool,
}

#[derive(Debug, Clone)]
pub struct UploadTaskItem {
    pub local_file: PathBuf,
    pub remote_contents_path: String,
    pub remote_fs_path: String,
    pub relative_key: String,
    pub sha256: String,
    pub size_bytes: u64,
    #[cfg_attr(not(test), allow(dead_code))]
    pub change_state: String,
}

#[derive(Debug, Clone)]
pub struct PlannedCellExecution {
    pub ready_to_sync: bool,
    pub references: Vec<DetectedPathReference>,
    pub literal_replacements: Vec<(usize, usize, String)>,
    pub upload_tasks: Vec<UploadTaskItem>,
    pub reused_count: usize,
    pub needs_trust_roots: Vec<TrustApprovalPrompt>,
    pub needs_sensitive_paths: Vec<DetectedPathReference>,
    pub needs_large_confirm: Vec<LargeFileApprovalPrompt>,
    pub warnings: Vec<String>,
    pub error_message: Option<String>,
}

pub fn normalize_key_for_os(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    #[cfg(windows)]
    {
        s.to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        s
    }
}

pub fn is_within_root_path(root: &Path, candidate: &Path) -> bool {
    #[cfg(windows)]
    {
        let root_norm = root
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        let cand_norm = candidate
            .to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase();
        cand_norm == root_norm || cand_norm.starts_with(&format!("{root_norm}\\"))
    }
    #[cfg(not(windows))]
    {
        candidate == root || candidate.starts_with(root)
    }
}

pub fn sanitize_slug(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '_');
    if trimmed.is_empty() {
        "project".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn compute_unique_remote_subdir(
    root_path: &Path,
    existing_subdirs: &HashSet<String>,
) -> String {
    let base_name = root_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("external");
    let slug = sanitize_slug(base_name);
    if !existing_subdirs.contains(&slug) {
        return slug;
    }
    let mut hasher = Sha256::new();
    hasher.update(normalize_key_for_os(root_path).as_bytes());
    let digest = hasher.finalize();
    format!("{slug}-{:02x}{:02x}", digest[0], digest[1])
}

/// Converts a Jupyter Contents API relative path (e.g. `working/sutra-project/RDD/models/m.pt`)
/// into the container Python filesystem path (e.g. `/kaggle/working/sutra-project/RDD/models/m.pt`).
pub fn remote_contents_to_fs_path(remote_contents_path: &str, remote_cwd: Option<&str>) -> String {
    let clean = remote_contents_path
        .replace('\\', "/")
        .trim_matches('/')
        .to_string();

    if let Some(cwd_raw) = remote_cwd {
        let cwd = cwd_raw.replace('\\', "/").trim_end_matches('/').to_string();
        if !cwd.is_empty() {
            if cwd.ends_with("/working") {
                if clean == "working" {
                    return cwd;
                }
                if let Some(rest) = clean.strip_prefix("working/") {
                    return format!("{cwd}/{rest}");
                }
            }
            if clean.is_empty() {
                return cwd;
            }
            return format!("{cwd}/{clean}");
        }
    }

    if clean == "working" || clean.starts_with("working/") {
        format!("/kaggle/{clean}")
    } else if clean.is_empty() {
        "/kaggle/working".to_string()
    } else {
        format!("/kaggle/working/{clean}")
    }
}

fn format_missing_path_error(raw_candidate: &str, checked_hint: &str) -> String {
    format!(
        "SUTRA could not resolve a local file:\n\n{raw_candidate}\n\n{checked_hint}\n\nCheck the path or approve its containing directory."
    )
}

fn path_to_posix_rel(base: &Path, target: &Path) -> Result<String, String> {
    let rel = target.strip_prefix(base).map_err(|_| {
        format!(
            "Path '{}' is not inside root '{}'",
            target.display(),
            base.display()
        )
    })?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => parts.push(seg.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err("Unsafe path component in resolved relative path.".to_string());
            }
        }
    }
    Ok(parts.join("/"))
}

fn has_parent_traversal_escape(raw: &str) -> bool {
    let mut depth = 0i32;
    for seg in raw.replace('\\', "/").split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                depth -= 1;
                if depth < 0 {
                    return true;
                }
            }
            _ => depth += 1,
        }
    }
    false
}

/// Validates symlink safety: checks that no path segment or symlink target escapes permitted roots.
fn validate_symlink_and_canonicalize(
    candidate: &Path,
    allowed_roots: &[ResolvedAllowedRoot],
) -> Result<(PathBuf, Option<usize>), String> {
    // Reject non-existent cleanly at caller before invoking this, or handle symlink metadata error
    let meta = fs::symlink_metadata(candidate)
        .map_err(|err| format!("Unable to inspect '{}': {err}", candidate.display()))?;
    let canonical = canonicalize_clean(candidate)?;

    let matching_root_idx = find_matching_root_index(&canonical, allowed_roots);

    if meta.file_type().is_symlink() && matching_root_idx.is_none() {
        return Err(format!(
            "Access denied: symlink '{}' points outside your workspace and trusted folders ('{}').",
            candidate.display(),
            canonical.display()
        ));
    }

    Ok((canonical, matching_root_idx))
}

fn find_matching_root_index(
    canonical_target: &Path,
    allowed_roots: &[ResolvedAllowedRoot],
) -> Option<usize> {
    // Prefer longest/most specific matching root so nested roots map cleanly
    let mut best: Option<(usize, usize)> = None;
    for (idx, root) in allowed_roots.iter().enumerate() {
        if is_within_root_path(&root.root_path, canonical_target) {
            let depth = root.root_path.components().count();
            if best.map(|(_, d)| depth > d).unwrap_or(true) {
                best = Some((idx, depth));
            }
        }
    }
    best.map(|(i, _)| i)
}

fn is_too_broad_root(path: &Path) -> bool {
    let comp_count = path.components().count();
    if comp_count <= 2 {
        // e.g. `/` or `/Users` or `C:\` or `C:\Users`
        return true;
    }
    let norm = normalize_key_for_os(path);
    if comp_count == 3
        && (norm.starts_with("/home/") || norm.starts_with("/users/") || norm.contains(":/users/"))
    {
        // Avoid trusting entire user home folder unless there is no deeper folder
        return true;
    }
    false
}

fn suggest_containing_root_for_paths(external_paths: &[PathBuf]) -> PathBuf {
    let parents: Vec<PathBuf> = external_paths
        .iter()
        .map(|p| {
            if p.is_dir() {
                p.clone()
            } else {
                p.parent().unwrap_or(p).to_path_buf()
            }
        })
        .collect();

    if parents.len() >= 2 {
        // Find deepest common ancestor across external parents
        let first_comps: Vec<Component<'_>> = parents[0].components().collect();
        let mut common_len = first_comps.len();
        for p in &parents[1..] {
            let comps: Vec<Component<'_>> = p.components().collect();
            let mut matched = 0usize;
            while matched < common_len && matched < comps.len() {
                let eq = {
                    #[cfg(windows)]
                    {
                        first_comps[matched]
                            .as_os_str()
                            .to_string_lossy()
                            .eq_ignore_ascii_case(&comps[matched].as_os_str().to_string_lossy())
                    }
                    #[cfg(not(windows))]
                    {
                        first_comps[matched] == comps[matched]
                    }
                };
                if !eq {
                    break;
                }
                matched += 1;
            }
            common_len = matched;
        }
        let mut common = PathBuf::new();
        for c in first_comps.into_iter().take(common_len) {
            common.push(c.as_os_str());
        }
        if !is_too_broad_root(&common) {
            return common;
        }
    }

    parents
        .into_iter()
        .next()
        .unwrap_or_else(|| PathBuf::from("."))
}

fn build_allowed_roots(
    workspace_root: Option<&str>,
    trusted_roots: &[TrustedLocalRoot],
    session_approved_roots: &[String],
) -> Vec<ResolvedAllowedRoot> {
    let mut allowed = Vec::new();
    let mut used_subdirs: HashSet<String> = HashSet::new();
    let mut seen_roots: HashSet<String> = HashSet::new();

    if let Some(ws) = workspace_root {
        if let Ok(canon_ws) = canonicalize_clean(Path::new(ws)) {
            let slug = compute_unique_remote_subdir(&canon_ws, &used_subdirs);
            used_subdirs.insert(slug.clone());
            seen_roots.insert(normalize_key_for_os(&canon_ws));
            allowed.push(ResolvedAllowedRoot {
                root_path: canon_ws,
                remote_subdir: slug,
                is_workspace: true,
            });
        }
    }

    for tr in trusted_roots {
        if let Ok(canon) = canonicalize_clean(Path::new(&tr.root_path)) {
            let key = normalize_key_for_os(&canon);
            if seen_roots.insert(key) {
                let subdir = if tr.remote_subdir.trim().is_empty()
                    || used_subdirs.contains(&tr.remote_subdir)
                {
                    compute_unique_remote_subdir(&canon, &used_subdirs)
                } else {
                    sanitize_slug(&tr.remote_subdir)
                };
                used_subdirs.insert(subdir.clone());
                allowed.push(ResolvedAllowedRoot {
                    root_path: canon,
                    remote_subdir: subdir,
                    is_workspace: false,
                });
            }
        }
    }

    for raw in session_approved_roots {
        if let Ok(canon) = canonicalize_clean(Path::new(raw)) {
            let key = normalize_key_for_os(&canon);
            if seen_roots.insert(key) {
                let subdir = compute_unique_remote_subdir(&canon, &used_subdirs);
                used_subdirs.insert(subdir.clone());
                allowed.push(ResolvedAllowedRoot {
                    root_path: canon,
                    remote_subdir: subdir,
                    is_workspace: false,
                });
            }
        }
    }

    allowed
}

enum CandidateLookup {
    Resolved {
        canonical: PathBuf,
        root_idx: Option<usize>,
    },
    Missing {
        explicit_error: Option<String>,
    },
    RejectedSecurity(String),
}

fn resolve_candidate_token(
    token: &PythonStringToken,
    workspace_root: Option<&Path>,
    notebook_dir: Option<&Path>,
    allowed_roots: &[ResolvedAllowedRoot],
) -> CandidateLookup {
    let raw = token.value.trim();
    let explicit_abs =
        is_windows_drive_path(raw) || is_unc_path(raw) || is_posix_absolute_path(raw);
    let explicit_rel = is_explicit_relative_dot_path(raw);
    let strong_hint = explicit_abs
        || explicit_rel
        || is_known_file_extension(raw)
        || is_file_api_call_context(token.call_context.as_deref());

    if explicit_abs {
        let p = PathBuf::from(raw);
        if fs::symlink_metadata(&p).is_err() {
            return CandidateLookup::Missing {
                explicit_error: Some(format_missing_path_error(
                    raw,
                    "The file or directory does not exist locally on this computer.",
                )),
            };
        }
        return match validate_symlink_and_canonicalize(&p, allowed_roots) {
            Ok((canonical, root_idx)) => {
                // Also reject symlinks whose target escapes permitted roots even if raw parent was permitted!
                if fs::symlink_metadata(&p)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
                    && root_idx.is_none()
                {
                    CandidateLookup::RejectedSecurity(format!(
                        "Access denied: symbolic link '{raw}' resolves outside allowed folders."
                    ))
                } else {
                    CandidateLookup::Resolved {
                        canonical,
                        root_idx,
                    }
                }
            }
            Err(err) => CandidateLookup::RejectedSecurity(err),
        };
    }

    // Relative path resolution order:
    // 1. Notebook directory (if available)
    // 2. Workspace root (if available and differs)
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Some(nb) = notebook_dir {
        bases.push(nb.to_path_buf());
    }
    if let Some(ws) = workspace_root {
        if !bases
            .iter()
            .any(|b| normalize_key_for_os(b) == normalize_key_for_os(ws))
        {
            bases.push(ws.to_path_buf());
        }
    }

    if bases.is_empty() && has_parent_traversal_escape(raw) {
        return CandidateLookup::RejectedSecurity(format!(
            "Path traversal ('{raw}') cannot be resolved without an open workspace or saved notebook directory."
        ));
    }

    for base in &bases {
        let joined = base.join(raw);
        if fs::symlink_metadata(&joined).is_ok() {
            match validate_symlink_and_canonicalize(&joined, allowed_roots) {
                Ok((canonical, root_idx)) => {
                    if root_idx.is_none() {
                        // Resolved outside workspace and trusted roots (e.g. via `../` or symlink escape!)
                        if let Some(ws) = workspace_root {
                            if !is_within_root_path(ws, &canonical)
                                && has_parent_traversal_escape(raw)
                            {
                                return CandidateLookup::RejectedSecurity(format!(
                                    "Access denied: relative path '{raw}' traverses outside allowed roots to '{}'.",
                                    canonical.display()
                                ));
                            }
                        }
                        if fs::symlink_metadata(&joined)
                            .map(|m| m.file_type().is_symlink())
                            .unwrap_or(false)
                        {
                            return CandidateLookup::RejectedSecurity(format!(
                                "Access denied: symbolic link '{raw}' points outside allowed roots."
                            ));
                        }
                    }
                    return CandidateLookup::Resolved {
                        canonical,
                        root_idx,
                    };
                }
                Err(err) => return CandidateLookup::RejectedSecurity(err),
            }
        }
    }

    if strong_hint {
        let checked = if bases.is_empty() {
            "No open workspace or saved notebook directory is available to resolve this relative path.".to_string()
        } else {
            let list: Vec<String> = bases.iter().map(|b| format!("'{}'", b.display())).collect();
            format!("Checked relative to: {}.", list.join(" and "))
        };
        CandidateLookup::Missing {
            explicit_error: Some(format_missing_path_error(raw, &checked)),
        }
    } else {
        // Non-explicit string literal like "foo/bar" that does not exist on disk -> leave untouched!
        CandidateLookup::Missing {
            explicit_error: None,
        }
    }
}

fn collect_directory_files(
    dir_root: &Path,
    allowed_root: &ResolvedAllowedRoot,
    exclusions: &[String],
    out: &mut Vec<(PathBuf, u64)>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir_root)
        .map_err(|err| format!("Unable to scan directory '{}': {err}", dir_root.display()))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            let Ok(target) = canonicalize_clean(&path) else {
                continue;
            };
            if !is_within_root_path(&allowed_root.root_path, &target) {
                continue;
            }
        }
        let Ok(rel) = path_to_posix_rel(&allowed_root.root_path, &path) else {
            continue;
        };
        if matches_exclusion(&rel, exclusions).is_some() {
            continue;
        }
        if meta.is_dir() {
            collect_directory_files(&path, allowed_root, exclusions, out)?;
        } else if meta.is_file() {
            out.push((path, meta.len()));
        }
    }
    Ok(())
}

pub fn now_unix_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
pub fn plan_transparent_cell_execution(
    source: &str,
    workspace_root: Option<&str>,
    notebook_dir: Option<&str>,
    remote_working_dir: &str,
    remote_cwd: Option<&str>,
    trusted_roots: &[TrustedLocalRoot],
    session_approved_roots: &[String],
    approved_sensitive_paths: &[String],
    approved_large_paths: &[String],
    existing_mappings: &[RemotePathMapping],
    sync_manifest: &HashMap<String, SyncManifestEntry>,
    prefs: &RemoteAutoSyncPreferences,
) -> Result<PlannedCellExecution, String> {
    let remote_base = sanitize_remote_relative_path(remote_working_dir)?;
    let ws_canon = workspace_root
        .map(Path::new)
        .and_then(|p| canonicalize_clean(p).ok());
    let nb_canon = notebook_dir
        .map(Path::new)
        .and_then(|p| canonicalize_clean(p).ok());

    let allowed_roots = build_allowed_roots(workspace_root, trusted_roots, session_approved_roots);
    let scan = scan_python_path_candidates(source);

    let approved_sensitive_set: HashSet<String> = approved_sensitive_paths
        .iter()
        .map(|p| normalize_key_for_os(Path::new(p)))
        .collect();
    let approved_large_set: HashSet<String> = approved_large_paths
        .iter()
        .map(|p| normalize_key_for_os(Path::new(p)))
        .collect();

    let mut mapping_by_local: HashMap<String, &RemotePathMapping> = HashMap::new();
    for m in existing_mappings {
        mapping_by_local.insert(normalize_key_for_os(Path::new(&m.local_path)), m);
    }

    let mut references: Vec<DetectedPathReference> = Vec::new();
    let mut literal_replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut upload_tasks: Vec<UploadTaskItem> = Vec::new();
    let mut seen_upload_keys: HashSet<String> = HashSet::new();
    let mut external_untrusted: Vec<(PathBuf, usize)> = Vec::new(); // (canonical, ref_index)
    let mut needs_sensitive: Vec<DetectedPathReference> = Vec::new();
    let mut needs_large: Vec<LargeFileApprovalPrompt> = Vec::new();
    let mut reused_count = 0usize;
    let mut first_error: Option<String> = None;

    for token in &scan.candidates {
        match resolve_candidate_token(
            token,
            ws_canon.as_deref(),
            nb_canon.as_deref(),
            &allowed_roots,
        ) {
            CandidateLookup::Missing { explicit_error } => {
                if let Some(err_msg) = explicit_error {
                    if first_error.is_none() {
                        first_error = Some(err_msg.clone());
                    }
                    references.push(DetectedPathReference {
                        original_text: token.value.clone(),
                        local_path: token.value.clone(),
                        remote_path: String::new(),
                        remote_contents_path: String::new(),
                        kind: "file".to_string(),
                        size_bytes: 0,
                        sha256: None,
                        status: PathReferenceStatus::Missing,
                        change_state: "missing".to_string(),
                        last_synced_at: None,
                        line_number: token.line_number,
                        error: Some(err_msg),
                    });
                }
            }
            CandidateLookup::RejectedSecurity(err_msg) => {
                if first_error.is_none() {
                    first_error = Some(err_msg.clone());
                }
                references.push(DetectedPathReference {
                    original_text: token.value.clone(),
                    local_path: token.value.clone(),
                    remote_path: String::new(),
                    remote_contents_path: String::new(),
                    kind: "file".to_string(),
                    size_bytes: 0,
                    sha256: None,
                    status: PathReferenceStatus::Failed,
                    change_state: "blocked".to_string(),
                    last_synced_at: None,
                    line_number: token.line_number,
                    error: Some(err_msg),
                });
            }
            CandidateLookup::Resolved {
                canonical,
                root_idx,
            } => {
                let Some(idx) = root_idx else {
                    let ref_idx = references.len();
                    let kind = if canonical.is_dir() {
                        "directory"
                    } else {
                        "file"
                    };
                    let size_bytes = fs::metadata(&canonical).map(|m| m.len()).unwrap_or(0);
                    references.push(DetectedPathReference {
                        original_text: token.value.clone(),
                        local_path: canonical.to_string_lossy().into_owned(),
                        remote_path: String::new(),
                        remote_contents_path: String::new(),
                        kind: kind.to_string(),
                        size_bytes,
                        sha256: None,
                        status: PathReferenceStatus::NeedsTrust,
                        change_state: "blocked".to_string(),
                        last_synced_at: None,
                        line_number: token.line_number,
                        error: Some(
                            "Path is outside the workspace and all trusted local roots."
                                .to_string(),
                        ),
                    });
                    external_untrusted.push((canonical, ref_idx));
                    continue;
                };

                let allowed_root = &allowed_roots[idx];
                let rel_under_root = path_to_posix_rel(&allowed_root.root_path, &canonical)?;
                let remote_contents_path = if rel_under_root.is_empty() {
                    format!("{remote_base}/{}", allowed_root.remote_subdir)
                } else {
                    format!(
                        "{remote_base}/{}/{}",
                        allowed_root.remote_subdir, rel_under_root
                    )
                };
                let remote_fs_path = remote_contents_to_fs_path(&remote_contents_path, remote_cwd);
                let canon_str = canonical.to_string_lossy().into_owned();
                let norm_local = normalize_key_for_os(&canonical);
                let large_limit_bytes = prefs.large_file_confirm_mb.max(1) * 1024 * 1024;

                if canonical.is_dir() {
                    let mut sub_files = Vec::new();
                    collect_directory_files(
                        &canonical,
                        allowed_root,
                        &prefs.exclusions,
                        &mut sub_files,
                    )?;
                    sub_files.sort_by(|a, b| a.0.cmp(&b.0));

                    let total_dir_bytes: u64 = sub_files.iter().map(|(_, s)| *s).sum();
                    let mut dir_uploaded_needed = 0usize;
                    let mut blocked_dir = false;

                    for (sub_path, sub_size) in &sub_files {
                        let sub_rel = path_to_posix_rel(&allowed_root.root_path, sub_path)?;
                        let sub_norm = normalize_key_for_os(sub_path);
                        let sub_remote_contents =
                            format!("{remote_base}/{}/{}", allowed_root.remote_subdir, sub_rel);
                        let sub_remote_fs =
                            remote_contents_to_fs_path(&sub_remote_contents, remote_cwd);

                        if is_sensitive_filename(&sub_rel)
                            && !approved_sensitive_set.contains(&sub_norm)
                        {
                            blocked_dir = true;
                            needs_sensitive.push(DetectedPathReference {
                                original_text: token.value.clone(),
                                local_path: sub_path.to_string_lossy().into_owned(),
                                remote_path: sub_remote_fs.clone(),
                                remote_contents_path: sub_remote_contents.clone(),
                                kind: "file".to_string(),
                                size_bytes: *sub_size,
                                sha256: None,
                                status: PathReferenceStatus::NeedsSensitiveApproval,
                                change_state: "blocked".to_string(),
                                last_synced_at: None,
                                line_number: token.line_number,
                                error: Some(
                                    "Sensitive file inside directory requires explicit approval."
                                        .to_string(),
                                ),
                            });
                            continue;
                        }

                        if *sub_size > large_limit_bytes
                            && !approved_large_set.contains(&sub_norm)
                            && !approved_large_set.contains(&norm_local)
                        {
                            blocked_dir = true;
                            needs_large.push(LargeFileApprovalPrompt {
                                local_path: sub_path.to_string_lossy().into_owned(),
                                remote_path: sub_remote_fs.clone(),
                                size_bytes: *sub_size,
                                file_count: 1,
                            });
                            continue;
                        }

                        let sha = compute_file_sha256(sub_path)?;
                        let unchanged = is_unchanged_file(
                            &sub_norm,
                            &sub_remote_fs,
                            &sha,
                            *sub_size,
                            &mapping_by_local,
                            sync_manifest,
                        );
                        if unchanged.is_some() {
                            reused_count += 1;
                        } else if seen_upload_keys.insert(sub_norm.clone()) {
                            dir_uploaded_needed += 1;
                            upload_tasks.push(UploadTaskItem {
                                local_file: sub_path.clone(),
                                remote_contents_path: sub_remote_contents,
                                remote_fs_path: sub_remote_fs,
                                relative_key: format!("{}/{}", allowed_root.remote_subdir, sub_rel),
                                sha256: sha,
                                size_bytes: *sub_size,
                                change_state: if mapping_by_local.contains_key(&sub_norm) {
                                    "modified".to_string()
                                } else {
                                    "new".to_string()
                                },
                            });
                        }
                    }

                    if total_dir_bytes > large_limit_bytes
                        && dir_uploaded_needed > 0
                        && !approved_large_set.contains(&norm_local)
                    {
                        blocked_dir = true;
                        needs_large.push(LargeFileApprovalPrompt {
                            local_path: canon_str.clone(),
                            remote_path: remote_fs_path.clone(),
                            size_bytes: total_dir_bytes,
                            file_count: dir_uploaded_needed,
                        });
                    }

                    references.push(DetectedPathReference {
                        original_text: token.value.clone(),
                        local_path: canon_str,
                        remote_path: remote_fs_path.clone(),
                        remote_contents_path,
                        kind: "directory".to_string(),
                        size_bytes: total_dir_bytes,
                        sha256: None,
                        status: if blocked_dir {
                            PathReferenceStatus::NeedsLargeApproval
                        } else if dir_uploaded_needed > 0 {
                            PathReferenceStatus::Ready
                        } else {
                            PathReferenceStatus::Cached
                        },
                        change_state: "directory".to_string(),
                        last_synced_at: None,
                        line_number: token.line_number,
                        error: None,
                    });
                    literal_replacements.push((token.start_byte, token.end_byte, remote_fs_path));
                } else {
                    let size_bytes = fs::metadata(&canonical)
                        .map_err(|err| format!("Unable to read '{}': {err}", canonical.display()))?
                        .len();

                    if is_sensitive_filename(&rel_under_root)
                        && !approved_sensitive_set.contains(&norm_local)
                    {
                        let item = DetectedPathReference {
                            original_text: token.value.clone(),
                            local_path: canon_str,
                            remote_path: remote_fs_path,
                            remote_contents_path,
                            kind: "file".to_string(),
                            size_bytes,
                            sha256: None,
                            status: PathReferenceStatus::NeedsSensitiveApproval,
                            change_state: "blocked".to_string(),
                            last_synced_at: None,
                            line_number: token.line_number,
                            error: Some(
                                "Sensitive file requires explicit approval even in a trusted folder."
                                    .to_string(),
                            ),
                        };
                        needs_sensitive.push(item.clone());
                        references.push(item);
                        continue;
                    }

                    if size_bytes > large_limit_bytes && !approved_large_set.contains(&norm_local) {
                        needs_large.push(LargeFileApprovalPrompt {
                            local_path: canon_str.clone(),
                            remote_path: remote_fs_path.clone(),
                            size_bytes,
                            file_count: 1,
                        });
                        references.push(DetectedPathReference {
                            original_text: token.value.clone(),
                            local_path: canon_str,
                            remote_path: remote_fs_path,
                            remote_contents_path,
                            kind: "file".to_string(),
                            size_bytes,
                            sha256: None,
                            status: PathReferenceStatus::NeedsLargeApproval,
                            change_state: "blocked".to_string(),
                            last_synced_at: None,
                            line_number: token.line_number,
                            error: Some(format!(
                                "Exceeds {} MB confirmation threshold.",
                                prefs.large_file_confirm_mb
                            )),
                        });
                        continue;
                    }

                    let sha = compute_file_sha256(&canonical)?;
                    let cached_at = is_unchanged_file(
                        &norm_local,
                        &remote_fs_path,
                        &sha,
                        size_bytes,
                        &mapping_by_local,
                        sync_manifest,
                    );
                    let change_state = if cached_at.is_some() {
                        "unchanged".to_string()
                    } else if mapping_by_local.contains_key(&norm_local) {
                        "modified".to_string()
                    } else {
                        "new".to_string()
                    };

                    if cached_at.is_some() {
                        reused_count += 1;
                    } else if seen_upload_keys.insert(norm_local.clone()) {
                        upload_tasks.push(UploadTaskItem {
                            local_file: canonical.clone(),
                            remote_contents_path: remote_contents_path.clone(),
                            remote_fs_path: remote_fs_path.clone(),
                            relative_key: if rel_under_root.is_empty() {
                                allowed_root.remote_subdir.clone()
                            } else {
                                format!("{}/{}", allowed_root.remote_subdir, rel_under_root)
                            },
                            sha256: sha.clone(),
                            size_bytes,
                            change_state: change_state.clone(),
                        });
                    }

                    references.push(DetectedPathReference {
                        original_text: token.value.clone(),
                        local_path: canon_str,
                        remote_path: remote_fs_path.clone(),
                        remote_contents_path,
                        kind: "file".to_string(),
                        size_bytes,
                        sha256: Some(sha),
                        status: if cached_at.is_some() {
                            PathReferenceStatus::Cached
                        } else {
                            PathReferenceStatus::Ready
                        },
                        change_state,
                        last_synced_at: cached_at,
                        line_number: token.line_number,
                        error: None,
                    });
                    literal_replacements.push((token.start_byte, token.end_byte, remote_fs_path));
                }
            }
        }
    }

    let mut needs_trust_roots = Vec::new();
    if !external_untrusted.is_empty() {
        let ext_paths: Vec<PathBuf> = external_untrusted.iter().map(|(p, _)| p.clone()).collect();
        let suggested = suggest_containing_root_for_paths(&ext_paths);
        let label = suggested
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("External Folder")
            .to_string();
        let referenced_paths = ext_paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        needs_trust_roots.push(TrustApprovalPrompt {
            suggested_root: suggested.to_string_lossy().into_owned(),
            label,
            referenced_paths,
            reason: "Referenced files are outside your active SUTRA workspace. Approve the containing directory before SUTRA synchronizes files to Kaggle.".to_string(),
        });
    }

    let ready_to_sync = first_error.is_none()
        && needs_trust_roots.is_empty()
        && needs_sensitive.is_empty()
        && needs_large.is_empty();

    Ok(PlannedCellExecution {
        ready_to_sync,
        references,
        literal_replacements,
        upload_tasks,
        reused_count,
        needs_trust_roots,
        needs_sensitive_paths: needs_sensitive,
        needs_large_confirm: needs_large,
        warnings: scan.warnings,
        error_message: first_error,
    })
}

fn is_unchanged_file(
    norm_local: &str,
    expected_remote_fs: &str,
    sha: &str,
    size_bytes: u64,
    mapping_by_local: &HashMap<String, &RemotePathMapping>,
    sync_manifest: &HashMap<String, SyncManifestEntry>,
) -> Option<i64> {
    if let Some(m) = mapping_by_local.get(norm_local) {
        if m.sha256 == sha && m.size_bytes == size_bytes && m.remote_path == expected_remote_fs {
            return Some(m.last_synced_at);
        }
    }
    for entry in sync_manifest.values() {
        if entry.sha256 == sha
            && entry.size_bytes == size_bytes
            && (entry.remote_path == expected_remote_fs
                || expected_remote_fs
                    .ends_with(&format!("/{}", entry.remote_path.trim_matches('/'))))
        {
            return Some(entry.synced_at);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook::remote::sync::default_exclusions_vec;
    use crate::notebook::remote::types::ConflictPolicy;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn default_prefs() -> RemoteAutoSyncPreferences {
        RemoteAutoSyncPreferences {
            auto_sync_enabled: true,
            large_file_confirm_mb: 250,
            exclusions: default_exclusions_vec(),
            auto_retrieve_outputs: true,
            output_destination_dir: None,
            conflict_policy: ConflictPolicy::KeepBoth,
        }
    }

    #[test]
    fn resolves_rdd_acceptance_paths_notebook_workspace_relative_and_unchanged_skip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sutra-path-resolve-{nanos}"));
        let rdd = root.join("RDD");
        let nb_dir = rdd.join("notebooks");
        fs::create_dir_all(rdd.join("models/potholes")).expect("mkdir models");
        fs::create_dir_all(rdd.join("inputs/WithGPX/road_73")).expect("mkdir inputs");
        fs::create_dir_all(&nb_dir).expect("mkdir notebooks");

        let pt_path = rdd.join("models/potholes/pothole_detection_v1.pt");
        let mp4_path = rdd.join("inputs/WithGPX/road_73/road_footage_73.mp4");
        fs::write(&pt_path, b"weights-v1").expect("write pt");
        fs::write(&mp4_path, b"video-bytes").expect("write mp4");

        let code = format!(
            "from ultralytics import YOLO\nmodel = YOLO(r\"{}\")\nrel_m = YOLO(\"../models/potholes/pothole_detection_v1.pt\")\nres = model.predict(r\"{}\", conf=0.25)\n",
            pt_path.display(),
            mp4_path.display(),
        );

        let rdd_str = canonicalize_clean(&rdd)
            .expect("canon rdd")
            .to_string_lossy()
            .into_owned();
        let nb_str = canonicalize_clean(&nb_dir)
            .expect("canon nb")
            .to_string_lossy()
            .into_owned();

        // When RDD is the open workspace: both files are permitted, zero trust prompts!
        let plan1 = plan_transparent_cell_execution(
            &code,
            Some(&rdd_str),
            Some(&nb_str),
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan1");

        assert!(plan1.ready_to_sync);
        assert_eq!(plan1.references.len(), 3);
        assert_eq!(plan1.upload_tasks.len(), 2); // pt deduplicated across abs + rel
        assert_eq!(
            plan1.references[0].remote_path,
            "/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt"
        );
        assert_eq!(
            plan1.references[1].remote_path,
            "/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt"
        );
        assert_eq!(
            plan1.references[2].remote_path,
            "/kaggle/working/sutra-project/RDD/inputs/WithGPX/road_73/road_footage_73.mp4"
        );

        // Second run with persisted mappings -> 0 uploads!
        let mappings: Vec<RemotePathMapping> = plan1
            .upload_tasks
            .iter()
            .map(|u| RemotePathMapping {
                profile_id: "kaggle:default".to_string(),
                scope_key: rdd_str.clone(),
                local_path: canonicalize_clean(&u.local_file)
                    .expect("canon")
                    .to_string_lossy()
                    .into_owned(),
                remote_path: u.remote_fs_path.clone(),
                kind: "file".to_string(),
                sha256: u.sha256.clone(),
                size_bytes: u.size_bytes,
                last_synced_at: 1765000000,
            })
            .collect();

        let plan2 = plan_transparent_cell_execution(
            &code,
            Some(&rdd_str),
            Some(&nb_str),
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &mappings,
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan2");
        assert_eq!(plan2.upload_tasks.len(), 0);
        assert_eq!(plan2.reused_count, 3);

        // Modify weight file -> detects change and re-uploads ONLY modified weight!
        fs::write(&pt_path, b"weights-v2-modified").expect("modify pt");
        let plan3 = plan_transparent_cell_execution(
            &code,
            Some(&rdd_str),
            Some(&nb_str),
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &mappings,
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan3");
        assert_eq!(plan3.upload_tasks.len(), 1);
        assert!(plan3.upload_tasks[0]
            .remote_fs_path
            .ends_with("pothole_detection_v1.pt"));
        assert_eq!(plan3.upload_tasks[0].change_state, "modified");

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn prompts_trust_for_external_paths_rejects_missing_traversal_and_sensitive() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sutra-path-sec-{nanos}"));
        let ws = root.join("workspace");
        let ext = root.join("RDD");
        fs::create_dir_all(&ws).expect("mkdir ws");
        fs::create_dir_all(ext.join("models")).expect("mkdir ext models");
        let ext_file = ext.join("models/model.pt");
        let secret_file = ws.join(".env");
        fs::write(&ext_file, b"ext").expect("write ext");
        fs::write(&secret_file, b"KEY=secret").expect("write env");

        // 1. External file without trusted root -> needs_trust_roots
        let code_ext = format!("m = YOLO(r\"{}\")", ext_file.display());
        let plan_ext = plan_transparent_cell_execution(
            &code_ext,
            Some(&ws.to_string_lossy()),
            None,
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan ext");
        assert!(!plan_ext.ready_to_sync);
        assert_eq!(plan_ext.needs_trust_roots.len(), 1);

        // 2. Same external file WITH trusted root -> ready!
        let trusted = TrustedLocalRoot {
            id: "r1".to_string(),
            root_path: ext.to_string_lossy().into_owned(),
            label: "RDD".to_string(),
            remote_subdir: "RDD".to_string(),
            added_at: 1,
        };
        let plan_trusted = plan_transparent_cell_execution(
            &code_ext,
            Some(&ws.to_string_lossy()),
            None,
            "working/sutra-project",
            Some("/kaggle/working"),
            &[trusted],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan trusted");
        assert!(plan_trusted.ready_to_sync);
        assert!(plan_trusted.references[0]
            .remote_path
            .ends_with("/RDD/models/model.pt"));

        // 3. Missing file -> clear error, no invented remote path
        let missing = ws.join("models/missing.pt");
        let code_missing = format!("m = YOLO(r\"{}\")", missing.display());
        let plan_missing = plan_transparent_cell_execution(
            &code_missing,
            Some(&ws.to_string_lossy()),
            None,
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan missing");
        assert!(!plan_missing.ready_to_sync);
        assert!(plan_missing
            .error_message
            .as_deref()
            .unwrap_or("")
            .contains("could not resolve"));

        // 4. Sensitive file inside workspace -> blocked without approval
        let code_env = format!("open(r\"{}\")", secret_file.display());
        let plan_env = plan_transparent_cell_execution(
            &code_env,
            Some(&ws.to_string_lossy()),
            None,
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan env");
        assert!(!plan_env.ready_to_sync);
        assert_eq!(plan_env.needs_sensitive_paths.len(), 1);

        // 5. Traversal escape outside workspace rejected
        let code_escape = "open(\"../../escape.txt\")";
        let plan_escape = plan_transparent_cell_execution(
            code_escape,
            Some(&ws.to_string_lossy()),
            Some(&ws.to_string_lossy()),
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("plan escape");
        assert!(!plan_escape.ready_to_sync);
        assert!(plan_escape.error_message.is_some());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn expands_directories_preserving_structure_exclusions_and_large_threshold() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sutra-dir-sync-{nanos}"));
        let ws = root.join("proj");
        fs::create_dir_all(ws.join("dataset/train")).expect("mkdir train");
        fs::create_dir_all(ws.join("dataset/__pycache__")).expect("mkdir cache");
        fs::write(ws.join("dataset/train/a.jpg"), b"img-a").expect("write a.jpg");
        fs::write(ws.join("dataset/__pycache__/x.pyc"), b"pyc").expect("write pyc");

        let code = format!(
            "import os\nfrom pathlib import Path\nos.listdir(r\"{}\")\nPath(r\"{}\").glob(\"*.jpg\")\n",
            ws.join("dataset").display(),
            ws.join("dataset").display()
        );
        let ws_str = canonicalize_clean(&ws)
            .expect("canon ws")
            .to_string_lossy()
            .into_owned();

        let plan = plan_transparent_cell_execution(
            &code,
            Some(&ws_str),
            None,
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &default_prefs(),
        )
        .expect("dir plan");

        assert!(plan.ready_to_sync);
        // Only a.jpg is uploaded (__pycache__/x.pyc excluded!)
        assert_eq!(plan.upload_tasks.len(), 1);
        assert!(plan.upload_tasks[0]
            .remote_fs_path
            .ends_with("/proj/dataset/train/a.jpg"));
        assert!(plan.references[0].remote_path.ends_with("/proj/dataset"));

        // Large file gate test (set threshold to 1 MB and create a 2 MB file)
        let big_file = ws.join("big.pt");
        fs::write(&big_file, vec![0u8; 2 * 1024 * 1024]).expect("write big");
        let mut strict_prefs = default_prefs();
        strict_prefs.large_file_confirm_mb = 1;
        let big_code = format!("open(r\"{}\")", big_file.display());
        let plan_big = plan_transparent_cell_execution(
            &big_code,
            Some(&ws_str),
            None,
            "working/sutra-project",
            Some("/kaggle/working"),
            &[],
            &[],
            &[],
            &[],
            &[],
            &HashMap::new(),
            &strict_prefs,
        )
        .expect("plan big");
        assert!(!plan_big.ready_to_sync);
        assert_eq!(plan_big.needs_large_confirm.len(), 1);

        let _ = fs::remove_dir_all(root);
    }
}

use crate::ai::types::PermissionCategory;
use crate::filesystem::path_guard::{
    canonicalize_clean, is_symlink_or_reparse, validate_entry_name, validate_workspace_root,
};
use crate::storage::ai_db::{AiPermissionRuleRecord, AiWorkspaceRootRecord};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathAccessMode {
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathAuthorizationResult {
    Allowed(PathBuf),
    SensitiveBlocked { canonical: PathBuf, reason: String },
    OutsideRoots { resolved: PathBuf, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermissionCheckOutcome {
    AllowAuto,
    RequiresApproval { can_remember: bool },
}

pub fn normalize_cmp_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    #[cfg(windows)]
    {
        s.trim_end_matches('\\').to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        path.to_string_lossy().trim_end_matches('/').to_string()
    }
}

pub fn path_is_within(root: &Path, candidate: &Path) -> bool {
    #[cfg(windows)]
    {
        let r = normalize_cmp_path(root);
        let c = normalize_cmp_path(candidate);
        c == r || c.starts_with(&format!("{r}\\"))
    }
    #[cfg(not(windows))]
    {
        candidate == root || candidate.starts_with(root)
    }
}

/// Checks whether `path` matches sensitive credential/secret/profile patterns.
pub fn is_sensitive_agent_path(path: &Path, extra_patterns: &[String]) -> Option<String> {
    let normalized = path.to_string_lossy().replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    let file_name = lower.rsplit('/').next().unwrap_or("");

    for dir_pat in [
        "/.ssh/",
        "/.aws/",
        "/.azure/",
        "/.config/gcloud/",
        "/.gnupg/",
        "/.kube/",
        "/google/chrome/user data",
        "/microsoft/edge/user data",
        "/mozilla/firefox/profiles",
        "/.mozilla/firefox/",
        "/.docker/config.json",
    ] {
        if lower.contains(dir_pat) {
            return Some(format!(
                "Protected credential or browser-profile directory ('{dir_pat}')"
            ));
        }
    }

    for pat in extra_patterns {
        let p = pat.trim().replace('\\', "/").to_ascii_lowercase();
        if p.is_empty() {
            continue;
        }
        if let Some(ext) = p.strip_prefix("*.") {
            if lower.ends_with(&format!(".{ext}")) {
                return Some(format!("Matched custom sensitive pattern '{pat}'"));
            }
        } else if lower.contains(&p) {
            return Some(format!("Matched custom sensitive pattern '{pat}'"));
        }
    }

    // Allow benign environment templates and normal source code files that happen to have
    // words like "credentials" or "secret" in their module names (e.g. `credentials.rs`).
    if matches!(file_name, ".env.example" | ".env.sample" | ".env.template") {
        return None;
    }

    let is_source_code = file_name
        .rsplit_once('.')
        .map(|(_, ext)| {
            matches!(
                ext,
                "rs" | "ts"
                    | "tsx"
                    | "js"
                    | "jsx"
                    | "mjs"
                    | "cjs"
                    | "py"
                    | "go"
                    | "java"
                    | "c"
                    | "cpp"
                    | "h"
                    | "hpp"
                    | "cs"
                    | "php"
                    | "rb"
                    | "swift"
                    | "kt"
                    | "vue"
                    | "svelte"
                    | "css"
                    | "scss"
                    | "html"
                    | "md"
                    | "sql"
                    | "sh"
                    | "ps1"
            )
        })
        .unwrap_or(false);

    if !is_source_code && crate::notebook::remote::sync::is_sensitive_filename(&normalized) {
        return Some(format!(
            "Protected credential/secret filename pattern ('{file_name}')"
        ));
    }

    None
}

/// Returns a workspace-relative forward-slash path (or `.` for root) so Gemini
/// never receives unnecessary absolute host filesystem paths.
pub fn to_workspace_relative(workspace_root: &Path, target: &Path) -> String {
    let canon_ws =
        canonicalize_clean(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    let canon_target = canonicalize_clean(target).unwrap_or_else(|_| target.to_path_buf());
    if let Ok(rel) = canon_target.strip_prefix(&canon_ws) {
        let s = rel.to_string_lossy().replace('\\', "/");
        return if s.is_empty() { ".".to_string() } else { s };
    }
    #[cfg(windows)]
    {
        let ws_norm = normalize_cmp_path(&canon_ws);
        let t_raw = canon_target.to_string_lossy().replace('/', "\\");
        let t_norm = normalize_cmp_path(&canon_target);
        if t_norm == ws_norm {
            return ".".to_string();
        }
        if t_norm.starts_with(&format!("{ws_norm}\\")) {
            return t_raw[ws_norm.len() + 1..].replace('\\', "/");
        }
    }
    canon_target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(".")
        .to_string()
}

pub fn is_unc_or_device_path(raw: &str) -> bool {
    let norm = raw.trim().replace('/', "\\");
    norm.starts_with("\\\\")
}

/// Resolves and canonicalizes a relative or absolute path strictly inside `workspace_root`,
/// rejecting parent traversal (`..`), external drives/UNC paths, symlink/junction escapes,
/// and sensitive-file patterns. `extra_roots` is ignored for agent confinement so model calls
/// can never escape the active workspace boundary.
pub fn authorize_path(
    raw_target: &str,
    workspace_root: Option<&Path>,
    _extra_roots: &[AiWorkspaceRootRecord],
    _mode: PathAccessMode,
    extra_sensitive_patterns: &[String],
    allow_sensitive: bool,
    allow_nonexistent_leaf: bool,
) -> Result<PathAuthorizationResult, String> {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("Path must not be empty.".to_string());
    }

    let ws_raw = workspace_root.ok_or_else(|| {
        "Active workspace boundary required: open a workspace folder before accessing files."
            .to_string()
    })?;
    let canon_ws = validate_workspace_root(&ws_raw.to_string_lossy())?;

    if trimmed == "." {
        if !allow_sensitive {
            if let Some(reason) = is_sensitive_agent_path(&canon_ws, extra_sensitive_patterns) {
                return Ok(PathAuthorizationResult::SensitiveBlocked {
                    canonical: canon_ws,
                    reason,
                });
            }
        }
        return Ok(PathAuthorizationResult::Allowed(canon_ws));
    }

    let raw_path = PathBuf::from(trimmed);
    for comp in raw_path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Path traversal ('..') outside workspace is blocked.".to_string());
        }
    }

    if is_unc_or_device_path(trimmed) && !path_is_within(&canon_ws, &raw_path) {
        return Ok(PathAuthorizationResult::OutsideRoots {
            resolved: raw_path,
            reason:
                "Access denied: network UNC/device paths outside the active workspace are blocked."
                    .to_string(),
        });
    }

    // Handle leading single slash repo-relative notation (e.g. `/src/app/App.tsx`) ONLY when
    // it does not resolve to an actual OS-root path outside workspace and does map inside `canon_ws`.
    let effective_rel_or_abs: PathBuf = if trimmed.starts_with('/')
        && !trimmed.starts_with("//")
        && !raw_path.exists()
        && fs::symlink_metadata(&raw_path).is_err()
    {
        let without_leading = trimmed.trim_start_matches('/');
        if without_leading.is_empty() {
            PathBuf::from(".")
        } else {
            PathBuf::from(without_leading)
        }
    } else {
        raw_path.clone()
    };

    let candidate = if effective_rel_or_abs.is_absolute() {
        // Resolve the deepest existing ancestor so Windows 8.3 short names (e.g., MAHARS~1)
        // and symlinks on parent folders align with canonical `canon_ws`.
        let mut anc = effective_rel_or_abs.clone();
        let mut tail_segs: Vec<std::ffi::OsString> = Vec::new();
        while !anc.exists() && fs::symlink_metadata(&anc).is_err() {
            if let Some(name) = anc.file_name() {
                tail_segs.push(name.to_os_string());
                if !anc.pop() {
                    break;
                }
            } else {
                break;
            }
        }
        let mut normalized_cand = if anc.exists() || fs::symlink_metadata(&anc).is_ok() {
            canonicalize_clean(&anc).unwrap_or(anc)
        } else {
            anc
        };
        for seg in tail_segs.into_iter().rev() {
            normalized_cand.push(seg);
        }
        if !path_is_within(&canon_ws, &normalized_cand) {
            return Ok(PathAuthorizationResult::OutsideRoots {
                resolved: normalized_cand,
                reason: format!(
                    "Access denied: '{}' is outside active workspace root.",
                    raw_path.display()
                ),
            });
        }
        normalized_cand
    } else {
        let mut cleaned_rel = PathBuf::new();
        for c in effective_rel_or_abs.components() {
            match c {
                Component::CurDir => {}
                Component::Normal(s) => cleaned_rel.push(s),
                _ => cleaned_rel.push(c.as_os_str()),
            }
        }
        let direct = canon_ws.join(&cleaned_rel);
        if !direct.exists() && fs::symlink_metadata(&direct).is_err() && !allow_nonexistent_leaf {
            if let Some(ws_name) = canon_ws.file_name().and_then(|n| n.to_str()) {
                let mut comps = cleaned_rel.components();
                if let Some(Component::Normal(first)) = comps.next() {
                    if first.to_string_lossy().eq_ignore_ascii_case(ws_name) {
                        let stripped = comps.as_path();
                        let alt = canon_ws.join(stripped);
                        if alt.exists() || fs::symlink_metadata(&alt).is_ok() {
                            alt
                        } else {
                            direct
                        }
                    } else {
                        direct
                    }
                } else {
                    direct
                }
            } else {
                direct
            }
        } else {
            direct
        }
    };

    let rel_from_ws = if path_is_within(&canon_ws, &candidate) {
        #[cfg(windows)]
        {
            let ws_cmp = normalize_cmp_path(&canon_ws);
            let cand_s = candidate.to_string_lossy().replace('/', "\\");
            let cand_cmp = cand_s.trim_end_matches('\\').to_ascii_lowercase();
            if cand_cmp == ws_cmp {
                PathBuf::new()
            } else {
                PathBuf::from(&cand_s[ws_cmp.len() + 1..])
            }
        }
        #[cfg(not(windows))]
        {
            candidate
                .strip_prefix(&canon_ws)
                .map(PathBuf::from)
                .unwrap_or_default()
        }
    } else if fs::symlink_metadata(&candidate).is_ok() {
        let resolved_ext = canonicalize_clean(&candidate)?;
        if !path_is_within(&canon_ws, &resolved_ext) {
            return Ok(PathAuthorizationResult::OutsideRoots {
                resolved: resolved_ext,
                reason: "Access denied: path is outside the active workspace root.".to_string(),
            });
        }
        PathBuf::new()
    } else {
        return Ok(PathAuthorizationResult::OutsideRoots {
            resolved: candidate,
            reason: "Access denied: path is outside the active workspace root.".to_string(),
        });
    };

    let mut cur = canon_ws.clone();
    let mut nonexistent_started = false;
    for comp in rel_from_ws.components() {
        if matches!(comp, Component::CurDir) {
            continue;
        }
        let Component::Normal(seg) = comp else {
            return Err("Invalid path component inside workspace target.".to_string());
        };
        let seg_str = seg.to_string_lossy();
        if nonexistent_started {
            if !allow_nonexistent_leaf {
                return Err(format!("Path does not exist: '{}'.", candidate.display()));
            }
            validate_entry_name(&seg_str)?;
            cur.push(seg);
            continue;
        }

        cur.push(seg);
        match fs::symlink_metadata(&cur) {
            Ok(meta) => {
                let canon_cur = canonicalize_clean(&cur)?;
                if is_symlink_or_reparse(&meta) && !path_is_within(&canon_ws, &canon_cur) {
                    return Ok(PathAuthorizationResult::OutsideRoots {
                        resolved: canon_cur,
                        reason: format!(
                            "Access denied: symlink or junction '{}' points outside active workspace root.",
                            cur.display()
                        ),
                    });
                }
                if !path_is_within(&canon_ws, &canon_cur) {
                    return Ok(PathAuthorizationResult::OutsideRoots {
                        resolved: canon_cur,
                        reason: "Access denied: resolved path escapes active workspace root."
                            .to_string(),
                    });
                }
                cur = canon_cur;
            }
            Err(_) => {
                if !allow_nonexistent_leaf {
                    return Err(format!("Path does not exist: '{}'.", cur.display()));
                }
                validate_entry_name(&seg_str)?;
                nonexistent_started = true;
            }
        }
    }

    let resolved = if cur.exists() || fs::symlink_metadata(&cur).is_ok() {
        let c = canonicalize_clean(&cur)?;
        if !path_is_within(&canon_ws, &c) {
            return Ok(PathAuthorizationResult::OutsideRoots {
                resolved: c,
                reason: "Access denied: target escapes active workspace root.".to_string(),
            });
        }
        c
    } else {
        cur
    };

    if !allow_sensitive {
        if let Some(reason) = is_sensitive_agent_path(&resolved, extra_sensitive_patterns) {
            return Ok(PathAuthorizationResult::SensitiveBlocked {
                canonical: resolved,
                reason,
            });
        }
    }

    Ok(PathAuthorizationResult::Allowed(resolved))
}

pub fn is_in_authorized_roots(
    canonical: &Path,
    workspace_root: Option<&Path>,
    _extra_roots: &[AiWorkspaceRootRecord],
    _mode: PathAccessMode,
) -> bool {
    let Some(ws) = workspace_root else {
        return false;
    };
    if let Ok(canon_ws) = canonicalize_clean(ws) {
        path_is_within(&canon_ws, canonical)
    } else {
        path_is_within(ws, canonical)
    }
}

/// Evaluates Balanced Autonomy permission policy for an agent tool invocation.
pub fn evaluate_tool_permission(
    category: PermissionCategory,
    target_resource: &str,
    is_destructive: bool,
    remembered_rules: &[AiPermissionRuleRecord],
) -> PermissionCheckOutcome {
    match category {
        PermissionCategory::ReadWorkspace => PermissionCheckOutcome::AllowAuto,
        PermissionCategory::ExecuteTerminal => PermissionCheckOutcome::RequiresApproval {
            // Section 5: commands must NEVER become permanently trusted just because a prior command ran
            can_remember: false,
        },
        PermissionCategory::GitMutate
        | PermissionCategory::SensitiveFileAccess
        | PermissionCategory::ExternalRootAccess
        | PermissionCategory::NotebookExecute => PermissionCheckOutcome::RequiresApproval {
            can_remember: false,
        },
        PermissionCategory::WriteFiles => {
            if is_destructive {
                return PermissionCheckOutcome::RequiresApproval {
                    can_remember: false,
                };
            }
            let cat_str = category.as_str();
            for rule in remembered_rules {
                if rule.category == cat_str
                    && rule.decision == "allow"
                    && (rule.target_pattern == "*"
                        || target_resource
                            .to_ascii_lowercase()
                            .starts_with(&rule.target_pattern.to_ascii_lowercase()))
                {
                    return PermissionCheckOutcome::AllowAuto;
                }
            }
            PermissionCheckOutcome::RequiresApproval { can_remember: true }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn enforces_workspace_containment_sensitive_blocks_and_balanced_autonomy() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sutra-ai-perm-{nanos}"));
        let ws = root.join("ws");
        let ext = root.join("outside");
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::create_dir_all(&ext).unwrap();
        fs::write(ws.join("src/main.rs"), b"fn main() {}").unwrap();
        fs::write(ws.join(".env"), b"API_KEY=secret").unwrap();
        fs::write(ext.join("notes.txt"), b"outside").unwrap();

        let ws_canon = canonicalize_clean(&ws).unwrap();

        // Inside workspace read -> Allowed
        let ok = authorize_path(
            "src/main.rs",
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(ok, PathAuthorizationResult::Allowed(_)));

        // `.env` -> SensitiveBlocked
        let env_res = authorize_path(
            ".env",
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            env_res,
            PathAuthorizationResult::SensitiveBlocked { .. }
        ));

        // Outside workspace -> OutsideRoots
        let out_res = authorize_path(
            &ext.join("notes.txt").to_string_lossy(),
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            out_res,
            PathAuthorizationResult::OutsideRoots { .. }
        ));

        // External path must remain strictly blocked even if passed in extra_roots
        let extra_root = AiWorkspaceRootRecord {
            id: "r1".to_string(),
            workspace_scope: ws_canon.to_string_lossy().into_owned(),
            root_path: canonicalize_clean(&ext)
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            can_read: true,
            can_write: true,
            added_at: 1,
        };
        let blocked_ext_read = authorize_path(
            &ext.join("notes.txt").to_string_lossy(),
            Some(&ws_canon),
            std::slice::from_ref(&extra_root),
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            blocked_ext_read,
            PathAuthorizationResult::OutsideRoots { .. }
        ));

        let unc_res = authorize_path(
            r"\\server\share\secret.txt",
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            unc_res,
            PathAuthorizationResult::OutsideRoots { .. }
        ));

        let traversal_res = authorize_path(
            "../outside/notes.txt",
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        );
        assert!(traversal_res.is_err());

        // Terminal commands never auto-approve and never offer permanent remembering
        assert_eq!(
            evaluate_tool_permission(PermissionCategory::ExecuteTerminal, "npm test", false, &[]),
            PermissionCheckOutcome::RequiresApproval {
                can_remember: false
            }
        );

        // Sibling directory with shared prefix must never pass confinement
        let sibling = root.join("ws-secret");
        fs::create_dir_all(&sibling).unwrap();
        fs::write(sibling.join("leak.txt"), "topsecret").unwrap();
        let sib_res = authorize_path(
            &sibling.join("leak.txt").to_string_lossy(),
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(
            sib_res,
            PathAuthorizationResult::OutsideRoots { .. }
        ));

        // Nonexistent nested path inside workspace is allowed for creation
        let nested_new = authorize_path(
            "nested/sub/new_file.ts",
            Some(&ws_canon),
            &[],
            PathAccessMode::Write,
            &[],
            false,
            true,
        )
        .unwrap();
        assert!(matches!(nested_new, PathAuthorizationResult::Allowed(_)));

        // Invalid filename characters fail cleanly
        assert!(authorize_path(
            "bad|name.txt",
            Some(&ws_canon),
            &[],
            PathAccessMode::Write,
            &[],
            false,
            true,
        )
        .is_err());

        // Symlink / NTFS junction escape outside workspace must be blocked
        let link_path = ws_canon.join("ext_link");
        #[cfg(windows)]
        let linked = std::process::Command::new("cmd")
            .args([
                "/c",
                "mklink",
                "/J",
                &link_path.to_string_lossy(),
                &ext.to_string_lossy(),
            ])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&ext, &link_path).is_ok();

        if linked {
            let link_read = authorize_path(
                "ext_link/notes.txt",
                Some(&ws_canon),
                &[],
                PathAccessMode::Read,
                &[],
                false,
                false,
            );
            assert!(matches!(
                link_read,
                Ok(PathAuthorizationResult::OutsideRoots { .. }) | Err(_)
            ));

            let link_write = authorize_path(
                "ext_link/new_sub/hack.txt",
                Some(&ws_canon),
                &[],
                PathAccessMode::Write,
                &[],
                false,
                true,
            );
            assert!(matches!(
                link_write,
                Ok(PathAuthorizationResult::OutsideRoots { .. }) | Err(_)
            ));
        }

        // CurDir (`./`), leading slash (`/src/...`), workspace-name prefix, and source files named `credentials.rs` must resolve cleanly
        fs::create_dir_all(ws_canon.join("src")).unwrap();
        fs::write(ws_canon.join("src/credentials.rs"), "pub fn ok() {}").unwrap();
        let dot_res = authorize_path(
            "./src/./credentials.rs",
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(dot_res, PathAuthorizationResult::Allowed(_)));

        let lead_slash = authorize_path(
            "/src/credentials.rs",
            Some(&ws_canon),
            &[],
            PathAccessMode::Read,
            &[],
            false,
            false,
        )
        .unwrap();
        assert!(matches!(lead_slash, PathAuthorizationResult::Allowed(_)));

        let _ = fs::remove_dir_all(root);
    }
}

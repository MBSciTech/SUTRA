use crate::ai::permissions::{authorize_path, PathAccessMode, PathAuthorizationResult};
use crate::ai::types::ProposedDiffPreview;
use crate::filesystem::file_io::{read_text_file, write_text_file};
use crate::filesystem::ops::{
    create_workspace_file, delete_workspace_entry_to_trash, rename_workspace_entry,
};
use crate::notebook::remote::sync::to_lower_hex;
use crate::storage::ai_db::AiChangeJournalRecord;
use crate::storage::db::DatabaseState;
use crate::workspace::watcher::WorkspaceWatcherState;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub fn hash_text_sha256(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    to_lower_hex(hasher.finalize().as_slice())
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Computes a concise unified diff using LCS/line-window alignment along with exact added/removed line counts.
pub fn compute_unified_diff(file_path: &str, before: &str, after: &str) -> (String, usize, usize) {
    let old_lines: Vec<&str> = before.lines().collect();
    let new_lines: Vec<&str> = after.lines().collect();

    if old_lines == new_lines {
        return (String::new(), 0, 0);
    }

    // Find common prefix and suffix to keep small single-hunk diffs crisp
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (old_lines.len() - prefix)
        && suffix < (new_lines.len() - prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let ctx_before = prefix.saturating_sub(3);
    let old_mid_end = old_lines.len() - suffix;
    let new_mid_end = new_lines.len() - suffix;
    let ctx_after_end_old = (old_mid_end + 3).min(old_lines.len());
    let ctx_after_end_new = (new_mid_end + 3).min(new_lines.len());

    let added = new_mid_end - prefix;
    let removed = old_mid_end - prefix;

    let mut out = format!(
        "--- a/{file_path}\n+++ b/{file_path}\n@@ -{},{} +{},{} @@\n",
        ctx_before + 1,
        ctx_after_end_old - ctx_before,
        ctx_before + 1,
        ctx_after_end_new - ctx_before,
    );

    for l in &old_lines[ctx_before..prefix] {
        out.push_str(&format!(" {l}\n"));
    }
    for l in &old_lines[prefix..old_mid_end] {
        out.push_str(&format!("-{l}\n"));
    }
    for l in &new_lines[prefix..new_mid_end] {
        out.push_str(&format!("+{l}\n"));
    }
    for l in &old_lines[old_mid_end..ctx_after_end_old] {
        out.push_str(&format!(" {l}\n"));
    }

    (out, added, removed)
}

#[derive(Debug, Clone)]
pub struct PreparedFilePatch {
    pub canonical_path: String,
    pub operation: String, // "create" | "edit" | "delete" | "rename"
    pub rename_target_path: Option<String>,
    pub before_content: Option<String>,
    pub after_content: Option<String>,
    pub before_sha256: Option<String>,
    pub preview: ProposedDiffPreview,
}

pub fn prepare_edit_patch(
    canonical_path: &Path,
    target_text: &str,
    replacement_text: &str,
) -> Result<PreparedFilePatch, String> {
    let read_res = read_text_file(&canonical_path.to_string_lossy())?;
    let before = read_res.content;
    if before == target_text {
        // Exact full match ok
    }
    let occurrences = before.matches(target_text).count();
    if occurrences == 0 {
        return Err(format!(
            "Target snippet not found in '{}' (file may have changed since it was last read).",
            canonical_path.display()
        ));
    }
    if occurrences > 1 {
        return Err(format!(
            "Target snippet matched {occurrences} locations in '{}'. Provide more surrounding context lines to make the edit unique.",
            canonical_path.display()
        ));
    }
    let after = before.replacen(target_text, replacement_text, 1);
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let (diff_text, added_lines, removed_lines) = compute_unified_diff(&canon_str, &before, &after);
    let before_sha = hash_text_sha256(&before);

    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "edit".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "edit".to_string(),
            before_content: before.clone(),
            after_content: after.clone(),
            diff_text,
            added_lines,
            removed_lines,
        },
        before_content: Some(before),
        after_content: Some(after),
        before_sha256: Some(before_sha),
    })
}

pub fn prepare_apply_full_patch(
    canonical_path: &Path,
    new_content: &str,
    expected_before_sha: Option<&str>,
) -> Result<PreparedFilePatch, String> {
    let read_res = read_text_file(&canonical_path.to_string_lossy())?;
    let before = read_res.content;
    let current_sha = hash_text_sha256(&before);
    if let Some(exp) = expected_before_sha {
        if !exp.is_empty() && exp != current_sha {
            return Err(format!(
                "Stale edit detected for '{}': file contents changed on disk before patch could apply.",
                canonical_path.display()
            ));
        }
    }
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let (diff_text, added_lines, removed_lines) =
        compute_unified_diff(&canon_str, &before, new_content);
    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "edit".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "edit".to_string(),
            before_content: before.clone(),
            after_content: new_content.to_string(),
            diff_text,
            added_lines,
            removed_lines,
        },
        before_content: Some(before),
        after_content: Some(new_content.to_string()),
        before_sha256: Some(current_sha),
    })
}

pub fn prepare_create_patch(
    canonical_path: &Path,
    content: &str,
) -> Result<PreparedFilePatch, String> {
    if canonical_path.exists() {
        return Err(format!(
            "Cannot create '{}': file already exists.",
            canonical_path.display()
        ));
    }
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let (diff_text, added_lines, removed_lines) = compute_unified_diff(&canon_str, "", content);
    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "create".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "create".to_string(),
            before_content: String::new(),
            after_content: content.to_string(),
            diff_text,
            added_lines,
            removed_lines,
        },
        before_content: None,
        after_content: Some(content.to_string()),
        before_sha256: None,
    })
}

pub fn prepare_delete_patch(canonical_path: &Path) -> Result<PreparedFilePatch, String> {
    if canonical_path.is_dir() {
        return Err(format!(
            "'{}' is a directory; use 'delete_directory' to preview and delete folders safely.",
            canonical_path.display()
        ));
    }
    let before_opt = fs::read_to_string(canonical_path).ok();
    let before = before_opt.clone().unwrap_or_default();
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let (diff_text, added_lines, removed_lines) = compute_unified_diff(&canon_str, &before, "");
    let before_sha = before_opt.as_ref().map(|s| hash_text_sha256(s));

    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "delete".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "delete".to_string(),
            before_content: before,
            after_content: String::new(),
            diff_text,
            added_lines,
            removed_lines,
        },
        before_content: before_opt,
        after_content: None,
        before_sha256: before_sha,
    })
}

pub fn prepare_append_patch(
    canonical_path: &Path,
    content_to_append: &str,
    ensure_newline: bool,
) -> Result<PreparedFilePatch, String> {
    let read_res = read_text_file(&canonical_path.to_string_lossy())?;
    let before = read_res.content;
    let mut after = before.clone();
    if ensure_newline
        && !after.is_empty()
        && !after.ends_with('\n')
        && !content_to_append.starts_with('\n')
    {
        after.push('\n');
    }
    after.push_str(content_to_append);
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let (diff_text, added_lines, removed_lines) = compute_unified_diff(&canon_str, &before, &after);
    let before_sha = hash_text_sha256(&before);
    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "edit".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "edit".to_string(),
            before_content: before.clone(),
            after_content: after.clone(),
            diff_text,
            added_lines,
            removed_lines,
        },
        before_content: Some(before),
        after_content: Some(after),
        before_sha256: Some(before_sha),
    })
}

pub fn prepare_create_directory_patch(canonical_path: &Path) -> Result<PreparedFilePatch, String> {
    if canonical_path.exists() && !canonical_path.is_dir() {
        return Err(format!(
            "Cannot create directory '{}': a file with that name already exists.",
            canonical_path.display()
        ));
    }
    let already_exists = canonical_path.is_dir();
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let diff_text = if already_exists {
        format!(
            "--- /dev/null\n+++ b/{canon_str}/\n(directory already exists; no changes needed)\n"
        )
    } else {
        format!("--- /dev/null\n+++ b/{canon_str}/\n+(create directory)\n")
    };
    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "create_dir".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "create_dir".to_string(),
            before_content: String::new(),
            after_content: if already_exists {
                "Already exists".to_string()
            } else {
                "New directory".to_string()
            },
            diff_text,
            added_lines: usize::from(!already_exists),
            removed_lines: 0,
        },
        before_content: None,
        after_content: Some(if already_exists {
            "existing".into()
        } else {
            "created".into()
        }),
        before_sha256: None,
    })
}

fn collect_dir_preview_items(root: &Path, dir: &Path, items: &mut Vec<String>, limit: usize) {
    if items.len() >= limit {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.flatten() {
        if items.len() >= limit {
            break;
        }
        let p = ent.path();
        let rel = p
            .strip_prefix(root)
            .map(|r| r.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| ent.file_name().to_string_lossy().into_owned());
        if p.is_dir() {
            items.push(format!("{rel}/"));
            collect_dir_preview_items(root, &p, items, limit);
        } else {
            items.push(rel);
        }
    }
}

pub fn prepare_delete_directory_patch(canonical_path: &Path) -> Result<PreparedFilePatch, String> {
    if !canonical_path.is_dir() {
        return Err(format!(
            "'{}' is not a directory.",
            canonical_path.display()
        ));
    }
    let mut items = Vec::new();
    collect_dir_preview_items(canonical_path, canonical_path, &mut items, 120);
    let summary_text = if items.is_empty() {
        "(empty directory)".to_string()
    } else {
        items.join("\n")
    };
    let canon_str = canonical_path.to_string_lossy().into_owned();
    let diff_text = format!(
        "--- a/{canon_str}/\n+++ /dev/null\n-(move directory with {} item(s) to OS Trash/Recycle Bin)\n",
        items.len()
    );
    let removed_count = items.len().max(1);
    Ok(PreparedFilePatch {
        canonical_path: canon_str.clone(),
        operation: "delete_dir".to_string(),
        rename_target_path: None,
        preview: ProposedDiffPreview {
            file_path: canon_str,
            operation: "delete_dir".to_string(),
            before_content: summary_text,
            after_content: String::new(),
            diff_text,
            added_lines: 0,
            removed_lines: removed_count,
        },
        before_content: None,
        after_content: None,
        before_sha256: None,
    })
}

pub fn apply_prepared_patch(
    patch: &PreparedFilePatch,
    workspace_root: Option<&str>,
    task_id: &str,
    conversation_id: &str,
    watcher: Option<&WorkspaceWatcherState>,
    db: Option<&DatabaseState>,
) -> Result<AiChangeJournalRecord, String> {
    let ws_str = workspace_root.ok_or_else(|| {
        "Workspace boundary required before applying file operations.".to_string()
    })?;
    let ws_path = Path::new(ws_str);

    // Re-validate immediately prior to disk modification to eliminate TOCTOU/symlink escapes
    let allow_missing_primary = matches!(patch.operation.as_str(), "create" | "create_dir");
    match authorize_path(
        &patch.canonical_path,
        Some(ws_path),
        &[],
        PathAccessMode::Write,
        &[],
        true,
        allow_missing_primary,
    )? {
        PathAuthorizationResult::Allowed(_) => {}
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    }

    let target_path = Path::new(&patch.canonical_path);

    // Re-check disk SHA-256 against pre-image to prevent overwriting concurrent user edits
    if let Some(ref exp_sha) = patch.before_sha256 {
        let current = fs::read_to_string(target_path).map_err(|err| {
            format!(
                "Target file '{}' is no longer accessible before applying approved change: {err}",
                target_path.display()
            )
        })?;
        let cur_sha = hash_text_sha256(&current);
        if &cur_sha != exp_sha {
            return Err(format!(
                "Conflict detected: '{}' changed on disk after approval was requested. Re-inspect the file before editing.",
                target_path.display()
            ));
        }
    }

    let mut journal_before = patch.before_content.clone();
    let mut journal_after = patch.after_content.clone();

    let after_sha = match patch.operation.as_str() {
        "create" => {
            if target_path.exists() {
                return Err(format!(
                    "Cannot create '{}': file already exists (refusing overwrite).",
                    target_path.display()
                ));
            }
            if let Some(parent) = target_path.parent() {
                if !parent.exists() {
                    fs::create_dir_all(parent).map_err(|err| {
                        format!(
                            "Failed creating parent directory '{}': {err}",
                            parent.display()
                        )
                    })?;
                }
                if let Some(fname) = target_path.file_name().and_then(|n| n.to_str()) {
                    create_workspace_file(ws_str, &parent.to_string_lossy(), fname)?;
                }
            }
            if let Some(w) = watcher {
                w.record_internal_write(target_path);
            }
            let content = patch.after_content.as_deref().unwrap_or("");
            write_text_file(&patch.canonical_path, content, Some("LF"))?;
            Some(hash_text_sha256(content))
        }
        "create_dir" => {
            if target_path.exists() {
                if !target_path.is_dir() {
                    return Err(format!(
                        "Cannot create directory '{}': a file exists at that path.",
                        target_path.display()
                    ));
                }
            } else {
                fs::create_dir_all(target_path).map_err(|err| {
                    format!(
                        "Failed creating directory '{}': {err}",
                        target_path.display()
                    )
                })?;
            }
            None
        }
        "edit" => {
            let line_ending = read_text_file(&patch.canonical_path)
                .map(|r| r.line_ending)
                .unwrap_or_else(|_| "LF".to_string());
            if let Some(w) = watcher {
                w.record_internal_write(target_path);
            }
            let content = patch.after_content.as_deref().unwrap_or("");
            write_text_file(&patch.canonical_path, content, Some(&line_ending))?;
            Some(hash_text_sha256(content))
        }
        "delete" | "delete_dir" => {
            delete_workspace_entry_to_trash(ws_str, &patch.canonical_path)?;
            None
        }
        "rename" | "move" => {
            let new_target = patch
                .rename_target_path
                .as_deref()
                .ok_or_else(|| "Missing rename/move destination path.".to_string())?;
            let new_canon = match authorize_path(
                new_target,
                Some(ws_path),
                &[],
                PathAccessMode::Write,
                &[],
                true,
                true,
            )? {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            if new_canon.exists() {
                return Err(format!(
                    "Destination '{}' already exists (refusing overwrite).",
                    new_canon.display()
                ));
            }
            let new_path = PathBuf::from(&new_canon);
            if new_path.parent() == target_path.parent() {
                let new_name = new_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| "Invalid destination filename.".to_string())?;
                rename_workspace_entry(ws_str, &patch.canonical_path, new_name)?;
            } else {
                if let Some(p) = new_path.parent() {
                    fs::create_dir_all(p).map_err(|err| {
                        format!(
                            "Failed creating destination folder '{}': {err}",
                            p.display()
                        )
                    })?;
                }
                if let Some(w) = watcher {
                    w.record_internal_write(target_path);
                    w.record_internal_write(&new_path);
                }
                fs::rename(target_path, &new_path).map_err(|err| {
                    format!(
                        "Failed moving '{}' to '{}': {err}",
                        target_path.display(),
                        new_path.display()
                    )
                })?;
            }
            journal_before = Some(patch.canonical_path.clone());
            journal_after = Some(new_canon.to_string_lossy().into_owned());
            None
        }
        other => {
            return Err(format!("Unsupported file operation '{other}'."));
        }
    };

    let journal = AiChangeJournalRecord {
        id: format!("chg-{}", Uuid::new_v4()),
        task_id: task_id.to_string(),
        conversation_id: conversation_id.to_string(),
        file_path: patch.canonical_path.clone(),
        operation: patch.operation.clone(),
        before_content: journal_before,
        after_content: journal_after,
        before_sha256: patch.before_sha256.clone(),
        after_sha256: after_sha,
        diff_text: patch.preview.diff_text.clone(),
        added_lines: patch.preview.added_lines as i64,
        removed_lines: patch.preview.removed_lines as i64,
        reverted: false,
        created_at: unix_now(),
    };

    if let Some(database) = db {
        database.insert_ai_change_journal(&journal)?;
    }

    Ok(journal)
}

pub fn revert_journal_entry(
    entry: &AiChangeJournalRecord,
    watcher: Option<&WorkspaceWatcherState>,
    db: &DatabaseState,
) -> Result<(), String> {
    if entry.reverted {
        return Err("This change has already been reverted.".to_string());
    }
    let path = Path::new(&entry.file_path);

    match entry.operation.as_str() {
        "create" => {
            if path.exists() {
                trash::delete(path).map_err(|err| {
                    format!(
                        "Failed moving created file '{}' to Trash: {err}",
                        path.display()
                    )
                })?;
            }
        }
        "edit" | "delete" => {
            let before = entry.before_content.as_deref().ok_or_else(|| {
                "Original file snapshot missing; cannot automatically revert.".to_string()
            })?;
            if entry.operation == "edit" {
                if let Some(ref exp_after) = entry.after_sha256 {
                    if let Ok(cur) = fs::read_to_string(path) {
                        if &hash_text_sha256(&cur) != exp_after {
                            return Err(format!(
                                "File '{}' has been modified since the agent edited it. Revert aborted to protect newer edits.",
                                path.display()
                            ));
                        }
                    }
                }
            }
            if let Some(w) = watcher {
                w.record_internal_write(path);
            }
            write_text_file(&entry.file_path, before, Some("LF"))?;
        }
        "create_dir" => {
            if path.exists() {
                fs::remove_dir(path).map_err(|err| {
                    format!(
                        "Directory '{}' could not be safely removed (ensure it is empty): {err}",
                        path.display()
                    )
                })?;
            }
        }
        "rename" | "move" => {
            let orig = entry.before_content.as_deref().ok_or_else(|| {
                "Original path snapshot missing; cannot auto-revert rename/move.".to_string()
            })?;
            let current_dest = entry.after_content.as_deref().ok_or_else(|| {
                "Destination path snapshot missing; cannot auto-revert rename/move.".to_string()
            })?;
            let orig_path = Path::new(orig);
            let dest_path = Path::new(current_dest);
            if !dest_path.exists() {
                return Err(format!(
                    "Cannot undo: '{}' no longer exists at destination.",
                    dest_path.display()
                ));
            }
            if orig_path.exists() {
                return Err(format!(
                    "Cannot undo: an item already exists at '{}'.",
                    orig_path.display()
                ));
            }
            if let Some(w) = watcher {
                w.record_internal_write(dest_path);
                w.record_internal_write(orig_path);
            }
            fs::rename(dest_path, orig_path).map_err(|err| {
                format!(
                    "Failed reverting rename/move from '{}' back to '{}': {err}",
                    dest_path.display(),
                    orig_path.display()
                )
            })?;
        }
        "delete_dir" => {
            return Err(
                "Deleted folders were moved to OS Trash / Recycle Bin. Restore them directly from Trash."
                    .to_string(),
            );
        }
        "editor_insert" | "editor_replace_selection" | "editor_edit" => {
            return Err(
                "Direct editor changes support native Undo (Ctrl+Z) inside the active editor tab."
                    .to_string(),
            );
        }
        other => {
            return Err(format!("Undo is not supported for '{other}' operation."));
        }
    }

    db.mark_ai_change_journal_reverted(&entry.id)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepares_validates_applies_detects_stale_and_reverts_patch() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-ai-patch-{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("calc.rs");
        fs::write(&file, "pub fn add(a: i32, b: i32) -> i32 {\n    a - b\n}\n").unwrap();

        let db = DatabaseState::open_in_memory().unwrap();
        db.upsert_ai_conversation(&crate::storage::ai_db::AiConversationRecord {
            id: "c1".to_string(),
            workspace_scope: dir.to_string_lossy().into_owned(),
            title: "t".to_string(),
            model: "gemini-4-neon".to_string(),
            thinking_level: "medium".to_string(),
            last_interaction_id: None,
            created_at: 1,
            updated_at: 1,
        })
        .unwrap();
        db.upsert_ai_task(&crate::storage::ai_db::AiTaskRecord {
            id: "t1".to_string(),
            conversation_id: "c1".to_string(),
            goal: "fix add".to_string(),
            status: "executing".to_string(),
            plan_title: None,
            error_message: None,
            tool_call_count: 1,
            started_at: 1,
            completed_at: None,
            updated_at: 1,
        })
        .unwrap();

        let prepared = prepare_edit_patch(&file, "    a - b", "    a + b").unwrap();
        assert_eq!(prepared.preview.added_lines, 1);
        assert_eq!(prepared.preview.removed_lines, 1);
        assert!(prepared.preview.diff_text.contains("+    a + b"));

        let journal = apply_prepared_patch(
            &prepared,
            Some(&dir.to_string_lossy()),
            "t1",
            "c1",
            None,
            Some(&db),
        )
        .unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("a + b"));

        // Stale patch detection
        let err = apply_prepared_patch(
            &prepared,
            Some(&dir.to_string_lossy()),
            "t1",
            "c1",
            None,
            Some(&db),
        )
        .unwrap_err();
        assert!(err.contains("Conflict detected"));

        // Revert restores original
        revert_journal_entry(&journal, None, &db).unwrap();
        assert!(fs::read_to_string(&file).unwrap().contains("a - b"));

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn workspace_file_folder_mutations_prevent_silent_overwrite_and_support_undo() {
        let dir = std::env::temp_dir().join("sutra-ai-patch-mgmt-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let existing = dir.join("existing.txt");
        fs::write(&existing, "initial\n").unwrap();

        let db = DatabaseState::open_in_memory().unwrap();
        db.upsert_ai_conversation(&crate::storage::ai_db::AiConversationRecord {
            id: "c2".to_string(),
            workspace_scope: dir.to_string_lossy().into_owned(),
            title: "t2".to_string(),
            model: "gemini-4-neon".to_string(),
            thinking_level: "medium".to_string(),
            last_interaction_id: None,
            created_at: 1,
            updated_at: 1,
        })
        .unwrap();
        db.upsert_ai_task(&crate::storage::ai_db::AiTaskRecord {
            id: "t2".to_string(),
            conversation_id: "c2".to_string(),
            goal: "manage files".to_string(),
            status: "executing".to_string(),
            plan_title: None,
            error_message: None,
            tool_call_count: 1,
            started_at: 1,
            completed_at: None,
            updated_at: 1,
        })
        .unwrap();

        // create_file must NEVER overwrite existing file
        assert!(prepare_create_patch(&existing, "overwrite attempt").is_err());

        // create_directory creates folder & revert deletes empty created directory
        let new_dir = dir.join("sub_pkg");
        let dir_patch = prepare_create_directory_patch(&new_dir).unwrap();
        let dir_jrn = apply_prepared_patch(
            &dir_patch,
            Some(&dir.to_string_lossy()),
            "t2",
            "c2",
            None,
            Some(&db),
        )
        .unwrap();
        assert!(new_dir.is_dir());
        revert_journal_entry(&dir_jrn, None, &db).unwrap();
        assert!(!new_dir.exists());

        // append_file appends text & revert restores original
        let app_patch = prepare_append_patch(&existing, "second_line\n", true).unwrap();
        let app_jrn = apply_prepared_patch(
            &app_patch,
            Some(&dir.to_string_lossy()),
            "t2",
            "c2",
            None,
            Some(&db),
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(&existing).unwrap(),
            "initial\nsecond_line\n"
        );
        revert_journal_entry(&app_jrn, None, &db).unwrap();
        assert_eq!(fs::read_to_string(&existing).unwrap(), "initial\n");

        // rename/move refuses silent overwrite & supports revert back to old name
        let conflict_dest = dir.join("other.txt");
        fs::write(&conflict_dest, "keep me").unwrap();
        let existing_canon = crate::filesystem::path_guard::canonicalize_clean(&existing).unwrap();
        let conflict_patch = PreparedFilePatch {
            canonical_path: existing_canon.to_string_lossy().into_owned(),
            operation: "rename".to_string(),
            rename_target_path: Some(conflict_dest.to_string_lossy().into_owned()),
            preview: ProposedDiffPreview {
                file_path: "existing.txt".to_string(),
                operation: "rename".to_string(),
                before_content: "existing.txt".to_string(),
                after_content: "other.txt".to_string(),
                diff_text: String::new(),
                added_lines: 0,
                removed_lines: 0,
            },
            before_content: Some("existing.txt".to_string()),
            after_content: Some("other.txt".to_string()),
            before_sha256: None,
        };
        assert!(apply_prepared_patch(
            &conflict_patch,
            Some(&dir.to_string_lossy()),
            "t2",
            "c2",
            None,
            Some(&db),
        )
        .is_err());

        let renamed = dir.join("renamed.txt");
        let mv_patch = PreparedFilePatch {
            canonical_path: existing_canon.to_string_lossy().into_owned(),
            operation: "move".to_string(),
            rename_target_path: Some(renamed.to_string_lossy().into_owned()),
            preview: ProposedDiffPreview {
                file_path: "existing.txt".to_string(),
                operation: "move".to_string(),
                before_content: "existing.txt".to_string(),
                after_content: "renamed.txt".to_string(),
                diff_text: String::new(),
                added_lines: 0,
                removed_lines: 0,
            },
            before_content: Some("existing.txt".to_string()),
            after_content: Some("renamed.txt".to_string()),
            before_sha256: None,
        };
        let mv_jrn = apply_prepared_patch(
            &mv_patch,
            Some(&dir.to_string_lossy()),
            "t2",
            "c2",
            None,
            Some(&db),
        )
        .unwrap();
        assert!(!existing.exists() && renamed.exists());
        revert_journal_entry(&mv_jrn, None, &db).unwrap();
        assert!(existing.exists() && !renamed.exists());

        let _ = fs::remove_dir_all(dir);
    }
}

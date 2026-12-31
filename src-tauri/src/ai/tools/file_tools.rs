use crate::ai::patches::{
    apply_prepared_patch, prepare_append_patch, prepare_apply_full_patch,
    prepare_create_directory_patch, prepare_create_patch, prepare_delete_directory_patch,
    prepare_delete_patch, prepare_edit_patch, PreparedFilePatch,
};
use crate::ai::permissions::{
    authorize_path, to_workspace_relative, PathAccessMode, PathAuthorizationResult,
};
use crate::ai::tools::registry::ToolExecContext;
use crate::ai::types::ProposedDiffPreview;
use crate::filesystem::path_guard::canonicalize_clean;
use serde_json::{json, Value};
use std::path::Path;

pub fn build_file_patch_preview(
    tool_name: &str,
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<(PreparedFilePatch, ProposedDiffPreview), String> {
    let allow_sensitive = ctx.allow_sensitive_override;
    let ws_str = ctx.workspace_root.ok_or_else(|| {
        "Active workspace boundary required: open a workspace folder first.".to_string()
    })?;
    let ws_path = Path::new(ws_str);

    match tool_name {
        "create_file" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                true,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let patch = prepare_create_patch(&canon, content)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "create_directory" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                true,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            if canon == canonicalize_clean(ws_path).unwrap_or_else(|_| ws_path.to_path_buf()) {
                return Err("Cannot create or replace workspace root itself.".to_string());
            }
            let patch = prepare_create_directory_patch(&canon)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "edit_file" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let target = args
                .get("target")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'target' is required.".to_string())?;
            let replacement = args
                .get("replacement")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'replacement' is required.".to_string())?;
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                false,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let patch = prepare_edit_patch(&canon, target, replacement)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "append_file" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'content' is required.".to_string())?;
            let ensure_newline = args
                .get("ensureNewline")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                false,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let patch = prepare_append_patch(&canon, content, ensure_newline)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "apply_patch" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let new_content = args
                .get("newContent")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'newContent' is required.".to_string())?;
            let expected_sha = args.get("expectedSha256").and_then(|v| v.as_str());
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                false,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let patch = prepare_apply_full_patch(&canon, new_content, expected_sha)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "delete_file" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                false,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let canon_ws = canonicalize_clean(ws_path).unwrap_or_else(|_| ws_path.to_path_buf());
            if canon == canon_ws {
                return Err("Refusing to delete the workspace root directory itself.".to_string());
            }
            let patch = prepare_delete_patch(&canon)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "delete_directory" => {
            let raw_path = args
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
            let auth = authorize_path(
                raw_path,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                false,
            )?;
            let canon = match auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let canon_ws = canonicalize_clean(ws_path).unwrap_or_else(|_| ws_path.to_path_buf());
            if canon == canon_ws {
                return Err("Refusing to delete the workspace root directory itself.".to_string());
            }
            let patch = prepare_delete_directory_patch(&canon)?;
            let preview = patch.preview.clone();
            Ok((patch, preview))
        }
        "rename_file" | "move_file" => {
            let src_raw = args
                .get("sourcePath")
                .or_else(|| args.get("path"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'sourcePath' is required.".to_string())?;
            let dst_raw = args
                .get("destinationPath")
                .or_else(|| args.get("newName"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'destinationPath' is required.".to_string())?;

            let src_auth = authorize_path(
                src_raw,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                false,
            )?;
            let src_canon = match src_auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };
            let canon_ws = canonicalize_clean(ws_path).unwrap_or_else(|_| ws_path.to_path_buf());
            if src_canon == canon_ws {
                return Err(
                    "Cannot rename or move the workspace root directory itself.".to_string()
                );
            }

            let dst_resolved_str = if Path::new(dst_raw).components().count() == 1
                && !dst_raw.contains('/')
                && !dst_raw.contains('\\')
            {
                src_canon
                    .parent()
                    .unwrap_or(&src_canon)
                    .join(dst_raw)
                    .to_string_lossy()
                    .into_owned()
            } else {
                dst_raw.to_string()
            };

            let dst_auth = authorize_path(
                &dst_resolved_str,
                Some(ws_path),
                ctx.extra_roots,
                PathAccessMode::Write,
                &ctx.settings.extra_sensitive_patterns,
                allow_sensitive,
                true,
            )?;
            let dst_canon = match dst_auth {
                PathAuthorizationResult::Allowed(p) => p,
                PathAuthorizationResult::SensitiveBlocked { reason, .. }
                | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
            };

            if src_canon == dst_canon {
                return Err("Source and destination paths refer to the same file.".to_string());
            }
            if dst_canon.exists() {
                return Err(format!(
                    "Destination '{}' already exists (refusing overwrite).",
                    to_workspace_relative(ws_path, &dst_canon)
                ));
            }

            let op_name = if tool_name == "move_file" {
                "move"
            } else {
                "rename"
            };
            let src_rel = to_workspace_relative(ws_path, &src_canon);
            let dst_rel = to_workspace_relative(ws_path, &dst_canon);
            let canon_str = canonicalize_clean(&src_canon)
                .unwrap_or(src_canon)
                .to_string_lossy()
                .into_owned();
            let dst_str = dst_canon.to_string_lossy().into_owned();
            let diff_text = format!("--- a/{src_rel}\n+++ b/{dst_rel}\n({op_name})\n");
            let preview = ProposedDiffPreview {
                file_path: canon_str.clone(),
                operation: op_name.to_string(),
                before_content: src_rel.clone(),
                after_content: dst_rel.clone(),
                diff_text,
                added_lines: 0,
                removed_lines: 0,
            };
            let patch = PreparedFilePatch {
                canonical_path: canon_str,
                operation: op_name.to_string(),
                rename_target_path: Some(dst_str),
                before_content: Some(src_rel),
                after_content: Some(dst_rel),
                before_sha256: None,
                preview: preview.clone(),
            };
            Ok((patch, preview))
        }
        other => Err(format!("Unknown file mutation tool '{other}'.")),
    }
}

pub fn execute_prepared_file_tool(
    patch: &PreparedFilePatch,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let journal = apply_prepared_patch(
        patch,
        ctx.workspace_root,
        ctx.task_id,
        ctx.conversation_id,
        ctx.watcher,
        ctx.db,
    )?;

    let ws_path = ctx.workspace_root.map(Path::new);
    let rel_path = ws_path
        .map(|ws| to_workspace_relative(ws, Path::new(&journal.file_path)))
        .unwrap_or_else(|| journal.file_path.clone());
    let dst_rel = patch
        .rename_target_path
        .as_deref()
        .and_then(|p| ws_path.map(|ws| to_workspace_relative(ws, Path::new(p))));

    let summary = match journal.operation.as_str() {
        "create" => format!("Created `{rel_path}`."),
        "create_dir" => format!("Created folder `{rel_path}`."),
        "edit" => format!(
            "Modified `{rel_path}` (+{} / -{} lines).",
            journal.added_lines, journal.removed_lines
        ),
        "rename" => format!(
            "Renamed `{rel_path}` to `{}`.",
            dst_rel.as_deref().unwrap_or("")
        ),
        "move" => format!(
            "Moved `{rel_path}` to `{}`.",
            dst_rel.as_deref().unwrap_or("")
        ),
        "delete" => format!("Deleted `{rel_path}` and moved it to Recycle Bin / Trash."),
        "delete_dir" => format!("Deleted folder `{rel_path}` and moved it to Recycle Bin / Trash."),
        op => format!("{op}: {rel_path}"),
    };

    Ok(json!({
        "applied": true,
        "operationId": journal.id,
        "journalId": journal.id,
        "operation": journal.operation,
        "relativePath": rel_path,
        "targetRelativePath": dst_rel,
        "filePath": journal.file_path,
        "addedLines": journal.added_lines,
        "removedLines": journal.removed_lines,
        "status": "completed",
        "summary": summary,
    }))
}

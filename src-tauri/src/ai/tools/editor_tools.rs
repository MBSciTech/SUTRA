use crate::ai::patches::{prepare_create_patch, PreparedFilePatch};
use crate::ai::permissions::{
    authorize_path, to_workspace_relative, PathAccessMode, PathAuthorizationResult,
};
use crate::ai::tools::registry::ToolExecContext;
use crate::ai::types::{
    ActiveEditorContext, EditorOpRequestEvent, EditorOpResult, ProposedDiffPreview,
};
use serde_json::{json, Value};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ExplicitEditorAuth {
    pub allow_insert_at_cursor: bool,
    pub allow_replace_selection: bool,
    pub allow_edit_active_file: bool,
}

/// Detects explicit natural-language authorization in the current user prompt for
/// direct active-editor buffer insertion, selection replacement, or direct function/file edits.
/// General code-generation requests never qualify as direct modification authorization.
pub fn detect_explicit_editor_auth(prompt: &str) -> ExplicitEditorAuth {
    let lower = prompt.trim().to_ascii_lowercase();

    let insert_phrases = [
        "insert directly",
        "insert this code here",
        "insert it here",
        "put it at the cursor",
        "put this at the cursor",
        "insert at the cursor",
        "insert at cursor",
        "insert into the active editor",
        "insert into the current file",
        "add this implementation to the current file",
    ];
    let has_insert_verb = lower.contains("insert") || lower.contains("paste");
    let has_insert_target = lower.contains("cursor")
        || lower.contains("directly")
        || lower.contains("active editor")
        || lower.contains("current editor");

    let replace_phrases = [
        "replace the selected",
        "replace selected",
        "replace selection",
        "replace this selection",
        "replace the highlighted",
    ];

    let edit_phrases = [
        "edit this function directly",
        "edit the active file directly",
        "edit the current file directly",
        "modify this file directly",
    ];
    let has_edit_direct = (lower.contains("edit") || lower.contains("modify"))
        && lower.contains("directly")
        && (lower.contains("file") || lower.contains("function") || lower.contains("editor"));

    ExplicitEditorAuth {
        allow_insert_at_cursor: insert_phrases.iter().any(|p| lower.contains(p))
            || (has_insert_verb && has_insert_target),
        allow_replace_selection: replace_phrases.iter().any(|p| lower.contains(p))
            || (lower.contains("replace")
                && (lower.contains("selection") || lower.contains("selected"))),
        allow_edit_active_file: edit_phrases.iter().any(|p| lower.contains(p)) || has_edit_direct,
    }
}

pub fn prepare_editor_op_request(
    tool_name: &str,
    args: &Value,
    task_id: &str,
    workspace_root: &str,
    editor_ctx: Option<&ActiveEditorContext>,
) -> Result<(EditorOpRequestEvent, String, Option<ProposedDiffPreview>), String> {
    let ctx = editor_ctx.ok_or_else(|| {
        "No active text editor tab is currently open in SUTRA. Open a file in the editor before calling editor tools."
            .to_string()
    })?;
    if ctx.is_notebook {
        return Err(
            "The active tab is a Jupyter Notebook, not a CodeMirror text file. Use notebook tools instead."
                .to_string(),
        );
    }
    if ctx.is_read_only {
        return Err("The active editor buffer is marked read-only.".to_string());
    }
    let rel_path = ctx.relative_path.clone().unwrap_or_else(|| {
        ctx.file_path
            .as_deref()
            .map(|p| to_workspace_relative(Path::new(workspace_root), Path::new(p)))
            .unwrap_or_else(|| "untitled".to_string())
    });

    match tool_name {
        "insert_at_cursor" => {
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    "Validation error for 'insert_at_cursor': non-empty 'content' string is required."
                        .to_string()
                })?;
            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("Insert code at cursor in `{rel_path}`"));
            let language = args
                .get("language")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);

            let line_count = content.lines().count().max(1);
            let preview = ProposedDiffPreview {
                file_path: rel_path.clone(),
                operation: "editor_insert".to_string(),
                before_content: format!("Cursor at {}:{}", ctx.cursor_line, ctx.cursor_column),
                after_content: content.to_string(),
                diff_text: format!(
                    "@@ insert at line {}, col {} in {} @@\n{}",
                    ctx.cursor_line,
                    ctx.cursor_column,
                    rel_path,
                    content
                        .lines()
                        .map(|l| format!("+{l}\n"))
                        .collect::<String>()
                ),
                added_lines: line_count,
                removed_lines: 0,
            };

            let req = EditorOpRequestEvent {
                request_id: format!("edop-{}", Uuid::new_v4()),
                task_id: task_id.to_string(),
                workspace_root: workspace_root.to_string(),
                operation: "insert_at_cursor".to_string(),
                target_document_id: Some(ctx.document_id.clone()),
                expected_version: Some(ctx.version),
                target_file_path: ctx.file_path.clone(),
                relative_path: Some(rel_path.clone()),
                content: Some(content.to_string()),
                target_text: None,
                replacement_text: None,
                start_line: None,
                end_line: None,
                language,
                description: Some(description),
            };
            Ok((req, rel_path, Some(preview)))
        }
        "replace_selection" => {
            if !ctx.has_selection || ctx.selected_text.is_empty() {
                return Err(format!(
                    "No text is currently selected in `{rel_path}`. Ask the user to select text or request an insertion instead."
                ));
            }
            let content = args
                .get("content")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    "Validation error for 'replace_selection': 'content' string is required."
                        .to_string()
                })?;
            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("Replace selected code in `{rel_path}`"));

            let added = content
                .lines()
                .count()
                .max(usize::from(!content.is_empty()));
            let removed = ctx.selected_text.lines().count().max(1);
            let preview = ProposedDiffPreview {
                file_path: rel_path.clone(),
                operation: "editor_replace_selection".to_string(),
                before_content: ctx.selected_text.clone(),
                after_content: content.to_string(),
                diff_text: format!(
                    "--- selected ({}..{})\n+++ replacement\n{}\n{}",
                    ctx.selection_start_offset,
                    ctx.selection_end_offset,
                    ctx.selected_text
                        .lines()
                        .map(|l| format!("-{l}\n"))
                        .collect::<String>(),
                    content
                        .lines()
                        .map(|l| format!("+{l}\n"))
                        .collect::<String>()
                ),
                added_lines: added,
                removed_lines: removed,
            };

            let req = EditorOpRequestEvent {
                request_id: format!("edop-{}", Uuid::new_v4()),
                task_id: task_id.to_string(),
                workspace_root: workspace_root.to_string(),
                operation: "replace_selection".to_string(),
                target_document_id: Some(ctx.document_id.clone()),
                expected_version: Some(ctx.version),
                target_file_path: ctx.file_path.clone(),
                relative_path: Some(rel_path.clone()),
                content: Some(content.to_string()),
                target_text: Some(ctx.selected_text.clone()),
                replacement_text: Some(content.to_string()),
                start_line: None,
                end_line: None,
                language: None,
                description: Some(description),
            };
            Ok((req, rel_path, Some(preview)))
        }
        "edit_active_file" => {
            let target = args
                .get("target")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let replacement = args
                .get("replacement")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    "Validation error for 'edit_active_file': 'replacement' string is required."
                        .to_string()
                })?;
            let start_line = args
                .get("startLine")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            let end_line = args
                .get("endLine")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);
            let description = args
                .get("description")
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("Edit active buffer `{rel_path}`"));

            let before_preview = if let Some(ref t) = target {
                let occ = ctx.content.matches(t.as_str()).count();
                if occ == 0 {
                    return Err(format!(
                        "Target snippet not found in active editor buffer `{rel_path}`."
                    ));
                }
                if occ > 1 {
                    return Err(format!(
                        "Target snippet matched {occ} locations in `{rel_path}`. Provide more context lines or startLine/endLine."
                    ));
                }
                t.clone()
            } else if let (Some(s), Some(e)) = (start_line, end_line) {
                if s == 0 || e < s {
                    return Err("Invalid startLine/endLine range.".to_string());
                }
                let lines: Vec<&str> = ctx.content.lines().collect();
                if s > lines.len() {
                    return Err(format!(
                        "startLine ({s}) exceeds active buffer line count ({}).",
                        lines.len()
                    ));
                }
                let clamped_end = e.min(lines.len());
                lines[s - 1..clamped_end].join("\n")
            } else {
                return Err(
                    "Validation error for 'edit_active_file': provide either 'target' or 'startLine'+'endLine'."
                        .to_string(),
                );
            };

            let preview = ProposedDiffPreview {
                file_path: rel_path.clone(),
                operation: "editor_edit".to_string(),
                before_content: before_preview.clone(),
                after_content: replacement.to_string(),
                diff_text: format!(
                    "--- a/{rel_path}\n+++ b/{rel_path}\n{}{}",
                    before_preview
                        .lines()
                        .map(|l| format!("-{l}\n"))
                        .collect::<String>(),
                    replacement
                        .lines()
                        .map(|l| format!("+{l}\n"))
                        .collect::<String>(),
                ),
                added_lines: replacement.lines().count(),
                removed_lines: before_preview.lines().count(),
            };

            let req = EditorOpRequestEvent {
                request_id: format!("edop-{}", Uuid::new_v4()),
                task_id: task_id.to_string(),
                workspace_root: workspace_root.to_string(),
                operation: "edit_active_file".to_string(),
                target_document_id: Some(ctx.document_id.clone()),
                expected_version: Some(ctx.version),
                target_file_path: ctx.file_path.clone(),
                relative_path: Some(rel_path.clone()),
                content: None,
                target_text: target,
                replacement_text: Some(replacement.to_string()),
                start_line,
                end_line,
                language: None,
                description: Some(description),
            };
            Ok((req, rel_path, Some(preview)))
        }
        other => Err(format!("Unsupported active editor operation '{other}'.")),
    }
}

pub fn prepare_create_editor_content(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<(PreparedFilePatch, ProposedDiffPreview), String> {
    let ws_str = ctx.workspace_root.ok_or_else(|| {
        "Active workspace boundary required: open a workspace folder first.".to_string()
    })?;
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
    let content = args.get("content").and_then(|v| v.as_str()).unwrap_or("");
    let auth = authorize_path(
        raw_path,
        Some(Path::new(ws_str)),
        ctx.extra_roots,
        PathAccessMode::Write,
        &ctx.settings.extra_sensitive_patterns,
        ctx.allow_sensitive_override,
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

pub fn editor_result_to_json(
    op_name: &str,
    res: &EditorOpResult,
    journal_id: Option<&str>,
) -> Value {
    json!({
        "applied": res.ok,
        "operationId": journal_id.unwrap_or(&res.operation_id),
        "journalId": journal_id,
        "operation": op_name,
        "relativePath": res.relative_path,
        "documentId": res.document_id,
        "newVersion": res.new_version,
        "linesAffected": res.lines_affected,
        "status": if res.ok { "completed" } else { "failed" },
        "summary": res.summary,
        "error": res.error,
    })
}

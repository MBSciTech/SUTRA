use crate::ai::permissions::{authorize_path, PathAccessMode, PathAuthorizationResult};
use crate::ai::tools::registry::ToolExecContext;
use crate::git::{diff::get_file_diff, history::get_commit_history, status::get_repository_status};
use serde_json::{json, Value};
use std::path::Path;

pub fn handle_get_diagnostics(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let filter_path = args.get("path").and_then(|v| v.as_str()).map(str::trim);
    if let Some(summary) = ctx.diagnostics_summary {
        if let Some(fp) = filter_path.filter(|s| !s.is_empty()) {
            let matching: Vec<&str> = summary
                .lines()
                .filter(|line| line.to_ascii_lowercase().contains(&fp.to_ascii_lowercase()))
                .collect();
            return Ok(json!({
                "filteredPath": fp,
                "diagnostics": matching.join("\n"),
                "count": matching.len(),
            }));
        }
        return Ok(json!({ "diagnostics": summary }));
    }
    Ok(json!({ "diagnostics": "No active LSP diagnostics reported for open files." }))
}

pub fn handle_get_document_symbols(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let lsp = ctx
        .lsp
        .ok_or_else(|| "LSP state unavailable in this context.".to_string())?;
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
    let auth = authorize_path(
        raw_path,
        ctx.workspace_root.map(Path::new),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };
    let symbols = lsp.document_symbols(&canon.to_string_lossy())?;
    Ok(json!({ "path": canon, "symbols": symbols }))
}

pub fn handle_find_references(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let lsp = ctx
        .lsp
        .ok_or_else(|| "LSP state unavailable in this context.".to_string())?;
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
    let line = args.get("line").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let character = args.get("character").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
    let auth = authorize_path(
        raw_path,
        ctx.workspace_root.map(Path::new),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };
    let refs = lsp.references(&canon.to_string_lossy(), line, character, true)?;
    Ok(json!({ "path": canon, "references": refs }))
}

pub fn handle_inspect_git_status(
    _args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let status = get_repository_status(ws)?;
    serde_json::to_value(status).map_err(|err| format!("Serialization error: {err}"))
}

pub fn handle_inspect_git_diff(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let file_path = args
        .get("filePath")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'filePath' is required.".to_string())?;
    let scope = args
        .get("scope")
        .and_then(|v| v.as_str())
        .unwrap_or("working");
    let diff = get_file_diff(ws, file_path, scope, None)?;
    Ok(json!({
        "filePath": diff.file_path,
        "scope": diff.scope,
        "isBinary": diff.is_binary,
        "hunks": diff.hunks,
    }))
}

pub fn handle_inspect_git_history(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(20)
        .clamp(1, 100) as usize;
    let file_path = args.get("filePath").and_then(|v| v.as_str());
    let page = get_commit_history(ws, 0, limit, file_path)?;
    serde_json::to_value(page).map_err(|err| format!("Serialization error: {err}"))
}

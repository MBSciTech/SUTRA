use crate::ai::permissions::{authorize_path, PathAccessMode, PathAuthorizationResult};
use crate::ai::tools::registry::ToolExecContext;
use crate::filesystem::file_io::read_text_file;
use serde_json::{json, Value};
use std::path::Path;

pub fn handle_inspect_notebook(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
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
    let file = read_text_file(&canon.to_string_lossy())?;
    let parsed: Value = serde_json::from_str(&file.content)
        .map_err(|err| format!("Invalid .ipynb JSON in '{}': {err}", canon.display()))?;
    let cells = parsed
        .get("cells")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    let kernelspec = parsed
        .get("metadata")
        .and_then(|m| m.get("kernelspec"))
        .cloned();
    Ok(json!({
        "path": file.path,
        "cellCount": cells.len(),
        "kernelspec": kernelspec,
    }))
}

pub fn handle_read_notebook_cells(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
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
    let file = read_text_file(&canon.to_string_lossy())?;
    let parsed: Value =
        serde_json::from_str(&file.content).map_err(|err| format!("Invalid .ipynb JSON: {err}"))?;
    let cells = parsed
        .get("cells")
        .and_then(|c| c.as_array())
        .cloned()
        .unwrap_or_default();
    let summarized: Vec<Value> = cells
        .into_iter()
        .enumerate()
        .take(60)
        .map(|(i, c)| {
            let source = match c.get("source") {
                Some(Value::Array(lines)) => lines
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<String>(),
                Some(Value::String(s)) => s.clone(),
                _ => String::new(),
            };
            json!({
                "index": i,
                "id": c.get("id").cloned().unwrap_or(Value::Null),
                "cellType": c.get("cell_type").and_then(|v| v.as_str()).unwrap_or("code"),
                "executionCount": c.get("execution_count").cloned().unwrap_or(Value::Null),
                "source": source,
                "outputCount": c.get("outputs").and_then(|o| o.as_array()).map(|a| a.len()).unwrap_or(0),
            })
        })
        .collect();
    Ok(json!({ "path": file.path, "cells": summarized }))
}

pub fn handle_get_notebook_kernel_state(
    _args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let local_states = ctx
        .notebook
        .map(|n| n.snapshot_kernel_states())
        .unwrap_or_default();
    let sessions: Vec<Value> = local_states
        .into_iter()
        .map(|(sk, kn, st)| {
            json!({
                "sessionKey": sk,
                "kernelName": kn,
                "status": st,
            })
        })
        .collect();
    Ok(json!({ "localKernelSessions": sessions }))
}

pub fn handle_execute_notebook_cell(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let nb = ctx
        .notebook
        .ok_or_else(|| "Notebook kernel manager unavailable.".to_string())?;
    let session_key = args
        .get("sessionKey")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'sessionKey' is required.".to_string())?;
    let cell_id = args
        .get("cellId")
        .and_then(|v| v.as_str())
        .unwrap_or("agent-cell");
    let code = args
        .get("code")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'code' is required.".to_string())?;
    let req_id = format!("agent-nb-{}", uuid::Uuid::new_v4());
    nb.execute_cell(session_key, &req_id, cell_id, code)?;
    Ok(json!({
        "dispatched": true,
        "sessionKey": session_key,
        "requestId": req_id,
        "cellId": cell_id,
    }))
}

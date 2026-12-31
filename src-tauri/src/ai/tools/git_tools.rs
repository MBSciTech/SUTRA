use crate::ai::tools::registry::ToolExecContext;
use crate::git::{
    branch::list_branches,
    commit::commit_staged,
    staging::{stage_file, unstage_file},
};
use serde_json::{json, Value};

pub fn handle_list_git_branches(_args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let branches = list_branches(ws)?;
    serde_json::to_value(branches).map_err(|err| format!("Serialization error: {err}"))
}

pub fn handle_git_mutation_tool(
    tool_name: &str,
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;

    match tool_name {
        "stage_changes" => {
            let path = args
                .get("filePath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'filePath' is required.".to_string())?;
            stage_file(ws, path)?;
            Ok(json!({ "staged": path }))
        }
        "unstage_changes" => {
            let path = args
                .get("filePath")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "Parameter 'filePath' is required.".to_string())?;
            unstage_file(ws, path)?;
            Ok(json!({ "unstaged": path }))
        }
        "commit_changes" => {
            let message = args
                .get("message")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "Parameter 'message' is required.".to_string())?;
            let out = commit_staged(ws, message)?;
            Ok(json!({ "committed": true, "summary": out }))
        }
        other => Err(format!("Unsupported Git mutation tool '{other}'.")),
    }
}

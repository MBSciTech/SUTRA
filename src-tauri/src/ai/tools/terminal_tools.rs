use crate::ai::context::inspect_project_summary;
use crate::ai::tools::registry::ToolExecContext;
use crate::ai::types::{AgentTerminalOutputEvent, CommandPreviewPayload};
use serde_json::{json, Value};
use std::path::Path;

pub fn resolve_command_spec(
    tool_name: &str,
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<CommandPreviewPayload, String> {
    let cwd = args
        .get("cwd")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .or_else(|| ctx.workspace_root.map(ToString::to_string))
        .unwrap_or_else(|| ".".to_string());

    let timeout_secs = args
        .get("timeoutSecs")
        .and_then(|v| v.as_u64())
        .unwrap_or(120)
        .clamp(5, 600);

    let command = match tool_name {
        "run_command" => args
            .get("command")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| "Parameter 'command' is required.".to_string())?
            .to_string(),
        "run_tests" => {
            if let Some(explicit) = args
                .get("command")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                explicit.to_string()
            } else {
                let ws = ctx
                    .workspace_root
                    .ok_or_else(|| "No active workspace folder open.".to_string())?;
                inspect_project_summary(Path::new(ws), &ctx.settings.extra_sensitive_patterns)
                    .suggested_commands
                    .test_cmd
                    .ok_or_else(|| {
                        "No project test command detected. Pass explicit 'command' argument."
                            .to_string()
                    })?
            }
        }
        "run_build" => {
            if let Some(explicit) = args
                .get("command")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                explicit.to_string()
            } else {
                let ws = ctx
                    .workspace_root
                    .ok_or_else(|| "No active workspace folder open.".to_string())?;
                inspect_project_summary(Path::new(ws), &ctx.settings.extra_sensitive_patterns)
                    .suggested_commands
                    .build_cmd
                    .ok_or_else(|| {
                        "No project build command detected. Pass explicit 'command' argument."
                            .to_string()
                    })?
            }
        }
        "run_lint" => {
            if let Some(explicit) = args
                .get("command")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                explicit.to_string()
            } else {
                let ws = ctx
                    .workspace_root
                    .ok_or_else(|| "No active workspace folder open.".to_string())?;
                inspect_project_summary(Path::new(ws), &ctx.settings.extra_sensitive_patterns)
                    .suggested_commands
                    .lint_cmd
                    .ok_or_else(|| {
                        "No project lint command detected. Pass explicit 'command' argument."
                            .to_string()
                    })?
            }
        }
        "run_typecheck" => {
            if let Some(explicit) = args
                .get("command")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                explicit.to_string()
            } else {
                let ws = ctx
                    .workspace_root
                    .ok_or_else(|| "No active workspace folder open.".to_string())?;
                inspect_project_summary(Path::new(ws), &ctx.settings.extra_sensitive_patterns)
                    .suggested_commands
                    .typecheck_cmd
                    .ok_or_else(|| {
                        "No project typecheck command detected. Pass explicit 'command' argument."
                            .to_string()
                    })?
            }
        }
        other => return Err(format!("Unsupported command tool '{other}'.")),
    };

    let lower = command.to_ascii_lowercase();
    let installs_dependencies = lower.contains("install")
        || lower.contains("npm i ")
        || lower.contains("pnpm add")
        || lower.contains("pip ")
        || lower.contains("cargo add");
    let modifies_files = installs_dependencies
        || lower.contains("rm ")
        || lower.contains("del ")
        || lower.contains("mv ")
        || lower.contains("git ")
        || lower.contains('>');

    Ok(CommandPreviewPayload {
        command,
        cwd,
        modifies_files,
        installs_dependencies,
        timeout_secs,
    })
}

pub fn handle_execute_command_tool<F>(
    spec: &CommandPreviewPayload,
    args: &Value,
    ctx: &ToolExecContext<'_>,
    on_output: F,
) -> Result<Value, String>
where
    F: Fn(AgentTerminalOutputEvent) + Send + Sync + 'static,
{
    let runner = ctx
        .terminal_runner
        .ok_or_else(|| "Terminal runner unavailable.".to_string())?;
    let background = args
        .get("background")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if background {
        let pid = runner.spawn_command(
            &spec.command,
            Some(&spec.cwd),
            ctx.workspace_root,
            ctx.task_id,
            ctx.tool_call_id,
            on_output,
        )?;
        return Ok(json!({
            "processId": pid,
            "status": "running",
            "command": spec.command,
            "cwd": spec.cwd,
            "background": true,
        }));
    }

    let snap = runner.run_command_blocking_until(
        &spec.command,
        Some(&spec.cwd),
        ctx.workspace_root,
        ctx.task_id,
        ctx.tool_call_id,
        spec.timeout_secs,
        ctx.cancel_flag,
        on_output,
    )?;

    serde_json::to_value(snap).map_err(|err| format!("Failed serializing command output: {err}"))
}

pub fn handle_process_control(
    tool_name: &str,
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let runner = ctx
        .terminal_runner
        .ok_or_else(|| "Terminal runner unavailable.".to_string())?;
    let pid = args
        .get("processId")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Parameter 'processId' is required.".to_string())?;

    match tool_name {
        "get_process_status" | "read_process_output" => {
            let snap = runner
                .get_status(pid)
                .ok_or_else(|| format!("Process '{pid}' not found."))?;
            serde_json::to_value(snap).map_err(|err| format!("Serialization error: {err}"))
        }
        "terminate_process" => {
            runner.terminate_process(pid, "killed")?;
            Ok(json!({ "processId": pid, "terminated": true }))
        }
        other => Err(format!("Unknown process tool '{other}'.")),
    }
}

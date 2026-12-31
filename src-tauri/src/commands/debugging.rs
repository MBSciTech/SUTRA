use crate::debugging::client::DapEventSink;
use crate::debugging::manager::DapManagerState;
use crate::debugging::protocol::{
    DapBreakpointResult, DapBreakpointSpec, DapEvaluateResult, DapLaunchConfig, DapScope,
    DapStackFrame, DapThread, DapVariable,
};
use crate::debugging::registry::{DapAdapterDiscoveryInfo, DapAdapterUserConfig};
use crate::storage::db::DatabaseState;
use std::collections::HashMap;
use tauri::AppHandle;

#[tauri::command]
pub async fn dap_discover_adapters(
    db: tauri::State<'_, DatabaseState>,
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
) -> Result<Vec<DapAdapterDiscoveryInfo>, String> {
    let db = db.inner().clone();
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.discover_adapters(&db, workspace_root.as_deref()))
        .await
        .map_err(|err| format!("Debug adapter discovery task failed: {err}"))
}

#[tauri::command]
pub fn dap_update_adapter_config(
    db: tauri::State<'_, DatabaseState>,
    dap: tauri::State<'_, DapManagerState>,
    adapter_id: String,
    config: DapAdapterUserConfig,
) -> Result<(), String> {
    dap.save_override(&db, &adapter_id, config)
}

#[tauri::command]
pub async fn dap_start_session(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    config: DapLaunchConfig,
    breakpoints_by_path: HashMap<String, Vec<DapBreakpointSpec>>,
) -> Result<String, String> {
    let sink = DapEventSink::Tauri(app);
    let db = db.inner().clone();
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.start_session(
            &db,
            workspace_root.as_deref(),
            config,
            breakpoints_by_path,
            sink,
        )
    })
    .await
    .map_err(|err| format!("Debug session start task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_stop_session(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
) -> Result<(), String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.stop_session_for_workspace(workspace_root.as_deref());
    })
    .await
    .map_err(|err| format!("Debug stop task failed: {err}"))?;
    Ok(())
}

#[tauri::command]
pub async fn dap_set_breakpoints(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    source_path: String,
    breakpoints: Vec<DapBreakpointSpec>,
) -> Result<Vec<DapBreakpointResult>, String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.set_breakpoints(workspace_root.as_deref(), &source_path, &breakpoints)
    })
    .await
    .map_err(|err| format!("Debug breakpoints task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_continue(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    thread_id: i64,
) -> Result<(), String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.continue_execution(workspace_root.as_deref(), thread_id)
    })
    .await
    .map_err(|err| format!("Debug continue task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_step_over(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    thread_id: i64,
) -> Result<(), String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.step_over(workspace_root.as_deref(), thread_id))
        .await
        .map_err(|err| format!("Debug step-over task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_step_in(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    thread_id: i64,
) -> Result<(), String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.step_in(workspace_root.as_deref(), thread_id))
        .await
        .map_err(|err| format!("Debug step-in task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_step_out(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    thread_id: i64,
) -> Result<(), String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.step_out(workspace_root.as_deref(), thread_id))
        .await
        .map_err(|err| format!("Debug step-out task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_pause(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    thread_id: i64,
) -> Result<(), String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.pause_execution(workspace_root.as_deref(), thread_id))
        .await
        .map_err(|err| format!("Debug pause task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_get_threads(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
) -> Result<Vec<DapThread>, String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.get_threads(workspace_root.as_deref()))
        .await
        .map_err(|err| format!("Debug threads task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_get_stack_trace(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    thread_id: i64,
    levels: Option<i64>,
) -> Result<Vec<DapStackFrame>, String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.get_stack_trace(workspace_root.as_deref(), thread_id, levels)
    })
    .await
    .map_err(|err| format!("Debug stack trace task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_get_scopes(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    frame_id: i64,
) -> Result<Vec<DapScope>, String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || dap.get_scopes(workspace_root.as_deref(), frame_id))
        .await
        .map_err(|err| format!("Debug scopes task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_get_variables(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    variables_reference: i64,
) -> Result<Vec<DapVariable>, String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.get_variables(workspace_root.as_deref(), variables_reference)
    })
    .await
    .map_err(|err| format!("Debug variables task failed: {err}"))?
}

#[tauri::command]
pub async fn dap_evaluate(
    dap: tauri::State<'_, DapManagerState>,
    workspace_root: Option<String>,
    expression: String,
    frame_id: Option<i64>,
    context: Option<String>,
) -> Result<DapEvaluateResult, String> {
    let dap = dap.inner().clone();
    tokio::task::spawn_blocking(move || {
        dap.evaluate(
            workspace_root.as_deref(),
            &expression,
            frame_id,
            context.as_deref(),
        )
    })
    .await
    .map_err(|err| format!("Debug evaluate task failed: {err}"))?
}

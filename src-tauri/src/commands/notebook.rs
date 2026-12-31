use crate::notebook::discovery::{discover_notebook_environment, NotebookEnvironmentStatus};
use crate::notebook::manager::NotebookManagerState;
use tauri::AppHandle;

#[tauri::command]
pub async fn notebook_discover_kernels(
    workspace_root: Option<String>,
) -> Result<NotebookEnvironmentStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        discover_notebook_environment(workspace_root.as_deref())
    })
    .await
    .map_err(|err| format!("Kernel discovery task failed: {err}"))
}

#[tauri::command]
pub async fn notebook_start_kernel(
    app: AppHandle,
    state: tauri::State<'_, NotebookManagerState>,
    session_key: String,
    kernel_name: String,
    python_executable: Option<String>,
    cwd: Option<String>,
) -> Result<(), String> {
    state.start_kernel(app, &session_key, &kernel_name, python_executable, cwd)
}

#[tauri::command]
pub fn notebook_execute_cell(
    state: tauri::State<'_, NotebookManagerState>,
    session_key: String,
    request_id: String,
    cell_id: String,
    code: String,
) -> Result<(), String> {
    state.execute_cell(&session_key, &request_id, &cell_id, &code)
}

#[tauri::command]
pub fn notebook_interrupt_kernel(
    state: tauri::State<'_, NotebookManagerState>,
    session_key: String,
) -> Result<(), String> {
    state.interrupt_kernel(&session_key)
}

#[tauri::command]
pub fn notebook_restart_kernel(
    state: tauri::State<'_, NotebookManagerState>,
    session_key: String,
) -> Result<(), String> {
    state.restart_kernel(&session_key)
}

#[tauri::command]
pub fn notebook_stop_kernel(
    state: tauri::State<'_, NotebookManagerState>,
    session_key: String,
) -> Result<(), String> {
    state.stop_kernel(&session_key);
    Ok(())
}

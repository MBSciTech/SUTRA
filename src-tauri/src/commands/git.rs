use crate::git::branch::{
    create_branch, delete_branch, list_branches, merge_branch, switch_branch, GitBranchList,
    GitMergeResult, GitSwitchBranchResult,
};
use crate::git::commit::{commit_staged, GitCommitResult};
use crate::git::coordinator::{GitCoordinatorState, GitEventSink};
use crate::git::diff::{get_file_diff, GitFileDiffPayload};
use crate::git::history::{
    get_commit_details, get_commit_history, GitCommitDetails, GitHistoryPage,
};
use crate::git::merge::{
    abort_merge, load_conflict_file, save_conflict_resolution, GitConflictFilePayload,
};
use crate::git::runner::{discover_git, GitInstallationInfo};
use crate::git::staging::{
    apply_hunk_patch, discard_file_changes, stage_all, stage_file, unstage_all, unstage_file,
};
use crate::git::status::{get_repository_status, init_repository, GitRepositoryStatus};

#[tauri::command]
pub async fn git_discover_installation() -> Result<GitInstallationInfo, String> {
    Ok(discover_git())
}

#[tauri::command]
pub async fn git_get_status(workspace_root: String) -> Result<GitRepositoryStatus, String> {
    get_repository_status(&workspace_root)
}

#[tauri::command]
pub async fn git_init_repository(workspace_root: String) -> Result<GitRepositoryStatus, String> {
    init_repository(&workspace_root)
}

#[tauri::command]
pub async fn git_stage_file(workspace_root: String, file_path: String) -> Result<(), String> {
    stage_file(&workspace_root, &file_path)
}

#[tauri::command]
pub async fn git_unstage_file(workspace_root: String, file_path: String) -> Result<(), String> {
    unstage_file(&workspace_root, &file_path)
}

#[tauri::command]
pub async fn git_stage_all(workspace_root: String) -> Result<(), String> {
    stage_all(&workspace_root)
}

#[tauri::command]
pub async fn git_unstage_all(workspace_root: String) -> Result<(), String> {
    unstage_all(&workspace_root)
}

#[tauri::command]
pub async fn git_discard_file(
    workspace_root: String,
    file_path: String,
    is_untracked: bool,
) -> Result<(), String> {
    discard_file_changes(&workspace_root, &file_path, is_untracked)
}

#[tauri::command]
pub async fn git_get_file_diff(
    workspace_root: String,
    file_path: String,
    scope: String,
    commit_hash: Option<String>,
) -> Result<GitFileDiffPayload, String> {
    get_file_diff(&workspace_root, &file_path, &scope, commit_hash.as_deref())
}

#[tauri::command]
pub async fn git_apply_hunk(
    workspace_root: String,
    patch: String,
    reverse: bool,
) -> Result<(), String> {
    apply_hunk_patch(&workspace_root, &patch, reverse)
}

#[tauri::command]
pub async fn git_commit(
    workspace_root: String,
    message: String,
) -> Result<GitCommitResult, String> {
    commit_staged(&workspace_root, &message)
}

#[tauri::command]
pub async fn git_list_branches(workspace_root: String) -> Result<GitBranchList, String> {
    list_branches(&workspace_root)
}

#[tauri::command]
pub async fn git_create_branch(
    workspace_root: String,
    name: String,
    checkout: bool,
) -> Result<String, String> {
    create_branch(&workspace_root, &name, checkout)
}

#[tauri::command]
pub async fn git_switch_branch(
    workspace_root: String,
    name: String,
    confirm_dirty: bool,
) -> Result<GitSwitchBranchResult, String> {
    switch_branch(&workspace_root, &name, confirm_dirty)
}

#[tauri::command]
pub async fn git_delete_branch(
    workspace_root: String,
    name: String,
    force: bool,
) -> Result<String, String> {
    delete_branch(&workspace_root, &name, force)
}

#[tauri::command]
pub async fn git_merge_branch(
    workspace_root: String,
    name: String,
) -> Result<GitMergeResult, String> {
    merge_branch(&workspace_root, &name)
}

#[tauri::command]
pub async fn git_load_conflict_file(
    workspace_root: String,
    file_path: String,
) -> Result<GitConflictFilePayload, String> {
    load_conflict_file(&workspace_root, &file_path)
}

#[tauri::command]
pub async fn git_save_conflict_resolution(
    workspace_root: String,
    file_path: String,
    content: String,
    line_ending: Option<String>,
    mark_resolved: bool,
) -> Result<(), String> {
    save_conflict_resolution(
        &workspace_root,
        &file_path,
        &content,
        line_ending.as_deref(),
        mark_resolved,
    )
}

#[tauri::command]
pub async fn git_abort_merge(workspace_root: String) -> Result<String, String> {
    abort_merge(&workspace_root)
}

#[tauri::command]
pub async fn git_get_history(
    workspace_root: String,
    skip: Option<usize>,
    limit: Option<usize>,
    file_path: Option<String>,
) -> Result<GitHistoryPage, String> {
    get_commit_history(
        &workspace_root,
        skip.unwrap_or(0),
        limit.unwrap_or(50),
        file_path.as_deref(),
    )
}

#[tauri::command]
pub async fn git_get_commit_details(
    workspace_root: String,
    hash: String,
) -> Result<GitCommitDetails, String> {
    get_commit_details(&workspace_root, &hash)
}

#[tauri::command]
pub async fn git_fetch(
    app: tauri::AppHandle,
    coordinator: tauri::State<'_, GitCoordinatorState>,
    workspace_root: String,
) -> Result<String, String> {
    coordinator.start_repository_operation(
        GitEventSink::Tauri(app),
        &workspace_root,
        "fetch",
        "Git Fetch",
        vec!["fetch".into(), "--prune".into()],
    )
}

#[tauri::command]
pub async fn git_pull(
    app: tauri::AppHandle,
    coordinator: tauri::State<'_, GitCoordinatorState>,
    workspace_root: String,
) -> Result<String, String> {
    coordinator.start_repository_operation(
        GitEventSink::Tauri(app),
        &workspace_root,
        "pull",
        "Git Pull",
        vec!["pull".into()],
    )
}

#[tauri::command]
pub async fn git_push(
    app: tauri::AppHandle,
    coordinator: tauri::State<'_, GitCoordinatorState>,
    workspace_root: String,
) -> Result<String, String> {
    coordinator.start_repository_operation(
        GitEventSink::Tauri(app),
        &workspace_root,
        "push",
        "Git Push",
        vec!["push".into()],
    )
}

#[tauri::command]
pub async fn git_clone(
    app: tauri::AppHandle,
    coordinator: tauri::State<'_, GitCoordinatorState>,
    url: String,
    destination_parent: String,
    folder_name: Option<String>,
) -> Result<String, String> {
    coordinator.start_clone_operation(
        GitEventSink::Tauri(app),
        &url,
        &destination_parent,
        folder_name.as_deref(),
    )
}

#[tauri::command]
pub fn git_cancel_operation(
    coordinator: tauri::State<'_, GitCoordinatorState>,
    workspace_root: String,
) -> Result<bool, String> {
    coordinator.cancel_operation(&workspace_root)
}

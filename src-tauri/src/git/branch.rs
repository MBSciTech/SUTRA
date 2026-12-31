use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::run_git_sync;
use crate::git::status::{get_repository_status, resolve_repo_root_and_git_dir};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchInfo {
    pub name: String,
    pub is_current: bool,
    pub is_remote: bool,
    pub upstream: Option<String>,
    pub subject: String,
    pub commit_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchList {
    pub current_branch: Option<String>,
    pub branches: Vec<GitBranchInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitSwitchBranchResult {
    pub switched: bool,
    pub requires_confirmation: bool,
    pub dirty_count: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitMergeResult {
    pub status: String, // "merged" | "conflicts" | "up-to-date" | "blocked"
    pub conflicts: Vec<String>,
    pub output: String,
}

pub fn list_branches(workspace_raw: &str) -> Result<GitBranchList, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };

    let format_arg = "--format=%(HEAD)\t%(refname:short)\t%(refname)\t%(upstream:short)\t%(objectname:short)\t%(subject)";
    let out = run_git_sync(
        &repo_root,
        &["for-each-ref", format_arg, "refs/heads", "refs/remotes"],
        None,
        true,
    )?;

    if !out.success {
        return Err(out.combined_error_message());
    }

    let text = out.stdout_lossy();
    let mut branches = Vec::new();
    let mut current_branch = None;

    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.splitn(6, '\t').collect();
        if cols.len() < 6 {
            continue;
        }
        let is_current = cols[0].trim() == "*";
        let name = cols[1].to_string();
        let full_ref = cols[2];
        let is_remote = full_ref.starts_with("refs/remotes/");
        if full_ref.ends_with("/HEAD") {
            continue;
        }
        if is_current {
            current_branch = Some(name.clone());
        }
        let upstream = if cols[3].is_empty() {
            None
        } else {
            Some(cols[3].to_string())
        };

        branches.push(GitBranchInfo {
            name,
            is_current,
            is_remote,
            upstream,
            commit_hash: cols[4].to_string(),
            subject: cols[5].to_string(),
        });
    }

    Ok(GitBranchList {
        current_branch,
        branches,
    })
}

pub fn create_branch(workspace_raw: &str, name: &str, checkout: bool) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Branch name cannot be empty.".to_string());
    }
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };

    let check_ref = run_git_sync(
        &repo_root,
        &["check-ref-format", "--branch", trimmed],
        None,
        true,
    )?;
    if !check_ref.success {
        return Err(format!("'{trimmed}' is not a valid Git branch name."));
    }

    let args: Vec<&str> = if checkout {
        vec!["checkout", "-b", trimmed]
    } else {
        vec!["branch", trimmed]
    };
    let out = run_git_sync(&repo_root, &args, None, false)?;
    if !out.success {
        return Err(out.combined_error_message());
    }

    Ok(if checkout {
        format!("Created and switched to branch '{trimmed}'.")
    } else {
        format!("Created branch '{trimmed}'.")
    })
}

pub fn switch_branch(
    workspace_raw: &str,
    target_branch: &str,
    confirm_with_dirty_tree: bool,
) -> Result<GitSwitchBranchResult, String> {
    let trimmed = target_branch.trim();
    if trimmed.is_empty() {
        return Err("Target branch name cannot be empty.".to_string());
    }

    let status = get_repository_status(workspace_raw)?;
    let repo_root_str = status
        .repo_root
        .clone()
        .ok_or_else(|| "Opened workspace is not a Git repository.".to_string())?;
    let repo_root = std::path::Path::new(&repo_root_str);

    if status.is_merging {
        return Err("A merge is currently in progress. Resolve or abort the merge before switching branches.".to_string());
    }

    let dirty_count = status
        .changes
        .iter()
        .filter(|c| c.staged || c.unstaged)
        .count();

    if dirty_count > 0 && !confirm_with_dirty_tree {
        return Ok(GitSwitchBranchResult {
            switched: false,
            requires_confirmation: true,
            dirty_count,
            message: format!(
                "You have {dirty_count} uncommitted change(s). Switching to '{trimmed}' may conflict with or carry over local edits."
            ),
        });
    }

    let out = run_git_sync(repo_root, &["checkout", trimmed], None, false)?;
    if !out.success {
        return Err(out.combined_error_message());
    }

    Ok(GitSwitchBranchResult {
        switched: true,
        requires_confirmation: false,
        dirty_count,
        message: format!("Switched to branch '{trimmed}'."),
    })
}

pub fn delete_branch(workspace_raw: &str, name: &str, force: bool) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Branch name cannot be empty.".to_string());
    }
    let status = get_repository_status(workspace_raw)?;
    if status.current_branch.as_deref() == Some(trimmed) {
        return Err(format!(
            "Cannot delete the currently checked-out branch '{trimmed}'."
        ));
    }
    let repo_root_str = status
        .repo_root
        .ok_or_else(|| "Opened workspace is not a Git repository.".to_string())?;
    let flag = if force { "-D" } else { "-d" };
    let out = run_git_sync(
        std::path::Path::new(&repo_root_str),
        &["branch", flag, trimmed],
        None,
        false,
    )?;
    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok(format!("Deleted branch '{trimmed}'."))
}

pub fn merge_branch(workspace_raw: &str, source_branch: &str) -> Result<GitMergeResult, String> {
    let trimmed = source_branch.trim();
    if trimmed.is_empty() {
        return Err("Source branch name cannot be empty.".to_string());
    }

    let status = get_repository_status(workspace_raw)?;
    let repo_root_str = status
        .repo_root
        .clone()
        .ok_or_else(|| "Opened workspace is not a Git repository.".to_string())?;
    let repo_root = std::path::Path::new(&repo_root_str);

    if status.is_merging {
        return Err("A merge is already in progress.".to_string());
    }

    let dirty_count = status
        .changes
        .iter()
        .filter(|c| c.staged || c.unstaged)
        .count();
    if dirty_count > 0 {
        return Ok(GitMergeResult {
            status: "blocked".to_string(),
            conflicts: Vec::new(),
            output: format!(
                "Cannot merge '{trimmed}' while {dirty_count} uncommitted change(s) exist. Commit, stage, or discard local edits first."
            ),
        });
    }

    let out = run_git_sync(repo_root, &["merge", "--no-edit", trimmed], None, false)?;
    let after = get_repository_status(workspace_raw)?;
    let conflicts: Vec<String> = after
        .changes
        .into_iter()
        .filter(|c| c.conflicted)
        .map(|c| c.path)
        .collect();

    if !conflicts.is_empty() {
        return Ok(GitMergeResult {
            status: "conflicts".to_string(),
            conflicts,
            output: out.combined_error_message(),
        });
    }

    if !out.success {
        return Err(out.combined_error_message());
    }

    let text = out.stdout_lossy().trim().to_string();
    let status_label = if text.contains("Already up to date") {
        "up-to-date"
    } else {
        "merged"
    };

    Ok(GitMergeResult {
        status: status_label.to_string(),
        conflicts: Vec::new(),
        output: text,
    })
}

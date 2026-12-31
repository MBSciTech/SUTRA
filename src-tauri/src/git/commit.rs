use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::run_git_sync;
use crate::git::status::resolve_repo_root_and_git_dir;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitResult {
    pub hash: Option<String>,
    pub output: String,
}

pub fn commit_staged(workspace_raw: &str, message: &str) -> Result<GitCommitResult, String> {
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err("Commit message cannot be empty.".to_string());
    }

    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, git_dir)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };

    // Ensure changes exist in index before invoking commit (skip during merge completion).
    let is_merging = git_dir.join("MERGE_HEAD").exists();
    if !is_merging {
        let staged_check = run_git_sync(&repo_root, &["diff", "--cached", "--quiet"], None, true)?;
        if staged_check.success {
            return Err(
                "No staged changes to commit. Stage at least one file or hunk first.".to_string(),
            );
        }
    }

    // Pass message via stdin (`-F -`) so hooks execute normally and special characters remain intact.
    let out = run_git_sync(
        &repo_root,
        &["commit", "-F", "-"],
        Some(message.as_bytes()),
        false,
    )?;

    if !out.success {
        return Err(out.combined_error_message());
    }

    let hash_out = run_git_sync(&repo_root, &["rev-parse", "--short", "HEAD"], None, true)?;
    let hash = if hash_out.success {
        let h = hash_out.stdout_lossy().trim().to_string();
        if h.is_empty() {
            None
        } else {
            Some(h)
        }
    } else {
        None
    };

    let stdout_s = out.stdout_lossy().trim().to_string();
    let stderr_s = out.stderr_lossy().trim().to_string();
    let combined = if !stdout_s.is_empty() {
        stdout_s
    } else {
        stderr_s
    };

    Ok(GitCommitResult {
        hash,
        output: combined,
    })
}

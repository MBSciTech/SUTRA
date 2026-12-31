use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::{run_git_sync, validate_repo_relative_path};
use crate::git::status::resolve_repo_root_and_git_dir;
use std::path::Path;

fn resolve_repo(workspace_raw: &str) -> Result<std::path::PathBuf, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };
    Ok(repo_root)
}

fn has_head_commit(repo_root: &Path) -> bool {
    run_git_sync(repo_root, &["rev-parse", "--verify", "HEAD"], None, true)
        .map(|o| o.success)
        .unwrap_or(false)
}

pub fn stage_file(workspace_raw: &str, rel_path_raw: &str) -> Result<(), String> {
    let repo_root = resolve_repo(workspace_raw)?;
    let rel_path = validate_repo_relative_path(rel_path_raw)?;
    let out = run_git_sync(&repo_root, &["add", "--", &rel_path], None, false)?;
    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok(())
}

pub fn unstage_file(workspace_raw: &str, rel_path_raw: &str) -> Result<(), String> {
    let repo_root = resolve_repo(workspace_raw)?;
    let rel_path = validate_repo_relative_path(rel_path_raw)?;

    let out = if has_head_commit(&repo_root) {
        run_git_sync(
            &repo_root,
            &["restore", "--staged", "--", &rel_path],
            None,
            false,
        )?
    } else {
        run_git_sync(
            &repo_root,
            &["rm", "--cached", "-f", "--", &rel_path],
            None,
            false,
        )?
    };

    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok(())
}

pub fn stage_all(workspace_raw: &str) -> Result<(), String> {
    let repo_root = resolve_repo(workspace_raw)?;
    let out = run_git_sync(&repo_root, &["add", "-A"], None, false)?;
    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok(())
}

pub fn unstage_all(workspace_raw: &str) -> Result<(), String> {
    let repo_root = resolve_repo(workspace_raw)?;
    let out = if has_head_commit(&repo_root) {
        run_git_sync(&repo_root, &["reset"], None, false)?
    } else {
        run_git_sync(
            &repo_root,
            &["rm", "-r", "--cached", "-q", "--", "."],
            None,
            false,
        )?
    };
    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok(())
}

/// Discards working tree changes for a file cleanly:
/// tracked files restore from index; untracked files move safely to the OS Trash.
pub fn discard_file_changes(
    workspace_raw: &str,
    rel_path_raw: &str,
    is_untracked: bool,
) -> Result<(), String> {
    let repo_root = resolve_repo(workspace_raw)?;
    let rel_path = validate_repo_relative_path(rel_path_raw)?;

    if is_untracked {
        let abs = repo_root.join(&rel_path);
        if abs.exists() {
            trash::delete(&abs)
                .map_err(|err| format!("Failed to move '{rel_path}' to OS Trash: {err}"))?;
        }
        return Ok(());
    }

    let out = run_git_sync(
        &repo_root,
        &["restore", "--worktree", "--", &rel_path],
        None,
        false,
    )?;
    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok(())
}

/// Applies or reverses a single unified diff hunk strictly against the Git index (`--cached`)
/// without touching or rewriting the user's working tree file.
pub fn apply_hunk_patch(workspace_raw: &str, patch: &str, reverse: bool) -> Result<(), String> {
    if patch.trim().is_empty() || !patch.contains("@@ ") {
        return Err(
            "Selected diff hunk is incomplete or cannot be partially applied safely.".to_string(),
        );
    }
    if patch.contains("GIT binary patch") || patch.contains("Binary files ") {
        return Err("Hunk-level staging is not supported for binary files.".to_string());
    }

    let repo_root = resolve_repo(workspace_raw)?;
    let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
    if reverse {
        args.push("--reverse");
    }

    let mut patch_bytes = patch.as_bytes().to_vec();
    if !patch_bytes.ends_with(b"\n") {
        patch_bytes.push(b'\n');
    }

    let out = run_git_sync(&repo_root, &args, Some(&patch_bytes), false)?;
    if !out.success {
        let action = if reverse { "unstage" } else { "stage" };
        let detail = out.combined_error_message();
        return Err(format!(
            "Could not safely {action} hunk without risking adjacent staged changes: {detail}"
        ));
    }
    Ok(())
}

use crate::filesystem::file_io::strip_windows_verbatim_prefix;
use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::{discover_git, run_git_sync, GitInstallationInfo};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitFileChange {
    pub path: String,
    pub orig_path: Option<String>,
    pub index_status: Option<String>,
    pub worktree_status: Option<String>,
    pub staged: bool,
    pub unstaged: bool,
    pub untracked: bool,
    pub conflicted: bool,
    pub status_kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitRepositoryStatus {
    pub git: GitInstallationInfo,
    pub is_repository: bool,
    pub workspace_root: String,
    pub repo_root: Option<String>,
    pub git_dir: Option<String>,
    pub current_branch: Option<String>,
    pub upstream_branch: Option<String>,
    pub head_oid: Option<String>,
    pub ahead: i64,
    pub behind: i64,
    pub has_commits: bool,
    pub repo_state: String,
    pub is_merging: bool,
    pub changes: Vec<GitFileChange>,
    pub error: Option<String>,
}

fn empty_status(
    git: GitInstallationInfo,
    workspace_root: String,
    is_repository: bool,
    error: Option<String>,
) -> GitRepositoryStatus {
    GitRepositoryStatus {
        git,
        is_repository,
        workspace_root,
        repo_root: None,
        git_dir: None,
        current_branch: None,
        upstream_branch: None,
        head_oid: None,
        ahead: 0,
        behind: 0,
        has_commits: false,
        repo_state: "none".to_string(),
        is_merging: false,
        changes: Vec::new(),
        error,
    }
}

fn status_code_label(ch: char) -> &'static str {
    match ch {
        'A' => "added",
        'D' => "deleted",
        'R' => "renamed",
        'C' => "copied",
        'U' => "conflicted",
        '?' => "untracked",
        _ => "modified",
    }
}

fn non_dot_char(ch: char) -> Option<String> {
    if ch == '.' || ch == ' ' {
        None
    } else {
        Some(ch.to_string())
    }
}

/// Resolves the canonical Git working-tree root (`--show-toplevel`) for a workspace path
/// without automatically descending into nested independent repositories.
pub fn resolve_repo_root_and_git_dir(
    workspace: &Path,
) -> Result<Option<(PathBuf, PathBuf)>, String> {
    let out = run_git_sync(
        workspace,
        &["rev-parse", "--show-toplevel", "--absolute-git-dir"],
        None,
        true,
    )?;

    if !out.success {
        return Ok(None);
    }

    let text = out.stdout_lossy();
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(top_raw) = lines.next() else {
        return Ok(None);
    };
    let Some(git_dir_raw) = lines.next() else {
        return Ok(None);
    };

    let top = strip_windows_verbatim_prefix(PathBuf::from(top_raw));
    let git_dir = strip_windows_verbatim_prefix(PathBuf::from(git_dir_raw));
    Ok(Some((top, git_dir)))
}

fn detect_repo_state(git_dir: &Path, conflicted_count: usize, is_merging: &mut bool) -> String {
    if git_dir.join("MERGE_HEAD").exists() {
        *is_merging = true;
        return if conflicted_count > 0 {
            "merging (conflicts)".to_string()
        } else {
            "merging".to_string()
        };
    }
    if git_dir.join("rebase-merge").exists() || git_dir.join("rebase-apply").exists() {
        return "rebasing".to_string();
    }
    if git_dir.join("CHERRY_PICK_HEAD").exists() {
        return "cherry-picking".to_string();
    }
    if git_dir.join("REVERT_HEAD").exists() {
        return "reverting".to_string();
    }
    if conflicted_count > 0 {
        return "conflicted".to_string();
    }
    "clean".to_string()
}

/// Parses NUL-delimited `git status --porcelain=v2 -z --branch --untracked-files=all --renames` output.
pub fn parse_porcelain_v2_z(
    bytes: &[u8],
    git_dir: &Path,
    git: GitInstallationInfo,
    workspace_root: String,
    repo_root: String,
) -> GitRepositoryStatus {
    let mut status = empty_status(git, workspace_root, true, None);
    status.repo_root = Some(repo_root);
    status.git_dir = Some(git_dir.to_string_lossy().into_owned());

    let records: Vec<&[u8]> = bytes.split(|b| *b == 0).collect();
    let mut i = 0;

    while i < records.len() {
        let rec = records[i];
        i += 1;
        if rec.is_empty() {
            continue;
        }
        let line = String::from_utf8_lossy(rec);

        if let Some(rest) = line.strip_prefix("# branch.oid ") {
            if rest == "(initial)" {
                status.has_commits = false;
                status.head_oid = None;
            } else {
                status.has_commits = true;
                status.head_oid = Some(rest.to_string());
            }
        } else if let Some(rest) = line.strip_prefix("# branch.head ") {
            status.current_branch = Some(if rest == "(detached)" {
                "HEAD (detached)".to_string()
            } else {
                rest.to_string()
            });
        } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
            status.upstream_branch = Some(rest.to_string());
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            for part in rest.split_whitespace() {
                if let Some(a) = part.strip_prefix('+') {
                    status.ahead = a.parse::<i64>().unwrap_or(0);
                } else if let Some(b) = part.strip_prefix('-') {
                    status.behind = b.parse::<i64>().unwrap_or(0);
                }
            }
        } else if let Some(rest) = line.strip_prefix("1 ") {
            // `1 XY sub mH mI mW hH hI path` -> 8 fields before path
            let parts: Vec<&str> = rest.splitn(8, ' ').collect();
            if parts.len() == 8 {
                let xy: Vec<char> = parts[0].chars().collect();
                let x = *xy.first().unwrap_or(&'.');
                let y = *xy.get(1).unwrap_or(&'.');
                let path = parts[7].to_string();
                let staged = x != '.';
                let unstaged = y != '.';
                let kind_ch = if y != '.' { y } else { x };
                status.changes.push(GitFileChange {
                    path,
                    orig_path: None,
                    index_status: non_dot_char(x),
                    worktree_status: non_dot_char(y),
                    staged,
                    unstaged,
                    untracked: false,
                    conflicted: false,
                    status_kind: status_code_label(kind_ch).to_string(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("2 ") {
            // `2 XY sub mH mI mW hH hI Xscore path\0origPath` -> 9 fields before path, followed by origPath record
            let parts: Vec<&str> = rest.splitn(9, ' ').collect();
            let orig_path = if i < records.len() {
                let p = String::from_utf8_lossy(records[i]).into_owned();
                i += 1;
                Some(p)
            } else {
                None
            };
            if parts.len() == 9 {
                let xy: Vec<char> = parts[0].chars().collect();
                let x = *xy.first().unwrap_or(&'.');
                let y = *xy.get(1).unwrap_or(&'.');
                let path = parts[8].to_string();
                let staged = x != '.';
                let unstaged = y != '.';
                let kind_ch = if x != '.' { x } else { y };
                status.changes.push(GitFileChange {
                    path,
                    orig_path,
                    index_status: non_dot_char(x),
                    worktree_status: non_dot_char(y),
                    staged,
                    unstaged,
                    untracked: false,
                    conflicted: false,
                    status_kind: status_code_label(kind_ch).to_string(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("u ") {
            // `u XY sub m1 m2 m3 mW h1 h2 h3 path` -> 10 fields before path
            let parts: Vec<&str> = rest.splitn(10, ' ').collect();
            if parts.len() == 10 {
                let xy: Vec<char> = parts[0].chars().collect();
                let x = *xy.first().unwrap_or(&'U');
                let y = *xy.get(1).unwrap_or(&'U');
                status.changes.push(GitFileChange {
                    path: parts[9].to_string(),
                    orig_path: None,
                    index_status: Some(x.to_string()),
                    worktree_status: Some(y.to_string()),
                    staged: false,
                    unstaged: false,
                    untracked: false,
                    conflicted: true,
                    status_kind: "conflicted".to_string(),
                });
            }
        } else if let Some(path) = line.strip_prefix("? ") {
            status.changes.push(GitFileChange {
                path: path.to_string(),
                orig_path: None,
                index_status: None,
                worktree_status: Some("?".to_string()),
                staged: false,
                unstaged: false,
                untracked: true,
                conflicted: false,
                status_kind: "untracked".to_string(),
            });
        }
    }

    let conflicted_count = status.changes.iter().filter(|c| c.conflicted).count();
    let mut is_merging = false;
    let state = detect_repo_state(git_dir, conflicted_count, &mut is_merging);
    status.is_merging = is_merging;
    status.repo_state = if state == "clean" && !status.changes.is_empty() {
        "dirty".to_string()
    } else {
        state
    };
    status
}

pub fn get_repository_status(workspace_raw: &str) -> Result<GitRepositoryStatus, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let ws_str = workspace.to_string_lossy().into_owned();
    let git = discover_git();
    if !git.available {
        return Ok(empty_status(
            git,
            ws_str,
            false,
            Some("Git executable not detected on this system.".to_string()),
        ));
    }

    let Some((repo_root, git_dir)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Ok(empty_status(git, ws_str, false, None));
    };

    let out = run_git_sync(
        &repo_root,
        &[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--untracked-files=all",
            "--renames",
        ],
        None,
        true,
    )?;

    if !out.success {
        return Ok(empty_status(
            git,
            ws_str,
            true,
            Some(out.combined_error_message()),
        ));
    }

    Ok(parse_porcelain_v2_z(
        &out.stdout,
        &git_dir,
        git,
        ws_str,
        repo_root.to_string_lossy().into_owned(),
    ))
}

pub fn init_repository(workspace_raw: &str) -> Result<GitRepositoryStatus, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let out = run_git_sync(&workspace, &["init"], None, false)?;
    if !out.success {
        return Err(out.combined_error_message());
    }
    get_repository_status(&workspace.to_string_lossy())
}

use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::{run_git_sync, validate_repo_relative_path};
use crate::git::status::resolve_repo_root_and_git_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffLine {
    pub kind: String, // "context" | "add" | "del" | "no-newline"
    pub text: String,
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitDiffHunk {
    pub id: usize,
    pub header: String,
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub lines: Vec<GitDiffLine>,
    pub patch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitFileDiffPayload {
    pub file_path: String,
    pub scope: String, // "working" | "staged" | "head" | "commit"
    pub is_binary: bool,
    pub is_new: bool,
    pub is_deleted: bool,
    pub original_content: String,
    pub modified_content: String,
    pub hunks: Vec<GitDiffHunk>,
    pub can_hunk_stage: bool,
    pub unsupported_reason: Option<String>,
}

fn parse_hunk_header(header_line: &str) -> Option<(usize, usize, usize, usize)> {
    // Format: `@@ -oldStart[,oldCount] +newStart[,newCount] @@...`
    let after_prefix = header_line.strip_prefix("@@ -")?;
    let end_marker = after_prefix.find(" @@")?;
    let coords = &after_prefix[..end_marker];
    let mut parts = coords.split(" +");
    let old_part = parts.next()?;
    let new_part = parts.next()?;

    let (old_start, old_count) = parse_range(old_part)?;
    let (new_start, new_count) = parse_range(new_part)?;
    Some((old_start, old_count, new_start, new_count))
}

fn parse_range(spec: &str) -> Option<(usize, usize)> {
    if let Some((start_s, count_s)) = spec.split_once(',') {
        Some((start_s.parse().ok()?, count_s.parse().ok()?))
    } else {
        Some((spec.parse().ok()?, 1))
    }
}

fn split_bytes_preserve_lines(bytes: &[u8]) -> Vec<&[u8]> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut start = 0;
    for (idx, b) in bytes.iter().enumerate() {
        if *b == b'\n' {
            out.push(&bytes[start..=idx]);
            start = idx + 1;
        }
    }
    if start < bytes.len() {
        out.push(&bytes[start..]);
    }
    out
}

fn strip_line_ending(line: &str) -> &str {
    let no_lf = line.strip_suffix('\n').unwrap_or(line);
    no_lf.strip_suffix('\r').unwrap_or(no_lf)
}

/// Parses unified diff raw bytes into structured hunks with standalone single-hunk
/// patches that preserve exact CRLF/LF bytes for `git apply --cached`.
pub fn parse_unified_diff_bytes(raw_bytes: &[u8]) -> (bool, Vec<GitDiffHunk>) {
    if raw_bytes.is_empty() {
        return (false, Vec::new());
    }

    let lines = split_bytes_preserve_lines(raw_bytes);
    let mut header_chunks: Vec<&[u8]> = Vec::new();
    let mut hunks: Vec<GitDiffHunk> = Vec::new();
    let mut current_hunk_raw: Vec<&[u8]> = Vec::new();
    let mut in_hunks = false;

    for raw_line in lines {
        let line_str = String::from_utf8_lossy(raw_line);
        let stripped = strip_line_ending(&line_str);

        if stripped.starts_with("Binary files ") || stripped == "GIT binary patch" {
            return (true, Vec::new());
        }

        if stripped.starts_with("@@ ") {
            if in_hunks && !current_hunk_raw.is_empty() {
                if let Some(hunk) = finalize_hunk(hunks.len(), &header_chunks, &current_hunk_raw) {
                    hunks.push(hunk);
                }
                current_hunk_raw.clear();
            }
            in_hunks = true;
            current_hunk_raw.push(raw_line);
        } else if in_hunks {
            current_hunk_raw.push(raw_line);
        } else {
            header_chunks.push(raw_line);
        }
    }

    if in_hunks && !current_hunk_raw.is_empty() {
        if let Some(hunk) = finalize_hunk(hunks.len(), &header_chunks, &current_hunk_raw) {
            hunks.push(hunk);
        }
    }

    (false, hunks)
}

fn finalize_hunk(id: usize, header_chunks: &[&[u8]], hunk_raw: &[&[u8]]) -> Option<GitDiffHunk> {
    let header_lossy = String::from_utf8_lossy(hunk_raw.first()?);
    let header_clean = strip_line_ending(&header_lossy).to_string();
    let (old_start, old_count, new_start, new_count) = parse_hunk_header(&header_clean)?;

    let mut patch_bytes: Vec<u8> = Vec::new();
    for h in header_chunks {
        patch_bytes.extend_from_slice(h);
    }
    for r in hunk_raw {
        patch_bytes.extend_from_slice(r);
    }
    if !patch_bytes.ends_with(b"\n") {
        patch_bytes.push(b'\n');
    }

    let mut parsed_lines = Vec::new();
    let mut old_cur = old_start;
    let mut new_cur = new_start;

    for raw in hunk_raw.iter().skip(1) {
        let line_str = String::from_utf8_lossy(raw);
        let text_no_nl = strip_line_ending(&line_str);
        if let Some(content) = text_no_nl.strip_prefix('+') {
            parsed_lines.push(GitDiffLine {
                kind: "add".to_string(),
                text: content.to_string(),
                old_line: None,
                new_line: Some(new_cur),
            });
            new_cur += 1;
        } else if let Some(content) = text_no_nl.strip_prefix('-') {
            parsed_lines.push(GitDiffLine {
                kind: "del".to_string(),
                text: content.to_string(),
                old_line: Some(old_cur),
                new_line: None,
            });
            old_cur += 1;
        } else if let Some(content) = text_no_nl.strip_prefix(' ') {
            parsed_lines.push(GitDiffLine {
                kind: "context".to_string(),
                text: content.to_string(),
                old_line: Some(old_cur),
                new_line: Some(new_cur),
            });
            old_cur += 1;
            new_cur += 1;
        } else if text_no_nl.starts_with("\\ No newline at end of file") {
            parsed_lines.push(GitDiffLine {
                kind: "no-newline".to_string(),
                text: text_no_nl.to_string(),
                old_line: None,
                new_line: None,
            });
        }
    }

    Some(GitDiffHunk {
        id,
        header: header_clean,
        old_start,
        old_count,
        new_start,
        new_count,
        lines: parsed_lines,
        patch: String::from_utf8_lossy(&patch_bytes).into_owned(),
    })
}

fn read_git_object_text(repo_root: &Path, spec: &str) -> Result<(bool, String), String> {
    let out = run_git_sync(repo_root, &["cat-file", "-e", spec], None, true)?;
    if !out.success {
        return Ok((false, String::new()));
    }
    let show = run_git_sync(repo_root, &["show", spec], None, true)?;
    if !show.success {
        return Ok((false, String::new()));
    }
    if show.stdout.contains(&0) {
        return Ok((true, String::new()));
    }
    Ok((false, String::from_utf8_lossy(&show.stdout).into_owned()))
}

fn read_worktree_text(repo_root: &Path, rel_path: &str) -> Result<(bool, bool, String), String> {
    let abs = repo_root.join(rel_path);
    if !abs.exists() || abs.is_dir() {
        return Ok((false, false, String::new()));
    }
    let bytes =
        fs::read(&abs).map_err(|err| format!("Failed to read '{}': {err}", abs.display()))?;
    if bytes.contains(&0) {
        return Ok((true, true, String::new()));
    }
    Ok((true, false, String::from_utf8_lossy(&bytes).into_owned()))
}

fn resolve_repo_from_workspace(workspace_raw: &str) -> Result<std::path::PathBuf, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };
    Ok(repo_root)
}

pub fn get_file_diff(
    workspace_raw: &str,
    rel_path_raw: &str,
    scope: &str,
    commit_hash: Option<&str>,
) -> Result<GitFileDiffPayload, String> {
    let repo_root = resolve_repo_from_workspace(workspace_raw)?;
    let rel_path = validate_repo_relative_path(rel_path_raw)?;

    let (orig_spec, mod_spec, diff_args): (Option<String>, Option<String>, Vec<String>) =
        match scope {
            "working" => (
                Some(format!(":{rel_path}")),
                None,
                vec![
                    "diff".into(),
                    "--unified=3".into(),
                    "--no-color".into(),
                    "--no-ext-diff".into(),
                    "--".into(),
                    rel_path.clone(),
                ],
            ),
            "staged" => (
                Some(format!("HEAD:{rel_path}")),
                Some(format!(":{rel_path}")),
                vec![
                    "diff".into(),
                    "--cached".into(),
                    "--unified=3".into(),
                    "--no-color".into(),
                    "--no-ext-diff".into(),
                    "--".into(),
                    rel_path.clone(),
                ],
            ),
            "head" => (
                Some(format!("HEAD:{rel_path}")),
                None,
                vec![
                    "diff".into(),
                    "HEAD".into(),
                    "--unified=3".into(),
                    "--no-color".into(),
                    "--no-ext-diff".into(),
                    "--".into(),
                    rel_path.clone(),
                ],
            ),
            "commit" => {
                let hash = commit_hash
                    .filter(|h| !h.trim().is_empty())
                    .ok_or_else(|| "Missing commit hash for commit diff.".to_string())?;
                (
                    Some(format!("{hash}^:{rel_path}")),
                    Some(format!("{hash}:{rel_path}")),
                    vec![
                        "diff".into(),
                        "--unified=3".into(),
                        "--no-color".into(),
                        "--no-ext-diff".into(),
                        format!("{hash}^"),
                        hash.to_string(),
                        "--".into(),
                        rel_path.clone(),
                    ],
                )
            }
            other => return Err(format!("Unsupported diff scope '{other}'.")),
        };

    let (orig_bin, original_content) = match orig_spec {
        Some(ref spec) => read_git_object_text(&repo_root, spec)?,
        None => (false, String::new()),
    };

    let (mod_exists, mod_bin, modified_content) = match mod_spec {
        Some(ref spec) => {
            let check = run_git_sync(&repo_root, &["cat-file", "-e", spec], None, true)?;
            if !check.success {
                (false, false, String::new())
            } else {
                let (bin, text) = read_git_object_text(&repo_root, spec)?;
                (true, bin, text)
            }
        }
        None => read_worktree_text(&repo_root, &rel_path)?,
    };

    let arg_refs: Vec<&str> = diff_args.iter().map(String::as_str).collect();
    let diff_out = run_git_sync(&repo_root, &arg_refs, None, true)?;
    let (diff_bin, hunks) = if diff_out.success {
        parse_unified_diff_bytes(&diff_out.stdout)
    } else if scope == "commit" {
        // Handle root commit without parent (`hash^` does not exist)
        let hash = commit_hash.unwrap_or("HEAD");
        let root_args = [
            "show",
            "--unified=3",
            "--no-color",
            "--format=",
            hash,
            "--",
            &rel_path,
        ];
        let fallback = run_git_sync(&repo_root, &root_args, None, true)?;
        parse_unified_diff_bytes(&fallback.stdout)
    } else {
        (false, Vec::new())
    };

    let is_binary = orig_bin || mod_bin || diff_bin;
    let is_new = original_content.is_empty() && mod_exists && !is_binary;
    let is_deleted = !mod_exists && (!original_content.is_empty() || !hunks.is_empty());

    let can_hunk_stage =
        !is_binary && (scope == "working" || scope == "staged") && !hunks.is_empty();
    let unsupported_reason = if is_binary {
        Some("Binary file diff and hunk staging are not supported.".to_string())
    } else if scope == "working" && hunks.is_empty() && mod_exists && original_content.is_empty() {
        Some("Untracked files can be inspected here and staged at the file level.".to_string())
    } else {
        None
    };

    Ok(GitFileDiffPayload {
        file_path: rel_path,
        scope: scope.to_string(),
        is_binary,
        is_new,
        is_deleted,
        original_content,
        modified_content,
        hunks,
        can_hunk_stage,
        unsupported_reason,
    })
}

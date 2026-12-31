use crate::filesystem::file_io::write_text_file;
use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::runner::{run_git_sync, validate_repo_relative_path};
use crate::git::status::resolve_repo_root_and_git_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitConflictRegion {
    pub id: usize,
    pub start_line: usize,
    pub end_line: usize,
    pub current_label: String,
    pub incoming_label: String,
    pub current_content: String,
    pub incoming_content: String,
    pub raw_block: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitConflictFilePayload {
    pub file_path: String,
    pub current_stage_content: String,
    pub incoming_stage_content: String,
    pub working_content: String,
    pub line_ending: String,
    pub too_complex: bool,
    pub regions: Vec<GitConflictRegion>,
    pub unresolved_count: usize,
}

fn read_stage_blob(repo_root: &Path, stage: u8, rel_path: &str) -> String {
    let spec = format!(":{stage}:{rel_path}");
    match run_git_sync(repo_root, &["show", &spec], None, true) {
        Ok(out) if out.success && !out.stdout.contains(&0) => {
            String::from_utf8_lossy(&out.stdout).into_owned()
        }
        _ => String::new(),
    }
}

pub fn has_conflict_markers(content: &str) -> bool {
    content.lines().any(|line| {
        let trimmed = line.trim_end_matches('\r');
        trimmed.starts_with("<<<<<<<")
            || trimmed == "======="
            || trimmed.starts_with("======= ")
            || trimmed.starts_with(">>>>>>>")
    })
}

/// Parses Git merge conflict blocks (`<<<<<<<` / `=======` / `>>>>>>>`) safely.
/// Marks `too_complex = true` if nested or malformed conflict markers are detected.
pub fn parse_conflict_regions(content: &str) -> (bool, Vec<GitConflictRegion>) {
    enum State {
        Outside,
        Current {
            start_line: usize,
            current_label: String,
            current_lines: Vec<String>,
            raw_lines: Vec<String>,
        },
        Base {
            start_line: usize,
            current_label: String,
            current_lines: Vec<String>,
            raw_lines: Vec<String>,
        },
        Incoming {
            start_line: usize,
            current_label: String,
            current_lines: Vec<String>,
            incoming_lines: Vec<String>,
            raw_lines: Vec<String>,
        },
    }

    let mut state = State::Outside;
    let mut regions = Vec::new();
    let mut too_complex = false;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let clean = raw_line.trim_end_matches('\r');

        match &mut state {
            State::Outside => {
                if let Some(rest) = clean.strip_prefix("<<<<<<<") {
                    state = State::Current {
                        start_line: line_no,
                        current_label: rest.trim().to_string(),
                        current_lines: Vec::new(),
                        raw_lines: vec![clean.to_string()],
                    };
                } else if clean == "=======" || clean.starts_with(">>>>>>>") {
                    too_complex = true;
                }
            }
            State::Current {
                start_line,
                current_label,
                current_lines,
                raw_lines,
            } => {
                if clean.starts_with("<<<<<<<") || clean.starts_with(">>>>>>>") {
                    too_complex = true;
                    break;
                } else if clean.starts_with("|||||||") {
                    raw_lines.push(clean.to_string());
                    state = State::Base {
                        start_line: *start_line,
                        current_label: current_label.clone(),
                        current_lines: std::mem::take(current_lines),
                        raw_lines: std::mem::take(raw_lines),
                    };
                } else if clean == "=======" {
                    raw_lines.push(clean.to_string());
                    state = State::Incoming {
                        start_line: *start_line,
                        current_label: current_label.clone(),
                        current_lines: std::mem::take(current_lines),
                        incoming_lines: Vec::new(),
                        raw_lines: std::mem::take(raw_lines),
                    };
                } else {
                    current_lines.push(clean.to_string());
                    raw_lines.push(clean.to_string());
                }
            }
            State::Base {
                start_line,
                current_label,
                current_lines,
                raw_lines,
            } => {
                if clean.starts_with("<<<<<<<") || clean.starts_with(">>>>>>>") {
                    too_complex = true;
                    break;
                } else if clean == "=======" {
                    raw_lines.push(clean.to_string());
                    state = State::Incoming {
                        start_line: *start_line,
                        current_label: current_label.clone(),
                        current_lines: std::mem::take(current_lines),
                        incoming_lines: Vec::new(),
                        raw_lines: std::mem::take(raw_lines),
                    };
                } else {
                    raw_lines.push(clean.to_string());
                }
            }
            State::Incoming {
                start_line,
                current_label,
                current_lines,
                incoming_lines,
                raw_lines,
            } => {
                if clean.starts_with("<<<<<<<") || clean == "=======" {
                    too_complex = true;
                    break;
                } else if let Some(rest) = clean.strip_prefix(">>>>>>>") {
                    raw_lines.push(clean.to_string());
                    regions.push(GitConflictRegion {
                        id: regions.len(),
                        start_line: *start_line,
                        end_line: line_no,
                        current_label: current_label.clone(),
                        incoming_label: rest.trim().to_string(),
                        current_content: current_lines.join("\n"),
                        incoming_content: incoming_lines.join("\n"),
                        raw_block: raw_lines.join("\n"),
                    });
                    state = State::Outside;
                } else {
                    incoming_lines.push(clean.to_string());
                    raw_lines.push(clean.to_string());
                }
            }
        }
    }

    if !matches!(state, State::Outside) {
        too_complex = true;
    }

    if too_complex {
        return (true, Vec::new());
    }
    (false, regions)
}

pub fn load_conflict_file(
    workspace_raw: &str,
    rel_path_raw: &str,
) -> Result<GitConflictFilePayload, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };
    let rel_path = validate_repo_relative_path(rel_path_raw)?;
    let abs_path = repo_root.join(&rel_path);
    if !abs_path.is_file() {
        return Err(format!(
            "Conflicted file '{rel_path}' does not exist in working tree."
        ));
    }

    let bytes = fs::read(&abs_path)
        .map_err(|err| format!("Failed to read conflict file '{rel_path}': {err}"))?;
    if bytes.contains(&0) {
        return Err(format!(
            "'{rel_path}' appears to be binary; resolve it using Git checkout/theirs/ours in terminal."
        ));
    }

    let working_content =
        String::from_utf8(bytes).map_err(|_| format!("'{rel_path}' is not valid UTF-8."))?;
    let line_ending = if working_content.contains("\r\n") {
        "CRLF".to_string()
    } else {
        "LF".to_string()
    };

    let current_stage_content = read_stage_blob(&repo_root, 2, &rel_path);
    let incoming_stage_content = read_stage_blob(&repo_root, 3, &rel_path);
    let (too_complex, regions) = parse_conflict_regions(&working_content);

    let unresolved_count = if too_complex {
        usize::from(has_conflict_markers(&working_content))
    } else {
        regions.len()
    };

    Ok(GitConflictFilePayload {
        file_path: rel_path,
        current_stage_content,
        incoming_stage_content,
        working_content,
        line_ending,
        too_complex,
        regions,
        unresolved_count,
    })
}

pub fn save_conflict_resolution(
    workspace_raw: &str,
    rel_path_raw: &str,
    content: &str,
    line_ending: Option<&str>,
    mark_resolved: bool,
) -> Result<(), String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };
    let rel_path = validate_repo_relative_path(rel_path_raw)?;

    if mark_resolved && has_conflict_markers(content) {
        return Err(
            "Unresolved conflict markers (<<<<<<< / ======= / >>>>>>>) still remain in the result. Resolve all conflicts before marking this file resolved."
                .to_string(),
        );
    }

    let abs_path = repo_root.join(&rel_path);
    write_text_file(&abs_path.to_string_lossy(), content, line_ending)?;

    if mark_resolved {
        let out = run_git_sync(&repo_root, &["add", "--", &rel_path], None, false)?;
        if !out.success {
            return Err(out.combined_error_message());
        }
    }

    Ok(())
}

pub fn abort_merge(workspace_raw: &str) -> Result<String, String> {
    let workspace = validate_workspace_root(workspace_raw)?;
    let Some((repo_root, _)) = resolve_repo_root_and_git_dir(&workspace)? else {
        return Err("Opened workspace is not a Git repository.".to_string());
    };
    let out = run_git_sync(&repo_root, &["merge", "--abort"], None, false)?;
    if !out.success {
        return Err(out.combined_error_message());
    }
    Ok("Merge aborted.".to_string())
}

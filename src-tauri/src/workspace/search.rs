use crate::ai::permissions::is_sensitive_agent_path;
use crate::filesystem::path_guard::{
    canonicalize_clean, resolve_within_workspace, validate_workspace_root,
};
use crate::workspace::watcher::WorkspaceWatcherState;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const IGNORED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    ".venv",
    "venv",
    "__pycache__",
    "dist",
    "build",
    ".next",
    ".svelte-kit",
];

const MAX_SEARCH_FILE_BYTES: u64 = 1024 * 1024; // 1 MB cap per text file

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFileMatch {
    pub path: String,
    pub relative_path: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSearchMatch {
    pub path: String,
    pub relative_path: String,
    pub line: usize,
    pub column: usize,
    pub line_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceTextSearchResponse {
    pub matches: Vec<WorkspaceSearchMatch>,
    pub file_count: usize,
    pub total_matches: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceReplaceResult {
    pub files_modified: usize,
    pub replacements: usize,
}

fn should_skip_dir(name: &str) -> bool {
    IGNORED_DIRS
        .iter()
        .any(|ignored| ignored.eq_ignore_ascii_case(name))
}

fn collect_workspace_files(
    ws_canon: &Path,
    dir: &Path,
    out: &mut Vec<(std::path::PathBuf, String)>,
    max_files: usize,
) {
    if out.len() >= max_files {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if meta.is_dir() {
            if !should_skip_dir(&name) {
                dirs.push(p);
            }
        } else if meta.is_file() && meta.len() <= MAX_SEARCH_FILE_BYTES {
            files.push(p);
        }
    }
    files.sort();
    dirs.sort();
    for f in files {
        if out.len() >= max_files {
            return;
        }
        if let Ok(canon) = canonicalize_clean(&f) {
            if canon.starts_with(ws_canon) && is_sensitive_agent_path(&canon, &[]).is_none() {
                let rel = canon
                    .strip_prefix(ws_canon)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| canon.to_string_lossy().replace('\\', "/"));
                out.push((canon, rel));
            }
        }
    }
    for d in dirs {
        if out.len() >= max_files {
            return;
        }
        collect_workspace_files(ws_canon, &d, out, max_files);
    }
}

pub fn search_workspace_file_paths(
    workspace_root: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<WorkspaceFileMatch>, String> {
    let ws_canon = validate_workspace_root(workspace_root)?;
    let mut all_files = Vec::new();
    collect_workspace_files(&ws_canon, &ws_canon, &mut all_files, 5000);

    let q = query.trim().to_ascii_lowercase();
    let cap = limit.clamp(1, 300);

    let mut scored: Vec<(u8, WorkspaceFileMatch)> = Vec::new();
    for (abs_path, rel) in all_files {
        let name = abs_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        if q.is_empty() {
            scored.push((
                2,
                WorkspaceFileMatch {
                    path: abs_path.to_string_lossy().into_owned(),
                    relative_path: rel,
                    name,
                },
            ));
            continue;
        }
        let name_lower = name.to_ascii_lowercase();
        let rel_lower = rel.to_ascii_lowercase();
        if name_lower.starts_with(&q) {
            scored.push((
                0,
                WorkspaceFileMatch {
                    path: abs_path.to_string_lossy().into_owned(),
                    relative_path: rel,
                    name,
                },
            ));
        } else if name_lower.contains(&q) {
            scored.push((
                1,
                WorkspaceFileMatch {
                    path: abs_path.to_string_lossy().into_owned(),
                    relative_path: rel,
                    name,
                },
            ));
        } else if rel_lower.contains(&q) {
            scored.push((
                2,
                WorkspaceFileMatch {
                    path: abs_path.to_string_lossy().into_owned(),
                    relative_path: rel,
                    name,
                },
            ));
        }
    }

    scored.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.relative_path.cmp(&b.1.relative_path))
    });
    Ok(scored.into_iter().take(cap).map(|(_, m)| m).collect())
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn find_line_match_columns(
    line: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let hay_owned;
    let needle_owned;
    let (hay, needle) = if case_sensitive {
        (line, query)
    } else {
        hay_owned = line.to_ascii_lowercase();
        needle_owned = query.to_ascii_lowercase();
        (hay_owned.as_str(), needle_owned.as_str())
    };
    let hay_bytes = hay.as_bytes();
    let needle_len = needle.len();
    let mut cols = Vec::new();
    let mut start = 0usize;
    while start <= hay.len() {
        let Some(rel_idx) = hay[start..].find(needle) else {
            break;
        };
        let byte_idx = start + rel_idx;
        let end_idx = byte_idx + needle_len;
        let word_ok = if whole_word {
            let left_ok = byte_idx == 0 || !is_word_byte(hay_bytes[byte_idx - 1]);
            let right_ok = end_idx >= hay_bytes.len() || !is_word_byte(hay_bytes[end_idx]);
            left_ok && right_ok
        } else {
            true
        };
        if word_ok {
            let col = line[..byte_idx].chars().count() + 1;
            cols.push(col);
        }
        start = end_idx.max(start + 1);
    }
    cols
}

pub fn search_workspace_content(
    workspace_root: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
    include_filter: Option<&str>,
    limit: usize,
) -> Result<WorkspaceTextSearchResponse, String> {
    let ws_canon = validate_workspace_root(workspace_root)?;
    if query.is_empty() {
        return Ok(WorkspaceTextSearchResponse {
            matches: Vec::new(),
            file_count: 0,
            total_matches: 0,
            truncated: false,
        });
    }

    let filter = include_filter
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());

    let mut files = Vec::new();
    collect_workspace_files(&ws_canon, &ws_canon, &mut files, 4000);

    let cap = limit.clamp(1, 500);
    let mut matches = Vec::new();
    let mut matched_files = HashSet::new();
    let mut truncated = false;

    for (abs_path, rel) in files {
        if let Some(ref flt) = filter {
            if !rel.to_ascii_lowercase().contains(flt) {
                continue;
            }
        }
        let Ok(bytes) = fs::read(&abs_path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let Ok(text) = String::from_utf8(bytes) else {
            continue;
        };
        let path_str = abs_path.to_string_lossy().into_owned();
        for (line_idx, raw_line) in text.lines().enumerate() {
            let cols = find_line_match_columns(raw_line, query, case_sensitive, whole_word);
            for col in cols {
                matched_files.insert(path_str.clone());
                matches.push(WorkspaceSearchMatch {
                    path: path_str.clone(),
                    relative_path: rel.clone(),
                    line: line_idx + 1,
                    column: col,
                    line_text: raw_line.chars().take(240).collect(),
                });
                if matches.len() >= cap {
                    truncated = true;
                    break;
                }
            }
            if truncated {
                break;
            }
        }
        if truncated {
            break;
        }
    }

    Ok(WorkspaceTextSearchResponse {
        total_matches: matches.len(),
        file_count: matched_files.len(),
        matches,
        truncated,
    })
}

pub fn replace_workspace_text(
    watcher: &WorkspaceWatcherState,
    workspace_root: &str,
    query: &str,
    replacement: &str,
    case_sensitive: bool,
    whole_word: bool,
    file_paths: &[String],
) -> Result<WorkspaceReplaceResult, String> {
    if query.is_empty() {
        return Err("Search query must not be empty.".to_string());
    }
    let ws_canon = validate_workspace_root(workspace_root)?;
    let mut files_modified = 0usize;
    let mut total_replacements = 0usize;

    for raw_path in file_paths {
        let resolved = resolve_within_workspace(&ws_canon, raw_path, false)?;
        if is_sensitive_agent_path(&resolved, &[]).is_some() || !resolved.is_file() {
            continue;
        }
        let Ok(bytes) = fs::read(&resolved) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let Ok(original) = String::from_utf8(bytes) else {
            continue;
        };

        let mut next = String::with_capacity(original.len());
        let mut count_in_file = 0usize;

        if case_sensitive && !whole_word {
            count_in_file = original.matches(query).count();
            if count_in_file > 0 {
                next = original.replace(query, replacement);
            }
        } else {
            let mut offset = 0usize;
            for line in original.split_inclusive('\n') {
                let cols = find_line_match_columns(line, query, case_sensitive, whole_word);
                if cols.is_empty() {
                    next.push_str(line);
                } else {
                    let hay_lower;
                    let needle_lower;
                    let (hay, needle) = if case_sensitive {
                        (line, query)
                    } else {
                        hay_lower = line.to_ascii_lowercase();
                        needle_lower = query.to_ascii_lowercase();
                        (hay_lower.as_str(), needle_lower.as_str())
                    };
                    let mut cursor = 0usize;
                    let bytes_hay = hay.as_bytes();
                    while cursor <= hay.len() {
                        let Some(rel_idx) = hay[cursor..].find(needle) else {
                            next.push_str(&line[cursor..]);
                            break;
                        };
                        let byte_idx = cursor + rel_idx;
                        let end_idx = byte_idx + needle.len();
                        let word_ok = if whole_word {
                            let left_ok = byte_idx == 0 || !is_word_byte(bytes_hay[byte_idx - 1]);
                            let right_ok =
                                end_idx >= bytes_hay.len() || !is_word_byte(bytes_hay[end_idx]);
                            left_ok && right_ok
                        } else {
                            true
                        };
                        if word_ok {
                            next.push_str(&line[cursor..byte_idx]);
                            next.push_str(replacement);
                            count_in_file += 1;
                        } else {
                            next.push_str(&line[cursor..end_idx]);
                        }
                        cursor = end_idx;
                    }
                }
                offset += line.len();
            }
            let _ = offset;
        }

        if count_in_file > 0 {
            watcher.record_internal_write(&resolved);
            fs::write(&resolved, next.as_bytes())
                .map_err(|err| format!("Failed writing '{}': {err}", resolved.display()))?;
            files_modified += 1;
            total_replacements += count_in_file;
        }
    }

    Ok(WorkspaceReplaceResult {
        files_modified,
        replacements: total_replacements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn searches_files_content_and_replaces_safely_within_workspace() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let ws = std::env::temp_dir().join(format!("sutra-ws-search-{nanos}"));
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::write(
            ws.join("src/main.ts"),
            "const foo = 1;\nconst foobar = foo + 2;\n",
        )
        .unwrap();
        fs::write(ws.join(".env"), "foo=secret").unwrap();

        let ws_str = ws.to_string_lossy().into_owned();
        let files = search_workspace_file_paths(&ws_str, "main", 20).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].relative_path, "src/main.ts");

        // Whole word excludes 'foobar' and .env is excluded automatically
        let res = search_workspace_content(&ws_str, "foo", true, true, None, 50).unwrap();
        assert_eq!(res.total_matches, 2);
        assert_eq!(res.file_count, 1);

        let watcher = WorkspaceWatcherState::new();
        let rep = replace_workspace_text(
            &watcher,
            &ws_str,
            "foo",
            "bar",
            true,
            true,
            &[files[0].path.clone()],
        )
        .unwrap();
        assert_eq!(rep.files_modified, 1);
        assert_eq!(rep.replacements, 2);
        assert_eq!(
            fs::read_to_string(ws.join("src/main.ts")).unwrap(),
            "const bar = 1;\nconst foobar = bar + 2;\n"
        );

        let _ = fs::remove_dir_all(&ws);
    }
}

use crate::ai::context::{
    inspect_project_summary, read_file_range_safe, search_workspace_code, search_workspace_files,
};
use crate::ai::permissions::{
    authorize_path, is_sensitive_agent_path, to_workspace_relative, PathAccessMode,
    PathAuthorizationResult,
};
use crate::ai::tools::registry::ToolExecContext;
use crate::filesystem::directory::list_directory_entries as fs_list_directory;
use crate::filesystem::file_io::read_text_file;
use crate::filesystem::path_guard::{canonicalize_clean, is_symlink_or_reparse};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

fn should_skip_walk_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "node_modules" | "target" | ".venv" | "venv" | "__pycache__" | "dist" | "build"
    )
}

pub fn handle_list_files(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let filter = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(200)
        .clamp(1, 500) as usize;
    let files = search_workspace_files(
        Path::new(ws),
        filter,
        limit,
        &ctx.settings.extra_sensitive_patterns,
    );
    Ok(json!({ "count": files.len(), "files": files }))
}

pub fn handle_list_directory(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let target = args
        .get("path")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(ws);
    let auth = authorize_path(
        target,
        Some(Path::new(ws)),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };
    let entries = fs_list_directory(ws, &canon.to_string_lossy(), false)?;
    let rel_dir = to_workspace_relative(Path::new(ws), &canon);
    let rel_entries: Vec<Value> = entries
        .into_iter()
        .map(|e| {
            let rel_path = if rel_dir == "." {
                e.name.clone()
            } else {
                format!("{rel_dir}/{}", e.name)
            };
            json!({
                "name": e.name,
                "relativePath": rel_path,
                "isDir": e.is_dir,
                "hasChildren": e.has_children,
            })
        })
        .collect();
    Ok(json!({
        "directory": rel_dir,
        "count": rel_entries.len(),
        "entries": rel_entries
    }))
}

pub fn handle_search_files(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    handle_list_files(args, ctx)
}

pub fn handle_search_code(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let query = args
        .get("query")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Parameter 'query' is required.".to_string())?;
    let file_filter = args.get("fileFilter").and_then(|v| v.as_str());
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(60)
        .clamp(1, 200) as usize;
    let hits = search_workspace_code(
        Path::new(ws),
        query,
        file_filter,
        limit,
        &ctx.settings.extra_sensitive_patterns,
    );
    Ok(json!({ "query": query, "count": hits.len(), "hits": hits }))
}

pub fn handle_read_file(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let raw_path = args
        .get("path")
        .or_else(|| args.get("filePath"))
        .or_else(|| args.get("file_path"))
        .or_else(|| args.get("target"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
    let auth = authorize_path(
        raw_path,
        Some(Path::new(ws)),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. } => {
            return Err(format!("Blocked sensitive file access: {reason}."));
        }
        PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };
    let rel_path = to_workspace_relative(Path::new(ws), &canon);
    if canon.is_dir() {
        return Err(format!(
            "'{rel_path}' is a directory; use 'list_directory' or 'inspect_directory_tree' instead."
        ));
    }

    let (raw_content, line_ending) = match read_text_file(&canon.to_string_lossy()) {
        Ok(res) => (res.content, res.line_ending),
        Err(err) => {
            let bytes = fs::read(&canon)
                .map_err(|io_err| format!("Failed reading '{rel_path}': {io_err}"))?;
            if bytes.contains(&0) {
                return Err(err);
            }
            let lossy = String::from_utf8_lossy(&bytes).into_owned();
            let le = if lossy.contains("\r\n") { "CRLF" } else { "LF" };
            (lossy.replace("\r\n", "\n"), le.to_string())
        }
    };
    let cleaned = raw_content.trim_start_matches('\u{feff}');
    let total_lines = cleaned.lines().count();
    let max_chars = 64_000usize;
    let total_chars = cleaned.chars().count();
    let truncated = total_chars > max_chars;
    let content: String = if truncated {
        cleaned.chars().take(max_chars).collect()
    } else {
        cleaned.to_string()
    };
    Ok(json!({
        "relativePath": rel_path,
        "totalLines": total_lines,
        "lineEnding": line_ending,
        "truncated": truncated,
        "hint": if truncated { Some("File was truncated at 64,000 characters; use read_file_range(path, startLine, endLine) to read remaining sections.") } else { None },
        "content": content,
    }))
}

pub fn handle_read_file_range(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let raw_path = args
        .get("path")
        .or_else(|| args.get("filePath"))
        .or_else(|| args.get("file_path"))
        .or_else(|| args.get("target"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
    let start_line = args
        .get("startLine")
        .or_else(|| args.get("start_line"))
        .and_then(|v| v.as_u64())
        .unwrap_or(1) as usize;
    let end_line = args
        .get("endLine")
        .or_else(|| args.get("end_line"))
        .and_then(|v| v.as_u64())
        .unwrap_or((start_line + 120) as u64) as usize;
    let auth = authorize_path(
        raw_path,
        Some(Path::new(ws)),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };
    let rel_path = to_workspace_relative(Path::new(ws), &canon);
    let (excerpt, total_lines) = read_file_range_safe(&canon, start_line, end_line)?;
    Ok(json!({
        "relativePath": rel_path,
        "startLine": start_line,
        "endLine": end_line,
        "totalLines": total_lines,
        "content": excerpt,
    }))
}

pub fn handle_inspect_file_metadata(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let raw_path = args
        .get("path")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "Parameter 'path' is required.".to_string())?;
    let auth = authorize_path(
        raw_path,
        Some(Path::new(ws)),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };
    let meta = fs::symlink_metadata(&canon)
        .map_err(|err| format!("Unable to inspect '{}': {err}", canon.display()))?;
    let rel_path = to_workspace_relative(Path::new(ws), &canon);
    let modified_epoch_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    let line_count = if meta.is_file() && meta.len() <= 2 * 1024 * 1024 {
        read_text_file(&canon.to_string_lossy())
            .ok()
            .map(|r| r.content.lines().count())
    } else {
        None
    };
    let ext = canon
        .extension()
        .and_then(|e| e.to_str())
        .map(ToString::to_string);

    Ok(json!({
        "relativePath": rel_path,
        "isDir": meta.is_dir(),
        "isFile": meta.is_file(),
        "isSymlink": is_symlink_or_reparse(&meta),
        "isReadOnly": meta.permissions().readonly(),
        "sizeBytes": meta.len(),
        "lineCount": line_count,
        "extension": ext,
        "modifiedEpochSecs": modified_epoch_secs,
    }))
}

pub fn handle_inspect_directory_tree(
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let start_raw = args
        .get("path")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(".");
    let max_depth = args
        .get("maxDepth")
        .and_then(|v| v.as_u64())
        .unwrap_or(4)
        .clamp(1, 8) as usize;
    let max_entries = args
        .get("maxEntries")
        .and_then(|v| v.as_u64())
        .unwrap_or(250)
        .clamp(10, 600) as usize;

    let ws_canon = canonicalize_clean(Path::new(ws))?;
    let auth = authorize_path(
        start_raw,
        Some(&ws_canon),
        ctx.extra_roots,
        PathAccessMode::Read,
        &ctx.settings.extra_sensitive_patterns,
        false,
        false,
    )?;
    let start_canon = match auth {
        PathAuthorizationResult::Allowed(p) => p,
        PathAuthorizationResult::SensitiveBlocked { reason, .. }
        | PathAuthorizationResult::OutsideRoots { reason, .. } => return Err(reason),
    };

    #[allow(clippy::too_many_arguments)]
    fn walk_tree(
        ws_canon: &Path,
        dir: &Path,
        depth: usize,
        max_depth: usize,
        max_entries: usize,
        extra_sensitive: &[String],
        out: &mut Vec<Value>,
        truncated: &mut bool,
    ) {
        if depth > max_depth || out.len() >= max_entries {
            if out.len() >= max_entries {
                *truncated = true;
            }
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut children: Vec<_> = rd.flatten().collect();
        children.sort_by_key(|e| e.file_name().to_string_lossy().to_ascii_lowercase());

        for entry in children {
            if out.len() >= max_entries {
                *truncated = true;
                break;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if is_symlink_or_reparse(&meta) {
                    continue;
                }
                if is_sensitive_agent_path(&path, extra_sensitive).is_some() {
                    continue;
                }
                let is_dir = meta.is_dir();
                if is_dir && should_skip_walk_dir(&name) {
                    continue;
                }
                let rel = to_workspace_relative(ws_canon, &path);
                out.push(json!({
                    "relativePath": rel,
                    "name": name,
                    "isDir": is_dir,
                    "depth": depth,
                }));
                if is_dir && depth < max_depth {
                    walk_tree(
                        ws_canon,
                        &path,
                        depth + 1,
                        max_depth,
                        max_entries,
                        extra_sensitive,
                        out,
                        truncated,
                    );
                }
            }
        }
    }

    let mut nodes = Vec::new();
    let mut truncated = false;
    walk_tree(
        &ws_canon,
        &start_canon,
        1,
        max_depth,
        max_entries,
        &ctx.settings.extra_sensitive_patterns,
        &mut nodes,
        &mut truncated,
    );

    Ok(json!({
        "rootRelativePath": to_workspace_relative(&ws_canon, &start_canon),
        "count": nodes.len(),
        "truncated": truncated,
        "entries": nodes,
    }))
}

pub fn handle_inspect_workspace(args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let ws_path = Path::new(ws);
    let summary = inspect_project_summary(ws_path, &ctx.settings.extra_sensitive_patterns);
    let top_entries = fs_list_directory(ws, ws, false)
        .unwrap_or_default()
        .into_iter()
        .map(|e| {
            json!({
                "name": e.name,
                "isDir": e.is_dir,
            })
        })
        .collect::<Vec<_>>();
    let _ = args;
    Ok(json!({
        "workspaceName": ws_path.file_name().and_then(|n| n.to_str()).unwrap_or("workspace"),
        "summary": summary,
        "topLevelEntries": top_entries,
    }))
}

pub fn handle_find_empty_directories(
    _args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let ws_canon = canonicalize_clean(Path::new(ws))?;

    fn scan(ws_canon: &Path, dir: &Path, empty_dirs: &mut Vec<String>, depth: usize) {
        if depth > 10 || empty_dirs.len() >= 200 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if should_skip_walk_dir(&name) {
                continue;
            }
            if let Ok(meta) = fs::symlink_metadata(&path) {
                if meta.is_dir() && !is_symlink_or_reparse(&meta) {
                    let is_empty = fs::read_dir(&path)
                        .map(|mut i| i.next().is_none())
                        .unwrap_or(false);
                    if is_empty {
                        empty_dirs.push(to_workspace_relative(ws_canon, &path));
                    } else {
                        scan(ws_canon, &path, empty_dirs, depth + 1);
                    }
                }
            }
        }
    }

    let mut empty_dirs = Vec::new();
    scan(&ws_canon, &ws_canon, &mut empty_dirs, 0);
    Ok(json!({
        "count": empty_dirs.len(),
        "emptyDirectories": empty_dirs,
    }))
}

pub fn handle_find_duplicate_filenames(
    _args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let ws_canon = canonicalize_clean(Path::new(ws))?;
    let files = search_workspace_files(&ws_canon, "", 2000, &ctx.settings.extra_sensitive_patterns);
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    for rel in files {
        let fname = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        by_name.entry(fname).or_default().push(rel);
    }
    let mut duplicates = BTreeMap::new();
    for (name, paths) in by_name {
        if paths.len() > 1 {
            duplicates.insert(name, paths);
        }
    }
    Ok(json!({
        "duplicateNameCount": duplicates.len(),
        "duplicates": duplicates,
    }))
}

pub fn handle_inspect_project(_args: &Value, ctx: &ToolExecContext<'_>) -> Result<Value, String> {
    let ws = ctx
        .workspace_root
        .ok_or_else(|| "No active workspace folder open.".to_string())?;
    let summary = inspect_project_summary(Path::new(ws), &ctx.settings.extra_sensitive_patterns);
    Ok(json!({ "summary": summary }))
}

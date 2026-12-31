use crate::ai::permissions::{
    authorize_path, is_sensitive_agent_path, path_is_within, to_workspace_relative, PathAccessMode,
    PathAuthorizationResult,
};
use crate::ai::types::{ContextAttachment, ContextBuildPreview, ContextPreviewItem};
use crate::filesystem::path_guard::canonicalize_clean;
use crate::storage::ai_db::AiWorkspaceRootRecord;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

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
    ".nuxt",
    ".idea",
    ".vscode",
    "coverage",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInspectionSummary {
    pub workspace_root: String,
    pub total_files_sampled: usize,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub manifests: Vec<String>,
    pub entry_points: Vec<String>,
    pub suggested_commands: ProjectCommands,
    pub top_tree: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCommands {
    pub test_cmd: Option<String>,
    pub build_cmd: Option<String>,
    pub lint_cmd: Option<String>,
    pub typecheck_cmd: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodeSearchHit {
    pub file_path: String,
    pub line_number: usize,
    pub line_text: String,
}

fn should_skip_dir(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    IGNORED_DIRS.iter().any(|&d| d == lower)
}

pub fn walk_workspace_files(
    root: &Path,
    max_files: usize,
    extra_sensitive_patterns: &[String],
) -> Vec<PathBuf> {
    let canon_root = canonicalize_clean(root).unwrap_or_else(|_| root.to_path_buf());
    let mut out = Vec::new();
    walk_recursive(
        &canon_root,
        &canon_root,
        0,
        8,
        max_files,
        extra_sensitive_patterns,
        &mut out,
    );
    out
}

fn walk_recursive(
    ws_root: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
    max_files: usize,
    extra_sensitive: &[String],
    out: &mut Vec<PathBuf>,
) {
    if depth > max_depth || out.len() >= max_files {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();

    for path in entries {
        if out.len() >= max_files {
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if crate::filesystem::path_guard::is_symlink_or_reparse(&meta) {
            let Ok(canon) = canonicalize_clean(&path) else {
                continue;
            };
            if !path_is_within(ws_root, &canon) {
                continue;
            }
        }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if meta.is_dir() {
            if !should_skip_dir(name) {
                walk_recursive(
                    ws_root,
                    &path,
                    depth + 1,
                    max_depth,
                    max_files,
                    extra_sensitive,
                    out,
                );
            }
        } else if meta.is_file() && is_sensitive_agent_path(&path, extra_sensitive).is_none() {
            out.push(path);
        }
    }
}

pub fn search_workspace_files(
    ws_root: &Path,
    query: &str,
    limit: usize,
    extra_sensitive: &[String],
) -> Vec<String> {
    let q = query.trim().to_ascii_lowercase();
    let files = walk_workspace_files(ws_root, 2000, extra_sensitive);
    let mut results = Vec::new();
    for f in files {
        let rel = to_workspace_relative(ws_root, &f);
        if q.is_empty() || rel.to_ascii_lowercase().contains(&q) {
            results.push(rel);
            if results.len() >= limit {
                break;
            }
        }
    }
    results
}

pub fn search_workspace_code(
    ws_root: &Path,
    query: &str,
    file_filter: Option<&str>,
    limit: usize,
    extra_sensitive: &[String],
) -> Vec<CodeSearchHit> {
    let q = query.trim();
    if q.is_empty() {
        return Vec::new();
    }
    let q_lower = q.to_ascii_lowercase();
    let filter_lower = file_filter.map(|s| s.trim().to_ascii_lowercase());
    let files = walk_workspace_files(ws_root, 1500, extra_sensitive);
    let mut hits = Vec::new();

    for f in files {
        let rel = to_workspace_relative(ws_root, &f);

        if let Some(ref flt) = filter_lower {
            if !flt.is_empty() && !rel.to_ascii_lowercase().contains(flt) {
                continue;
            }
        }

        let Ok(meta) = fs::metadata(&f) else {
            continue;
        };
        if meta.len() > 1_048_576 {
            continue;
        }
        let Ok(bytes) = fs::read(&f) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for (idx, line) in text.lines().enumerate() {
            if line.to_ascii_lowercase().contains(&q_lower) {
                hits.push(CodeSearchHit {
                    file_path: rel.clone(),
                    line_number: idx + 1,
                    line_text: line.chars().take(240).collect(),
                });
                if hits.len() >= limit {
                    return hits;
                }
            }
        }
    }

    hits
}

pub fn read_file_range_safe(
    path: &Path,
    start_line: usize,
    end_line: usize,
) -> Result<(String, usize), String> {
    let bytes =
        fs::read(path).map_err(|err| format!("Failed reading '{}': {err}", path.display()))?;
    if bytes.contains(&0) {
        return Err(format!("Cannot read binary file '{}'.", path.display()));
    }
    let raw_text = match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(err) => String::from_utf8_lossy(&err.into_bytes()).into_owned(),
    };
    let text = raw_text.trim_start_matches('\u{feff}');
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    if total == 0 {
        return Ok((String::new(), 0));
    }
    let s = start_line.max(1);
    if s > total {
        return Ok((
            format!("(Requested startLine {s} is past end of file; totalLines = {total}.)"),
            total,
        ));
    }
    let e = end_line.max(s).min(total).min(s + 399);
    let slice = lines[s - 1..e]
        .iter()
        .enumerate()
        .map(|(off, line)| format!("{:>4} | {line}", s + off))
        .collect::<Vec<_>>()
        .join("\n");
    Ok((slice, total))
}

pub fn inspect_project_summary(
    ws_root: &Path,
    extra_sensitive: &[String],
) -> ProjectInspectionSummary {
    let files = walk_workspace_files(ws_root, 1200, extra_sensitive);
    let mut lang_set: HashSet<&'static str> = HashSet::new();
    let mut manifests = Vec::new();
    let mut frameworks = Vec::new();
    let mut entry_points = Vec::new();
    let mut commands = ProjectCommands::default();
    let mut top_tree = Vec::new();

    if let Ok(rd) = fs::read_dir(ws_root) {
        let mut names: Vec<String> = rd
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().into_owned();
                if should_skip_dir(&n) {
                    None
                } else {
                    Some(if e.path().is_dir() {
                        format!("{n}/")
                    } else {
                        n
                    })
                }
            })
            .collect();
        names.sort();
        top_tree = names.into_iter().take(60).collect();
    }

    for f in &files {
        let rel = to_workspace_relative(ws_root, f);
        let lower = rel.to_ascii_lowercase();
        let file_name = lower.rsplit('/').next().unwrap_or("");

        if let Some(ext) = file_name.rsplit_once('.').map(|(_, e)| e) {
            match ext {
                "rs" => {
                    lang_set.insert("Rust");
                }
                "ts" | "tsx" => {
                    lang_set.insert("TypeScript");
                }
                "js" | "jsx" | "mjs" | "cjs" => {
                    lang_set.insert("JavaScript");
                }
                "py" | "ipynb" => {
                    lang_set.insert("Python");
                }
                "java" => {
                    lang_set.insert("Java");
                }
                "go" => {
                    lang_set.insert("Go");
                }
                "c" | "cpp" | "h" | "hpp" => {
                    lang_set.insert("C/C++");
                }
                _ => {}
            }
        }

        if matches!(
            file_name,
            "package.json"
                | "cargo.toml"
                | "pyproject.toml"
                | "requirements.txt"
                | "tauri.conf.json"
                | "tsconfig.json"
                | "pom.xml"
                | "build.gradle"
                | "go.mod"
        ) {
            manifests.push(rel.clone());
        }

        if matches!(
            lower.as_str(),
            "src/main.rs"
                | "src/lib.rs"
                | "src-tauri/src/lib.rs"
                | "src-tauri/src/main.rs"
                | "src/main.tsx"
                | "src/app/app.tsx"
                | "src/index.ts"
                | "main.py"
                | "app.py"
        ) {
            entry_points.push(rel.clone());
        }
    }

    // Parse package.json scripts + frameworks if present
    let pkg_path = ws_root.join("package.json");
    if let Ok(raw) = fs::read_to_string(&pkg_path) {
        if let Ok(pkg) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(scripts) = pkg.get("scripts").and_then(|s| s.as_object()) {
                if scripts.contains_key("test") {
                    commands.test_cmd = Some("npm test".to_string());
                }
                if scripts.contains_key("build") {
                    commands.build_cmd = Some("npm run build".to_string());
                }
                if scripts.contains_key("lint") {
                    commands.lint_cmd = Some("npm run lint".to_string());
                }
                if scripts.contains_key("typecheck") {
                    commands.typecheck_cmd = Some("npm run typecheck".to_string());
                }
            }
            for dep_key in ["dependencies", "devDependencies"] {
                if let Some(deps) = pkg.get(dep_key).and_then(|d| d.as_object()) {
                    if deps.contains_key("react") && !frameworks.contains(&"React".to_string()) {
                        frameworks.push("React".to_string());
                    }
                    if deps.contains_key("vite") && !frameworks.contains(&"Vite".to_string()) {
                        frameworks.push("Vite".to_string());
                    }
                    if deps.contains_key("vitest") && !frameworks.contains(&"Vitest".to_string()) {
                        frameworks.push("Vitest".to_string());
                    }
                }
            }
        }
    }

    let cargo_path = ws_root.join("Cargo.toml");
    let tauri_cargo = ws_root.join("src-tauri/Cargo.toml");
    let active_cargo = if cargo_path.exists() {
        Some(cargo_path)
    } else if tauri_cargo.exists() {
        Some(tauri_cargo)
    } else {
        None
    };
    if let Some(cp) = active_cargo {
        if let Ok(raw) = fs::read_to_string(&cp) {
            if raw.contains("tauri") && !frameworks.contains(&"Tauri".to_string()) {
                frameworks.push("Tauri".to_string());
            }
            if commands.test_cmd.is_none() {
                commands.test_cmd = Some("cargo test".to_string());
            }
            if commands.build_cmd.is_none() {
                commands.build_cmd = Some("cargo build".to_string());
            }
            if commands.lint_cmd.is_none() {
                commands.lint_cmd = Some("cargo clippy -- -D warnings".to_string());
            }
        }
    }

    let mut languages: Vec<String> = lang_set.into_iter().map(ToString::to_string).collect();
    languages.sort();
    manifests.sort();
    entry_points.sort();

    ProjectInspectionSummary {
        workspace_root: ws_root.to_string_lossy().into_owned(),
        total_files_sampled: files.len(),
        languages,
        frameworks,
        manifests,
        entry_points,
        suggested_commands: commands,
        top_tree,
    }
}

/// Builds a budgeted, deduplicated, secret-scrubbed context block alongside a
/// structured preview so the UI can show exactly what workspace context will be sent.
#[allow(clippy::too_many_arguments)]
pub fn build_budgeted_context(
    workspace_root: Option<&Path>,
    extra_roots: &[AiWorkspaceRootRecord],
    attachments: &[ContextAttachment],
    active_file_path: Option<&str>,
    selected_text: Option<&str>,
    git_summary: Option<&str>,
    diagnostics_summary: Option<&str>,
    budget_chars: usize,
    extra_sensitive: &[String],
) -> (String, ContextBuildPreview) {
    let mut blocks: Vec<(String, String, String, Option<String>)> = Vec::new(); // (label, kind, content, path)
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut excluded_sensitive = 0usize;

    if let Some(ws) = workspace_root {
        let summary = inspect_project_summary(ws, extra_sensitive);
        let overview = format!(
            "Workspace: {}\nLanguages: {}\nFrameworks: {}\nManifests: {}\nTop entries: {}",
            summary.workspace_root,
            if summary.languages.is_empty() {
                "Unknown".to_string()
            } else {
                summary.languages.join(", ")
            },
            if summary.frameworks.is_empty() {
                "None detected".to_string()
            } else {
                summary.frameworks.join(", ")
            },
            if summary.manifests.is_empty() {
                "None".to_string()
            } else {
                summary.manifests.join(", ")
            },
            summary.top_tree.join(", ")
        );
        blocks.push((
            "Workspace Overview".to_string(),
            "workspace".to_string(),
            overview,
            None,
        ));
    }

    if let Some(sel) = selected_text {
        let trimmed = sel.trim();
        if !trimmed.is_empty() {
            let label = active_file_path
                .map(|p| format!("Selected Code ({p})"))
                .unwrap_or_else(|| "Selected Editor Code".to_string());
            blocks.push((
                label,
                "selection".to_string(),
                trimmed.to_string(),
                active_file_path.map(ToString::to_string),
            ));
        }
    }

    if let Some(af) = active_file_path {
        if let Ok(PathAuthorizationResult::Allowed(canon)) = authorize_path(
            af,
            workspace_root,
            extra_roots,
            PathAccessMode::Read,
            extra_sensitive,
            false,
            false,
        ) {
            let key = canon.to_string_lossy().to_ascii_lowercase();
            if seen_paths.insert(key) {
                if let Ok((excerpt, total)) = read_file_range_safe(&canon, 1, 220) {
                    blocks.push((
                        format!("Active File: {} ({} lines)", af, total),
                        "file".to_string(),
                        excerpt,
                        Some(canon.to_string_lossy().into_owned()),
                    ));
                }
            }
        } else if let Ok(PathAuthorizationResult::SensitiveBlocked { .. }) = authorize_path(
            af,
            workspace_root,
            extra_roots,
            PathAccessMode::Read,
            extra_sensitive,
            false,
            false,
        ) {
            excluded_sensitive += 1;
        }
    }

    for att in attachments {
        if let Some(ref excerpt) = att.content_excerpt {
            if !excerpt.trim().is_empty() {
                blocks.push((
                    att.label.clone(),
                    att.kind.clone(),
                    excerpt.clone(),
                    att.path.clone(),
                ));
                continue;
            }
        }
        let Some(ref p) = att.path else {
            continue;
        };
        match authorize_path(
            p,
            workspace_root,
            extra_roots,
            PathAccessMode::Read,
            extra_sensitive,
            false,
            false,
        ) {
            Ok(PathAuthorizationResult::Allowed(canon)) => {
                let key = canon.to_string_lossy().to_ascii_lowercase();
                if !seen_paths.insert(key) {
                    continue;
                }
                if canon.is_dir() {
                    let listed = search_workspace_files(&canon, "", 80, extra_sensitive).join("\n");
                    blocks.push((
                        format!("Directory: {}", att.label),
                        "directory".to_string(),
                        listed,
                        Some(canon.to_string_lossy().into_owned()),
                    ));
                } else if canon.is_file() {
                    let start = att.start_line.unwrap_or(1);
                    let end = att.end_line.unwrap_or(start + 240);
                    if let Ok((content, _)) = read_file_range_safe(&canon, start, end) {
                        blocks.push((
                            format!("Attached File: {}", att.label),
                            "file".to_string(),
                            content,
                            Some(canon.to_string_lossy().into_owned()),
                        ));
                    }
                }
            }
            Ok(PathAuthorizationResult::SensitiveBlocked { .. }) => {
                excluded_sensitive += 1;
            }
            _ => {}
        }
    }

    if let Some(diag) = diagnostics_summary {
        if !diag.trim().is_empty() {
            blocks.push((
                "Workspace Diagnostics (LSP)".to_string(),
                "diagnostics".to_string(),
                diag.to_string(),
                None,
            ));
        }
    }
    if let Some(git_s) = git_summary {
        if !git_s.trim().is_empty() {
            blocks.push((
                "Git Repository Status".to_string(),
                "git".to_string(),
                git_s.to_string(),
                None,
            ));
        }
    }

    let safe_budget = budget_chars.clamp(4_000, 400_000);
    let mut used = 0usize;
    let mut rendered_sections = Vec::new();
    let mut preview_items = Vec::new();

    for (label, kind, content, path) in blocks {
        if used >= safe_budget {
            break;
        }
        let remaining = safe_budget - used;
        let (final_text, truncated) = if content.len() > remaining {
            let sliced: String = content.chars().take(remaining.saturating_sub(40)).collect();
            (
                format!("{sliced}\n... [truncated for context budget]"),
                true,
            )
        } else {
            (content, false)
        };
        let char_count = final_text.len();
        used += char_count;
        preview_items.push(ContextPreviewItem {
            label: label.clone(),
            kind,
            path,
            char_count,
            truncated,
        });
        rendered_sections.push(format!("### {label}\n{final_text}"));
    }

    let combined = rendered_sections.join("\n\n");
    let preview = ContextBuildPreview {
        items: preview_items,
        total_chars: used,
        estimated_tokens: used / 4,
        budget_chars: safe_budget,
        excluded_sensitive_count: excluded_sensitive,
    };

    (combined, preview)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn retrieves_project_metadata_searches_code_excludes_secrets_and_enforces_budget() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let ws = std::env::temp_dir().join(format!("sutra-ai-ctx-{nanos}"));
        fs::create_dir_all(ws.join("src")).unwrap();
        fs::create_dir_all(ws.join("node_modules/pkg")).unwrap();
        fs::write(
            ws.join("package.json"),
            r#"{"name":"demo","scripts":{"test":"vitest run","build":"vite build"},"dependencies":{"react":"19.0.0"}}"#,
        )
        .unwrap();
        fs::write(
            ws.join("src/app.ts"),
            "export function hello() {\n  return 'world';\n}\n",
        )
        .unwrap();
        fs::write(ws.join(".env"), "GEMINI_API_KEY=secret123").unwrap();
        fs::write(
            ws.join("node_modules/pkg/ignored.ts"),
            "export const x = 'hello';",
        )
        .unwrap();

        let summary = inspect_project_summary(&ws, &[]);
        assert!(summary.languages.contains(&"TypeScript".to_string()));
        assert!(summary.frameworks.contains(&"React".to_string()));
        assert_eq!(
            summary.suggested_commands.test_cmd.as_deref(),
            Some("npm test")
        );

        let hits = search_workspace_code(&ws, "hello", None, 20, &[]);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file_path, "src/app.ts");

        let (ctx, preview) = build_budgeted_context(
            Some(&ws),
            &[],
            &[ContextAttachment {
                kind: "file".to_string(),
                path: Some(".env".to_string()),
                label: ".env".to_string(),
                start_line: None,
                end_line: None,
                content_excerpt: None,
            }],
            Some("src/app.ts"),
            None,
            None,
            None,
            5_000,
            &[],
        );
        assert!(!ctx.contains("secret123"));
        assert_eq!(preview.excluded_sensitive_count, 1);
        assert!(preview.total_chars <= 5_000);

        // read_file_range_safe must handle BOM, lossy non-UTF8 text, and past-EOF start_line without panicking
        let bom_file = ws.join("latin1_bom.txt");
        fs::write(&bom_file, b"\xEF\xBB\xBFline1\ncafe\xE9\n").unwrap();
        let (rng, total) = read_file_range_safe(&bom_file, 1, 10).unwrap();
        assert_eq!(total, 2);
        assert!(rng.starts_with("   1 | line1"));
        let (eof_msg, eof_total) = read_file_range_safe(&bom_file, 99, 120).unwrap();
        assert_eq!(eof_total, 2);
        assert!(eof_msg.contains("past end of file"));

        let _ = fs::remove_dir_all(ws);
    }
}

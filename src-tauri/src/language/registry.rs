use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspServerUserConfig {
    pub enabled: bool,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspServerSpec {
    pub id: String,
    pub display_name: String,
    pub languages: Vec<String>,
    pub default_command: String,
    pub fallback_commands: Vec<String>,
    pub default_args: Vec<String>,
    pub install_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspServerDiscoveryInfo {
    pub id: String,
    pub display_name: String,
    pub languages: Vec<String>,
    pub enabled: bool,
    pub available: bool,
    pub resolved_executable: Option<String>,
    pub command: String,
    pub args: Vec<String>,
    pub install_hint: String,
}

pub fn builtin_language_servers() -> Vec<LspServerSpec> {
    vec![
        LspServerSpec {
            id: "python".to_string(),
            display_name: "Pyright / Python LSP".to_string(),
            languages: vec!["python".to_string()],
            default_command: "pyright-langserver".to_string(),
            fallback_commands: vec![
                "basedpyright-langserver".to_string(),
                "pylsp".to_string(),
                "jedi-language-server".to_string(),
            ],
            default_args: vec!["--stdio".to_string()],
            install_hint: "npm install -g pyright  (or: pip install python-lsp-server)".to_string(),
        },
        LspServerSpec {
            id: "typescript".to_string(),
            display_name: "TypeScript / JavaScript Language Server".to_string(),
            languages: vec![
                "typescript".to_string(),
                "javascript".to_string(),
                "tsx".to_string(),
                "jsx".to_string(),
            ],
            default_command: "typescript-language-server".to_string(),
            fallback_commands: Vec::new(),
            default_args: vec!["--stdio".to_string()],
            install_hint: "npm install -g typescript typescript-language-server".to_string(),
        },
        LspServerSpec {
            id: "html".to_string(),
            display_name: "HTML Language Server".to_string(),
            languages: vec!["html".to_string()],
            default_command: "vscode-html-language-server".to_string(),
            fallback_commands: Vec::new(),
            default_args: vec!["--stdio".to_string()],
            install_hint: "npm install -g vscode-langservers-extracted".to_string(),
        },
        LspServerSpec {
            id: "css".to_string(),
            display_name: "CSS Language Server".to_string(),
            languages: vec!["css".to_string(), "scss".to_string()],
            default_command: "vscode-css-language-server".to_string(),
            fallback_commands: Vec::new(),
            default_args: vec!["--stdio".to_string()],
            install_hint: "npm install -g vscode-langservers-extracted".to_string(),
        },
        LspServerSpec {
            id: "json".to_string(),
            display_name: "JSON Language Server".to_string(),
            languages: vec!["json".to_string()],
            default_command: "vscode-json-language-server".to_string(),
            fallback_commands: Vec::new(),
            default_args: vec!["--stdio".to_string()],
            install_hint: "npm install -g vscode-langservers-extracted".to_string(),
        },
        LspServerSpec {
            id: "rust".to_string(),
            display_name: "rust-analyzer".to_string(),
            languages: vec!["rust".to_string()],
            default_command: "rust-analyzer".to_string(),
            fallback_commands: Vec::new(),
            default_args: Vec::new(),
            install_hint: "rustup component add rust-analyzer".to_string(),
        },
        LspServerSpec {
            id: "c_cpp".to_string(),
            display_name: "clangd (C / C++)".to_string(),
            languages: vec!["c".to_string(), "cpp".to_string()],
            default_command: "clangd".to_string(),
            fallback_commands: Vec::new(),
            default_args: Vec::new(),
            install_hint: "Install LLVM/clangd and ensure clangd is on PATH".to_string(),
        },
        LspServerSpec {
            id: "java".to_string(),
            display_name: "Eclipse JDT.LS (Java)".to_string(),
            languages: vec!["java".to_string()],
            default_command: "jdtls".to_string(),
            fallback_commands: Vec::new(),
            default_args: Vec::new(),
            install_hint: "Install Eclipse JDT Language Server (jdtls) on PATH".to_string(),
        },
    ]
}

pub fn find_server_for_language(language_id: &str) -> Option<LspServerSpec> {
    let norm = normalize_lsp_language(language_id);
    builtin_language_servers()
        .into_iter()
        .find(|spec| spec.languages.iter().any(|l| l == &norm))
}

pub fn normalize_lsp_language(language_id: &str) -> String {
    match language_id.trim().to_ascii_lowercase().as_str() {
        "tsx" | "typescriptreact" => "tsx".to_string(),
        "jsx" | "javascriptreact" => "jsx".to_string(),
        "c++" => "cpp".to_string(),
        other => other.to_string(),
    }
}

pub fn to_lsp_protocol_language_id(language_id: &str) -> &'static str {
    match language_id.trim().to_ascii_lowercase().as_str() {
        "python" => "python",
        "javascript" => "javascript",
        "jsx" | "javascriptreact" => "javascriptreact",
        "typescript" => "typescript",
        "tsx" | "typescriptreact" => "typescriptreact",
        "html" => "html",
        "css" => "css",
        "scss" => "scss",
        "json" => "json",
        "rust" => "rust",
        "c" => "c",
        "cpp" | "c++" => "cpp",
        "java" => "java",
        _ => "plaintext",
    }
}

fn additional_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path_var));
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            dirs.push(PathBuf::from(&profile).join(".cargo").join("bin"));
            dirs.push(PathBuf::from(&profile).join(".local").join("bin"));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(home) = std::env::var("HOME") {
            dirs.push(PathBuf::from(&home).join(".cargo").join("bin"));
            dirs.push(PathBuf::from(&home).join(".local").join("bin"));
        }
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    dirs
}

pub fn resolve_executable_path(command: &str) -> Option<PathBuf> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }

    let as_path = Path::new(trimmed);
    if as_path.is_absolute() || trimmed.contains('/') || trimmed.contains('\\') {
        return if as_path.is_file() {
            Some(as_path.to_path_buf())
        } else {
            None
        };
    }

    #[cfg(target_os = "windows")]
    let candidates = [
        format!("{trimmed}.exe"),
        format!("{trimmed}.cmd"),
        format!("{trimmed}.bat"),
        trimmed.to_string(),
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates = [trimmed.to_string()];

    for dir in additional_search_dirs() {
        for cand in &candidates {
            let p = dir.join(cand);
            if p.is_file() && is_usable_binary(&p, trimmed) {
                return Some(p);
            }
        }
    }

    None
}

fn is_usable_binary(path: &Path, command_name: &str) -> bool {
    // rustup installs a proxy `rust-analyzer` executable in `.cargo/bin` even when
    // the `rust-analyzer` toolchain component is missing; verify `--version` cleanly.
    if !command_name.eq_ignore_ascii_case("rust-analyzer") {
        return true;
    }

    let mut cmd = std::process::Command::new(path);
    cmd.arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let Ok(out) = cmd.output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    !stderr.contains("Unknown binary")
}

pub fn discover_server_info(
    spec: &LspServerSpec,
    overrides: &HashMap<String, LspServerUserConfig>,
) -> LspServerDiscoveryInfo {
    let user_cfg = overrides.get(&spec.id);
    let enabled = user_cfg.map(|c| c.enabled).unwrap_or(true);
    let configured_cmd = user_cfg
        .and_then(|c| c.command.as_ref())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let args = user_cfg
        .and_then(|c| c.args.clone())
        .unwrap_or_else(|| spec.default_args.clone());

    let mut chosen_command = configured_cmd
        .clone()
        .unwrap_or_else(|| spec.default_command.clone());
    let mut resolved = resolve_executable_path(&chosen_command);

    if resolved.is_none() && configured_cmd.is_none() {
        for fallback in &spec.fallback_commands {
            if let Some(found) = resolve_executable_path(fallback) {
                chosen_command = fallback.clone();
                resolved = Some(found);
                break;
            }
        }
    }

    let adjusted_args = if resolved.is_some()
        && chosen_command == "pylsp"
        && user_cfg.and_then(|c| c.args.as_ref()).is_none()
    {
        Vec::new()
    } else {
        args
    };

    LspServerDiscoveryInfo {
        id: spec.id.clone(),
        display_name: spec.display_name.clone(),
        languages: spec.languages.clone(),
        enabled,
        available: resolved.is_some(),
        resolved_executable: resolved.map(|p| p.to_string_lossy().into_owned()),
        command: chosen_command,
        args: adjusted_args,
        install_hint: spec.install_hint.clone(),
    }
}

pub fn discover_all_servers(
    overrides: &HashMap<String, LspServerUserConfig>,
) -> Vec<LspServerDiscoveryInfo> {
    builtin_language_servers()
        .iter()
        .map(|spec| discover_server_info(spec, overrides))
        .collect()
}

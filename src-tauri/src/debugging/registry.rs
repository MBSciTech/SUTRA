use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapAdapterUserConfig {
    pub enabled: bool,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapAdapterSpec {
    pub id: String,
    pub display_name: String,
    pub languages: Vec<String>,
    pub default_command: String,
    pub default_args: Vec<String>,
    pub install_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DapAdapterDiscoveryInfo {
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

pub fn builtin_debug_adapters() -> Vec<DapAdapterSpec> {
    vec![
        DapAdapterSpec {
            id: "python".to_string(),
            display_name: "Python (debugpy)".to_string(),
            languages: vec!["python".to_string()],
            default_command: "python".to_string(),
            default_args: vec!["-m".to_string(), "debugpy.adapter".to_string()],
            install_hint: "pip install debugpy".to_string(),
        },
        DapAdapterSpec {
            id: "node".to_string(),
            display_name: "Node.js / TypeScript (js-debug-dap)".to_string(),
            languages: vec![
                "javascript".to_string(),
                "typescript".to_string(),
                "jsx".to_string(),
                "tsx".to_string(),
            ],
            default_command: "js-debug-dap".to_string(),
            default_args: Vec::new(),
            install_hint: "Install vscode-js-debug or configure js-debug-dap path".to_string(),
        },
        DapAdapterSpec {
            id: "lldb".to_string(),
            display_name: "LLDB (Rust / C / C++)".to_string(),
            languages: vec!["rust".to_string(), "c".to_string(), "cpp".to_string()],
            default_command: "lldb-dap".to_string(),
            default_args: Vec::new(),
            install_hint: "Install LLVM lldb-dap (or configure codelldb)".to_string(),
        },
    ]
}

pub fn find_adapter_spec(adapter_id: &str) -> Option<DapAdapterSpec> {
    let norm = adapter_id.trim().to_ascii_lowercase();
    builtin_debug_adapters().into_iter().find(|s| s.id == norm)
}

fn find_executable_in_dirs(cmd_name: &str, extra_dirs: &[PathBuf]) -> Option<PathBuf> {
    let candidate = Path::new(cmd_name);
    if candidate.is_absolute() || cmd_name.contains('/') || cmd_name.contains('\\') {
        return candidate.is_file().then(|| candidate.to_path_buf());
    }

    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let mut dirs: Vec<PathBuf> = extra_dirs.to_vec();
    dirs.extend(std::env::split_paths(&path_var));

    #[cfg(target_os = "windows")]
    let exts = ["", ".exe", ".cmd", ".bat"];
    #[cfg(not(target_os = "windows"))]
    let exts = [""];

    for dir in dirs {
        for ext in exts {
            let file_name = if ext.is_empty() || cmd_name.ends_with(ext) {
                cmd_name.to_string()
            } else {
                format!("{cmd_name}{ext}")
            };
            let full = dir.join(file_name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn check_python_debugpy_available(python_exe: &Path) -> bool {
    let mut cmd = Command::new(python_exe);
    cmd.args(["-c", "import debugpy"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output()
        .map(|out| out.status.success())
        .unwrap_or(false)
}

fn resolve_python_debugpy(workspace_root: Option<&str>) -> Option<(PathBuf, Vec<String>)> {
    let mut search_dirs: Vec<PathBuf> = Vec::new();
    if let Some(ws) = workspace_root {
        let ws_path = Path::new(ws);
        #[cfg(target_os = "windows")]
        {
            search_dirs.push(ws_path.join(".venv").join("Scripts"));
            search_dirs.push(ws_path.join("venv").join("Scripts"));
        }
        #[cfg(not(target_os = "windows"))]
        {
            search_dirs.push(ws_path.join(".venv").join("bin"));
            search_dirs.push(ws_path.join("venv").join("bin"));
        }
    }

    if let Some(adapter_exe) = find_executable_in_dirs("debugpy-adapter", &search_dirs) {
        return Some((adapter_exe, Vec::new()));
    }

    #[cfg(target_os = "windows")]
    let py_names = ["python", "python3", "py"];
    #[cfg(not(target_os = "windows"))]
    let py_names = ["python3", "python"];

    for name in py_names {
        if let Some(exe) = find_executable_in_dirs(name, &search_dirs) {
            if check_python_debugpy_available(&exe) {
                return Some((exe, vec!["-m".to_string(), "debugpy.adapter".to_string()]));
            }
        }
    }
    None
}

pub fn discover_debug_adapters(
    workspace_root: Option<&str>,
    overrides: &HashMap<String, DapAdapterUserConfig>,
) -> Vec<DapAdapterDiscoveryInfo> {
    builtin_debug_adapters()
        .into_iter()
        .map(|spec| {
            let user_cfg = overrides.get(&spec.id);
            let enabled = user_cfg.map(|c| c.enabled).unwrap_or(true);
            let custom_cmd = user_cfg
                .and_then(|c| c.command.as_ref())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let custom_args = user_cfg.and_then(|c| c.args.clone());

            let (available, resolved_executable, command, args) = if let Some(cmd) = custom_cmd {
                let resolved = find_executable_in_dirs(&cmd, &[]);
                let ok = resolved.is_some();
                (
                    ok,
                    resolved.map(|p| p.to_string_lossy().into_owned()),
                    cmd,
                    custom_args.unwrap_or_else(|| spec.default_args.clone()),
                )
            } else if spec.id == "python" {
                if let Some((exe, py_args)) = resolve_python_debugpy(workspace_root) {
                    let exe_str = exe.to_string_lossy().into_owned();
                    (
                        true,
                        Some(exe_str.clone()),
                        exe_str,
                        custom_args.unwrap_or(py_args),
                    )
                } else {
                    (
                        false,
                        None,
                        spec.default_command.clone(),
                        custom_args.unwrap_or_else(|| spec.default_args.clone()),
                    )
                }
            } else if spec.id == "lldb" {
                let resolved = find_executable_in_dirs("lldb-dap", &[])
                    .or_else(|| find_executable_in_dirs("lldb-vscode", &[]))
                    .or_else(|| find_executable_in_dirs("codelldb", &[]));
                (
                    resolved.is_some(),
                    resolved.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    resolved
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| spec.default_command.clone()),
                    custom_args.unwrap_or_else(|| spec.default_args.clone()),
                )
            } else {
                let resolved = find_executable_in_dirs(&spec.default_command, &[]);
                (
                    resolved.is_some(),
                    resolved.map(|p| p.to_string_lossy().into_owned()),
                    spec.default_command.clone(),
                    custom_args.unwrap_or_else(|| spec.default_args.clone()),
                )
            };

            DapAdapterDiscoveryInfo {
                id: spec.id,
                display_name: spec.display_name,
                languages: spec.languages,
                enabled,
                available,
                resolved_executable,
                command,
                args,
                install_hint: spec.install_hint,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_builtin_adapters_safely() {
        let found = discover_debug_adapters(None, &HashMap::new());
        assert!(found.iter().any(|a| a.id == "python"));
        assert!(found.iter().any(|a| a.id == "node"));
        assert!(found.iter().any(|a| a.id == "lldb"));
    }
}

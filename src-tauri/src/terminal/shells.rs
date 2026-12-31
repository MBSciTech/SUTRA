use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Metadata describing an available system shell discovered on the host.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredShell {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub args: Vec<String>,
    pub version: Option<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedShellLaunch {
    pub shell_id: String,
    pub shell_name: String,
    pub executable: String,
    pub args: Vec<String>,
    pub notice: Option<String>,
}

fn configure_hidden_command(cmd: &mut Command) {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

/// Runs a short probe command with a hard timeout so hung/unconfigured shells
/// (for example uninitialized WSL or slow profile scripts) never stall startup.
fn run_bounded_probe(program: &str, args: &[&str], timeout: Duration) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    configure_hidden_command(&mut cmd);

    let mut child = cmd.spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let output = child.wait_with_output().ok()?;
                if !status.success() {
                    return None;
                }
                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let combined = if !stdout.is_empty() { stdout } else { stderr };
                return if combined.is_empty() {
                    None
                } else {
                    Some(combined)
                };
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn find_on_path(binary_names: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in binary_names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn first_existing_path(candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|p| p.is_file())
}

fn parse_first_line_version(raw: Option<String>) -> Option<String> {
    raw.and_then(|text| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| {
                if line.len() > 72 {
                    format!("{}...", &line[..72])
                } else {
                    line.to_string()
                }
            })
    })
}

#[cfg(target_os = "windows")]
fn discover_windows_shells() -> Vec<DiscoveredShell> {
    let mut shells = Vec::new();
    let mut seen_ids = HashSet::new();

    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
    let program_files_x86 = std::env::var("ProgramFiles(x86)")
        .unwrap_or_else(|_| "C:\\Program Files (x86)".to_string());
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();

    // 1. PowerShell 7 (pwsh)
    let mut pwsh_candidates = vec![
        PathBuf::from(&program_files)
            .join("PowerShell")
            .join("7")
            .join("pwsh.exe"),
        PathBuf::from(&program_files)
            .join("PowerShell")
            .join("7-preview")
            .join("pwsh.exe"),
    ];
    if let Some(p) = find_on_path(&["pwsh.exe"]) {
        pwsh_candidates.insert(0, p);
    }
    if let Some(pwsh_exe) = first_existing_path(pwsh_candidates) {
        let exe_str = pwsh_exe.to_string_lossy().into_owned();
        let ver = parse_first_line_version(run_bounded_probe(
            &exe_str,
            &["-NoLogo", "-NoProfile", "--version"],
            Duration::from_millis(900),
        ));
        seen_ids.insert("pwsh".to_string());
        shells.push(DiscoveredShell {
            id: "pwsh".to_string(),
            name: "PowerShell 7".to_string(),
            executable: exe_str,
            args: vec!["-NoLogo".to_string()],
            version: ver,
            is_default: false,
        });
    }

    // 2. Windows PowerShell
    let mut win_ps_candidates = vec![PathBuf::from(&system_root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")];
    if let Some(p) = find_on_path(&["powershell.exe"]) {
        win_ps_candidates.push(p);
    }
    if let Some(ps_exe) = first_existing_path(win_ps_candidates) {
        let exe_str = ps_exe.to_string_lossy().into_owned();
        let ver = parse_first_line_version(run_bounded_probe(
            &exe_str,
            &[
                "-NoLogo",
                "-NoProfile",
                "-Command",
                "$PSVersionTable.PSVersion.ToString()",
            ],
            Duration::from_millis(1200),
        ));
        seen_ids.insert("powershell".to_string());
        shells.push(DiscoveredShell {
            id: "powershell".to_string(),
            name: "Windows PowerShell".to_string(),
            executable: exe_str,
            args: vec!["-NoLogo".to_string()],
            version: ver,
            is_default: false,
        });
    }

    // 3. Command Prompt
    let mut cmd_candidates = Vec::new();
    if let Ok(comspec) = std::env::var("ComSpec") {
        cmd_candidates.push(PathBuf::from(comspec));
    }
    cmd_candidates.push(PathBuf::from(&system_root).join("System32").join("cmd.exe"));
    if let Some(p) = find_on_path(&["cmd.exe"]) {
        cmd_candidates.push(p);
    }
    if let Some(cmd_exe) = first_existing_path(cmd_candidates) {
        let exe_str = cmd_exe.to_string_lossy().into_owned();
        seen_ids.insert("cmd".to_string());
        shells.push(DiscoveredShell {
            id: "cmd".to_string(),
            name: "Command Prompt".to_string(),
            executable: exe_str,
            args: Vec::new(),
            version: None,
            is_default: false,
        });
    }

    // 4. Git Bash
    let mut git_bash_candidates = vec![
        PathBuf::from(&program_files)
            .join("Git")
            .join("bin")
            .join("bash.exe"),
        PathBuf::from(&program_files_x86)
            .join("Git")
            .join("bin")
            .join("bash.exe"),
    ];
    if !local_app_data.is_empty() {
        git_bash_candidates.push(
            PathBuf::from(&local_app_data)
                .join("Programs")
                .join("Git")
                .join("bin")
                .join("bash.exe"),
        );
    }
    if let Some(git_bash_exe) = first_existing_path(git_bash_candidates) {
        let exe_str = git_bash_exe.to_string_lossy().into_owned();
        let ver = parse_first_line_version(run_bounded_probe(
            &exe_str,
            &["--version"],
            Duration::from_millis(800),
        ));
        seen_ids.insert("git-bash".to_string());
        shells.push(DiscoveredShell {
            id: "git-bash".to_string(),
            name: "Git Bash".to_string(),
            executable: exe_str,
            args: vec!["--login".to_string(), "-i".to_string()],
            version: ver,
            is_default: false,
        });
    }

    // 5. WSL (only list when binary exists and at least one distro is installed or status succeeds)
    let mut wsl_candidates = vec![PathBuf::from(&system_root).join("System32").join("wsl.exe")];
    if let Some(p) = find_on_path(&["wsl.exe"]) {
        wsl_candidates.push(p);
    }
    if let Some(wsl_exe) = first_existing_path(wsl_candidates) {
        let exe_str = wsl_exe.to_string_lossy().into_owned();
        // `wsl --list --quiet` avoids starting a VM while checking if distros are registered.
        let distros =
            run_bounded_probe(&exe_str, &["--list", "--quiet"], Duration::from_millis(900));
        if let Some(out) = distros {
            let cleaned = out.replace('\0', "").trim().to_string();
            if !cleaned.is_empty() && !seen_ids.contains("wsl") {
                shells.push(DiscoveredShell {
                    id: "wsl".to_string(),
                    name: "WSL".to_string(),
                    executable: exe_str,
                    args: Vec::new(),
                    version: None,
                    is_default: false,
                });
            }
        }
    }

    // Pick platform default: prefer pwsh -> powershell -> cmd -> first available
    let default_id = ["pwsh", "powershell", "cmd"]
        .into_iter()
        .find(|candidate| shells.iter().any(|s| s.id == *candidate));
    if let Some(def) = default_id {
        for s in &mut shells {
            s.is_default = s.id == def;
        }
    } else if let Some(first) = shells.first_mut() {
        first.is_default = true;
    }

    shells
}

#[cfg(not(target_os = "windows"))]
fn discover_unix_shells() -> Vec<DiscoveredShell> {
    let mut shells = Vec::new();
    let mut seen_paths = HashSet::new();

    let candidates = [
        (
            "zsh",
            "Zsh",
            vec![
                "/bin/zsh",
                "/usr/bin/zsh",
                "/usr/local/bin/zsh",
                "/opt/homebrew/bin/zsh",
            ],
        ),
        (
            "bash",
            "Bash",
            vec![
                "/bin/bash",
                "/usr/bin/bash",
                "/usr/local/bin/bash",
                "/opt/homebrew/bin/bash",
            ],
        ),
        (
            "fish",
            "Fish",
            vec![
                "/usr/bin/fish",
                "/usr/local/bin/fish",
                "/opt/homebrew/bin/fish",
                "/bin/fish",
            ],
        ),
    ];

    for (id, label, fixed_paths) in candidates {
        let mut search_paths: Vec<PathBuf> = fixed_paths.iter().map(PathBuf::from).collect();
        if let Some(from_path) = find_on_path(&[id]) {
            search_paths.insert(0, from_path);
        }
        if let Some(exe) = first_existing_path(search_paths) {
            let exe_str = exe.to_string_lossy().into_owned();
            if !seen_paths.insert(exe_str.clone()) {
                continue;
            }
            let ver = parse_first_line_version(run_bounded_probe(
                &exe_str,
                &["--version"],
                Duration::from_millis(700),
            ));
            shells.push(DiscoveredShell {
                id: id.to_string(),
                name: label.to_string(),
                executable: exe_str,
                args: Vec::new(),
                version: ver,
                is_default: false,
            });
        }
    }

    let user_shell = std::env::var("SHELL").ok();
    let mut assigned_default = false;
    if let Some(ref sh_path) = user_shell {
        for s in &mut shells {
            if &s.executable == sh_path {
                s.is_default = true;
                assigned_default = true;
                break;
            }
        }
    }

    if !assigned_default {
        #[cfg(target_os = "macos")]
        let preferred_order = ["zsh", "bash", "fish"];
        #[cfg(not(target_os = "macos"))]
        let preferred_order = ["bash", "zsh", "fish"];

        for pref in preferred_order {
            if let Some(found) = shells.iter_mut().find(|s| s.id == pref) {
                found.is_default = true;
                assigned_default = true;
                break;
            }
        }
    }

    if !assigned_default {
        if let Some(first) = shells.first_mut() {
            first.is_default = true;
        }
    }

    shells
}

/// Discovers installed shells safely without failing startup if optional shells are missing.
pub fn discover_shells() -> Vec<DiscoveredShell> {
    #[cfg(target_os = "windows")]
    {
        discover_windows_shells()
    }
    #[cfg(not(target_os = "windows"))]
    {
        discover_unix_shells()
    }
}

/// Resolves a requested shell ID or persisted executable against currently installed shells.
/// Returns a safe fallback notice when a previously configured shell is unavailable.
pub fn resolve_shell_for_launch(
    requested_shell_id: Option<&str>,
    requested_executable: Option<&str>,
    discovered: &[DiscoveredShell],
) -> Result<ResolvedShellLaunch, String> {
    if discovered.is_empty() {
        return Err("No supported system shells were discovered on this machine.".to_string());
    }

    if let Some(req_id) = requested_shell_id {
        if let Some(matched) = discovered.iter().find(|s| s.id == req_id) {
            return Ok(ResolvedShellLaunch {
                shell_id: matched.id.clone(),
                shell_name: matched.name.clone(),
                executable: matched.executable.clone(),
                args: matched.args.clone(),
                notice: None,
            });
        }
    }

    if let Some(req_exe) = requested_executable {
        let candidate = Path::new(req_exe);
        if candidate.is_file() {
            if let Some(matched) = discovered.iter().find(|s| s.executable == req_exe) {
                return Ok(ResolvedShellLaunch {
                    shell_id: matched.id.clone(),
                    shell_name: matched.name.clone(),
                    executable: matched.executable.clone(),
                    args: matched.args.clone(),
                    notice: None,
                });
            }
        }
    }

    let fallback = discovered
        .iter()
        .find(|s| s.is_default)
        .unwrap_or(&discovered[0]);

    let notice = requested_shell_id
        .filter(|id| !id.trim().is_empty())
        .map(|missing| {
            format!(
                "Requested shell '{missing}' is unavailable; started with '{}' instead.",
                fallback.name
            )
        });

    Ok(ResolvedShellLaunch {
        shell_id: fallback.id.clone(),
        shell_name: fallback.name.clone(),
        executable: fallback.executable.clone(),
        args: fallback.args.clone(),
        notice,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovers_at_least_one_platform_shell_with_single_default() {
        let shells = discover_shells();
        assert!(!shells.is_empty(), "expected at least one discovered shell");
        let defaults = shells.iter().filter(|s| s.is_default).count();
        assert_eq!(defaults, 1, "expected exactly one default shell");
        for shell in &shells {
            assert!(
                Path::new(&shell.executable).is_file(),
                "shell executable '{}' must exist",
                shell.executable
            );
        }
    }

    #[test]
    fn falls_back_gracefully_when_requested_shell_is_missing() {
        let shells = discover_shells();
        let resolved = resolve_shell_for_launch(Some("nonexistent-shell-id"), None, &shells)
            .expect("should fall back cleanly");
        assert!(resolved.notice.is_some());
        assert!(Path::new(&resolved.executable).is_file());
    }
}

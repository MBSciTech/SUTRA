use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitInstallationInfo {
    pub available: bool,
    pub executable: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct GitCommandOutput {
    pub status_code: i32,
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl GitCommandOutput {
    pub fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }

    pub fn combined_error_message(&self) -> String {
        let err = self.stderr_lossy().trim().to_string();
        let out = self.stdout_lossy().trim().to_string();
        let raw = if !err.is_empty() && !out.is_empty() && err != out {
            format!("{err}\n{out}")
        } else if !err.is_empty() {
            err
        } else if !out.is_empty() {
            out
        } else {
            format!("Git exited with code {}", self.status_code)
        };
        redact_secrets(&raw)
    }
}

/// Redacts embedded userinfo credentials from http(s)/ssh URLs before surfacing
/// messages to notifications, UI errors, or Output logs.
pub fn redact_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(scheme_idx) = rest.find("://") {
        let split_at = scheme_idx + 3;
        out.push_str(&rest[..split_at]);
        rest = &rest[split_at..];

        let end_authority = rest
            .find(['/', ' ', '\r', '\n', '\t', '"', '\''])
            .unwrap_or(rest.len());
        let authority = &rest[..end_authority];
        if let Some(at_idx) = authority.rfind('@') {
            out.push_str("***@");
            out.push_str(&authority[at_idx + 1..]);
        } else {
            out.push_str(authority);
        }
        rest = &rest[end_authority..];
    }

    out.push_str(rest);
    out
}

/// Validates a repository-relative path before forwarding to Git CLI arguments.
pub fn validate_repo_relative_path(raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.contains('\0') {
        return Err("Invalid repository file path.".to_string());
    }
    let normalized = raw.replace('\\', "/");
    let path = Path::new(&normalized);
    if path.is_absolute() {
        return Err(format!(
            "Expected repository-relative path, got absolute path '{raw}'."
        ));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!("Path traversal is not permitted: '{raw}'."));
        }
    }
    Ok(normalized)
}

fn find_git_on_path() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    #[cfg(target_os = "windows")]
    let names = ["git.exe", "git.cmd"];
    #[cfg(not(target_os = "windows"))]
    let names = ["git"];

    for dir in std::env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn locate_git_executable() -> Option<PathBuf> {
    if let Some(on_path) = find_git_on_path() {
        return Some(on_path);
    }

    #[cfg(target_os = "windows")]
    {
        let program_files =
            std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
        let program_files_x86 = std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| "C:\\Program Files (x86)".to_string());
        for candidate in [
            PathBuf::from(&program_files).join("Git\\cmd\\git.exe"),
            PathBuf::from(&program_files).join("Git\\bin\\git.exe"),
            PathBuf::from(&program_files_x86).join("Git\\cmd\\git.exe"),
        ] {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }

    #[cfg(not(target_os = "windows"))]
    {
        for candidate in [
            "/usr/bin/git",
            "/usr/local/bin/git",
            "/opt/homebrew/bin/git",
        ] {
            let p = PathBuf::from(candidate);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }
}

pub fn discover_git() -> GitInstallationInfo {
    let Some(exe) = locate_git_executable() else {
        return GitInstallationInfo {
            available: false,
            executable: None,
            version: None,
        };
    };

    let exe_str = exe.to_string_lossy().into_owned();
    let mut cmd = Command::new(&exe);
    cmd.arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    match cmd.output() {
        Ok(out) if out.status.success() => {
            let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
            GitInstallationInfo {
                available: true,
                executable: Some(exe_str),
                version: if ver.is_empty() { None } else { Some(ver) },
            }
        }
        _ => GitInstallationInfo {
            available: false,
            executable: Some(exe_str),
            version: None,
        },
    }
}

/// Configures a native Git command with argument arrays and UTF-8 unquoted path output.
pub fn build_git_command(
    git_exe: &Path,
    working_dir: &Path,
    args: &[&str],
    optional_locks: bool,
) -> Command {
    let mut cmd = Command::new(git_exe);
    cmd.current_dir(working_dir)
        .arg("-c")
        .arg("core.quotePath=false")
        .args(args);
    if optional_locks {
        cmd.env("GIT_OPTIONAL_LOCKS", "0");
    }
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Executes Git synchronously using explicit argument arrays (never shell string interpolation).
pub fn run_git_sync(
    working_dir: &Path,
    args: &[&str],
    stdin_bytes: Option<&[u8]>,
    optional_locks: bool,
) -> Result<GitCommandOutput, String> {
    let git_exe = locate_git_executable()
        .ok_or_else(|| "Git executable was not found on this system.".to_string())?;

    let mut cmd = build_git_command(&git_exe, working_dir, args, optional_locks);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd
        .spawn()
        .map_err(|err| format!("Failed to spawn Git: {}", redact_secrets(&err.to_string())))?;

    if let Some(bytes) = stdin_bytes {
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(bytes)
                .map_err(|err| format!("Failed to write to Git stdin: {err}"))?;
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|err| format!("Failed waiting for Git: {err}"))?;

    Ok(GitCommandOutput {
        status_code: output.status.code().unwrap_or(-1),
        success: output.status.success(),
        stdout: output.stdout,
        stderr: output.stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_embedded_credentials_without_altering_normal_urls() {
        assert_eq!(
            redact_secrets(
                "fatal: unable to access 'https://alice:ghp_secret123@github.com/org/repo.git/'"
            ),
            "fatal: unable to access 'https://***@github.com/org/repo.git/'"
        );
        assert_eq!(
            redact_secrets("origin https://github.com/org/repo.git"),
            "origin https://github.com/org/repo.git"
        );
    }

    #[test]
    fn rejects_parent_traversal_and_absolute_paths() {
        assert!(validate_repo_relative_path("src/hello world.ts").is_ok());
        assert!(validate_repo_relative_path("../secret").is_err());
        assert!(validate_repo_relative_path("a\0b").is_err());
    }
}

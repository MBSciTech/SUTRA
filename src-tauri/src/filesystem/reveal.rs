use crate::filesystem::path_guard::{resolve_within_workspace, validate_workspace_root};
use std::process::Command;

/// Reveals a file or folder inside the host operating system's native file manager.
pub fn reveal_in_file_manager(root_raw: &str, target_raw: &str) -> Result<(), String> {
    let root = validate_workspace_root(root_raw)?;
    let target = resolve_within_workspace(&root, target_raw, true)?;

    #[cfg(target_os = "windows")]
    {
        let arg = if target.is_dir() {
            target.to_string_lossy().into_owned()
        } else {
            format!("/select,{}", target.to_string_lossy())
        };
        Command::new("explorer")
            .arg(arg)
            .spawn()
            .map_err(|err| format!("Failed to open Explorer: {err}"))?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("open");
        if !target.is_dir() {
            cmd.arg("-R");
        }
        cmd.arg(&target);
        cmd.spawn()
            .map_err(|err| format!("Failed to open Finder: {err}"))?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let open_target = if target.is_dir() {
            target.as_path()
        } else {
            target.parent().unwrap_or(target.as_path())
        };
        Command::new("xdg-open")
            .arg(open_target)
            .spawn()
            .map_err(|err| format!("Failed to open file manager: {err}"))?;
        Ok(())
    }
}

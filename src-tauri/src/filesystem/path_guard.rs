use crate::filesystem::file_io::strip_windows_verbatim_prefix;
use std::fs;
use std::path::{Component, Path, PathBuf};

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const INVALID_FILENAME_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// Returns `true` if `meta` represents a symbolic link or (on Windows) an NTFS junction / reparse point.
pub fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Canonicalizes a path and strips the Windows `\\?\` verbatim prefix.
pub fn canonicalize_clean(path: &Path) -> Result<PathBuf, String> {
    let canonical = fs::canonicalize(path)
        .map_err(|err| format!("Unable to resolve path '{}': {err}", path.display()))?;
    Ok(strip_windows_verbatim_prefix(canonical))
}

/// Validates a single filename or folder name for cross-platform safety.
pub fn validate_entry_name(raw_name: &str) -> Result<String, String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return Err("Name must not be empty.".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err("Name cannot be '.' or '..'.".to_string());
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || INVALID_FILENAME_CHARS.contains(&ch))
    {
        return Err("Name contains invalid filename characters.".to_string());
    }
    if trimmed.ends_with('.') || trimmed.ends_with(' ') {
        return Err("Name cannot end with a space or period.".to_string());
    }

    let stem = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_ascii_uppercase();
    if RESERVED_WINDOWS_NAMES.contains(&stem.as_str()) {
        return Err(format!("'{trimmed}' is a reserved system filename."));
    }

    Ok(trimmed.to_string())
}

/// Validates that a workspace root exists and is an accessible directory.
pub fn validate_workspace_root(raw_root: &str) -> Result<PathBuf, String> {
    let trimmed = raw_root.trim();
    if trimmed.is_empty() {
        return Err("Workspace path must not be empty.".to_string());
    }

    let path = PathBuf::from(trimmed);
    if !path.exists() {
        return Err(format!("Workspace directory not found: {trimmed}"));
    }
    if !path.is_dir() {
        return Err(format!("Workspace path is not a directory: {trimmed}"));
    }

    canonicalize_clean(&path)
}

fn ensure_no_parent_traversal(path: &Path) -> Result<(), String> {
    for component in path.components() {
        if matches!(component, Component::ParentDir) {
            return Err("Path traversal ('..') is not allowed.".to_string());
        }
    }
    Ok(())
}

fn is_within_root(root: &Path, candidate: &Path) -> bool {
    #[cfg(windows)]
    {
        let root_norm = root.to_string_lossy().to_ascii_lowercase();
        let cand_norm = candidate.to_string_lossy().to_ascii_lowercase();
        cand_norm == root_norm || cand_norm.starts_with(&format!("{root_norm}\\"))
    }
    #[cfg(not(windows))]
    {
        candidate.starts_with(root)
    }
}

fn is_strict_descendant(root: &Path, candidate: &Path) -> bool {
    #[cfg(windows)]
    {
        let root_norm = root.to_string_lossy().to_ascii_lowercase();
        let cand_norm = candidate.to_string_lossy().to_ascii_lowercase();
        cand_norm != root_norm && cand_norm.starts_with(&format!("{root_norm}\\"))
    }
    #[cfg(not(windows))]
    {
        candidate != root && candidate.starts_with(root)
    }
}

/// Resolves an existing path strictly inside `workspace_root` (or equal to it when `allow_root` is true).
/// Rejects path traversal and symlinks escaping the workspace root.
pub fn resolve_within_workspace(
    workspace_root: &Path,
    raw_target: &str,
    allow_root: bool,
) -> Result<PathBuf, String> {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() {
        return Err("Target path must not be empty.".to_string());
    }

    let raw_path = PathBuf::from(trimmed);
    ensure_no_parent_traversal(&raw_path)?;

    let meta = fs::symlink_metadata(&raw_path)
        .map_err(|err| format!("Path not accessible '{}': {err}", raw_path.display()))?;

    let resolved = if meta.file_type().is_symlink() {
        // Validate the parent directory of a symlink stays within workspace_root.
        let parent = raw_path
            .parent()
            .ok_or_else(|| "Invalid symlink path: missing parent directory.".to_string())?;
        let canonical_parent = canonicalize_clean(parent)?;
        if !is_within_root(workspace_root, &canonical_parent) {
            return Err("Access denied: path is outside the active workspace.".to_string());
        }
        let file_name = raw_path
            .file_name()
            .ok_or_else(|| "Invalid path: missing entry name.".to_string())?;
        canonical_parent.join(file_name)
    } else {
        canonicalize_clean(&raw_path)?
    };

    let valid = if allow_root {
        is_within_root(workspace_root, &resolved)
    } else {
        is_strict_descendant(workspace_root, &resolved)
    };

    if !valid {
        return Err("Access denied: path escapes the active workspace root.".to_string());
    }

    Ok(resolved)
}

/// Validates and builds a path for a new file or folder inside `parent_dir` within `workspace_root`.
pub fn resolve_new_child_within_workspace(
    workspace_root: &Path,
    raw_parent: &str,
    raw_name: &str,
) -> Result<PathBuf, String> {
    let clean_name = validate_entry_name(raw_name)?;
    let parent = resolve_within_workspace(workspace_root, raw_parent, true)?;

    let parent_meta = fs::symlink_metadata(&parent)
        .map_err(|err| format!("Parent folder not accessible '{}': {err}", parent.display()))?;
    if parent_meta.file_type().is_symlink() {
        return Err("Cannot create items inside a symlinked directory.".to_string());
    }
    if !parent_meta.is_dir() {
        return Err(format!(
            "Parent path is not a directory: {}",
            parent.display()
        ));
    }

    Ok(parent.join(clean_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-guard-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        canonicalize_clean(&dir).expect("canonical temp dir")
    }

    #[test]
    fn validates_entry_names_cross_platform() {
        assert_eq!(validate_entry_name("hello.ts").expect("valid"), "hello.ts");
        assert_eq!(
            validate_entry_name(".gitignore").expect("hidden valid"),
            ".gitignore"
        );
        assert!(validate_entry_name("").is_err());
        assert!(validate_entry_name(".").is_err());
        assert!(validate_entry_name("..").is_err());
        assert!(validate_entry_name("a/b").is_err());
        assert!(validate_entry_name("a\\b").is_err());
        assert!(validate_entry_name("bad:name").is_err());
        assert!(validate_entry_name("CON.txt").is_err());
    }

    #[test]
    fn prevents_path_traversal_outside_workspace() {
        let root = make_temp_dir("root");
        let outside = make_temp_dir("outside");
        let outside_file = outside.join("secret.txt");
        fs::write(&outside_file, "secret").expect("write outside");

        let nested = root.join("src");
        fs::create_dir_all(&nested).expect("create src");

        assert!(resolve_within_workspace(&root, &root.to_string_lossy(), true).is_ok());
        assert!(resolve_within_workspace(&root, &root.to_string_lossy(), false).is_err());
        assert!(resolve_within_workspace(&root, &nested.to_string_lossy(), false).is_ok());
        assert!(resolve_within_workspace(&root, &outside_file.to_string_lossy(), false).is_err());

        let traversal = format!(
            "{}\\..\\{}",
            root.display(),
            outside.file_name().unwrap().to_string_lossy()
        );
        assert!(resolve_within_workspace(&root, &traversal, true).is_err());

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }
}

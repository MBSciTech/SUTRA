use crate::filesystem::directory::{build_entry, WorkspaceEntry};
use crate::filesystem::path_guard::{
    resolve_new_child_within_workspace, resolve_within_workspace, validate_entry_name,
    validate_workspace_root,
};
use std::fs::{self, OpenOptions};

/// Creates an empty UTF-8 file inside `parent_raw` within `root_raw`.
pub fn create_workspace_file(
    root_raw: &str,
    parent_raw: &str,
    name_raw: &str,
) -> Result<WorkspaceEntry, String> {
    let root = validate_workspace_root(root_raw)?;
    let target = resolve_new_child_within_workspace(&root, parent_raw, name_raw)?;

    if target.exists() {
        return Err(format!(
            "An item named '{}' already exists in this folder.",
            target
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(name_raw)
        ));
    }

    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|err| format!("Failed to create file '{}': {err}", target.display()))?;

    let parent = target
        .parent()
        .ok_or_else(|| "Invalid created file path.".to_string())?;
    let meta = fs::symlink_metadata(&target)
        .map_err(|err| format!("Created file could not be inspected: {err}"))?;

    build_entry(&target, parent, &meta)
        .ok_or_else(|| "Failed to construct workspace entry for created file.".to_string())
}

/// Creates a new directory inside `parent_raw` within `root_raw`.
pub fn create_workspace_folder(
    root_raw: &str,
    parent_raw: &str,
    name_raw: &str,
) -> Result<WorkspaceEntry, String> {
    let root = validate_workspace_root(root_raw)?;
    let target = resolve_new_child_within_workspace(&root, parent_raw, name_raw)?;

    if target.exists() {
        return Err(format!(
            "An item named '{}' already exists in this folder.",
            target
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(name_raw)
        ));
    }

    fs::create_dir(&target)
        .map_err(|err| format!("Failed to create folder '{}': {err}", target.display()))?;

    let parent = target
        .parent()
        .ok_or_else(|| "Invalid created folder path.".to_string())?;
    let meta = fs::symlink_metadata(&target)
        .map_err(|err| format!("Created folder could not be inspected: {err}"))?;

    build_entry(&target, parent, &meta)
        .ok_or_else(|| "Failed to construct workspace entry for created folder.".to_string())
}

/// Renames an existing file or folder within `root_raw`.
pub fn rename_workspace_entry(
    root_raw: &str,
    source_raw: &str,
    new_name_raw: &str,
) -> Result<WorkspaceEntry, String> {
    let root = validate_workspace_root(root_raw)?;
    let source = resolve_within_workspace(&root, source_raw, false)?;
    let clean_new_name = validate_entry_name(new_name_raw)?;

    let parent = source
        .parent()
        .ok_or_else(|| "Cannot rename entry without a parent directory.".to_string())?;
    let target = parent.join(&clean_new_name);

    let current_name = source.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if current_name == clean_new_name {
        let meta = fs::symlink_metadata(&source)
            .map_err(|err| format!("Failed to inspect '{}': {err}", source.display()))?;
        return build_entry(&source, parent, &meta)
            .ok_or_else(|| "Failed to construct entry metadata.".to_string());
    }

    let is_case_only_rename = current_name.eq_ignore_ascii_case(&clean_new_name);
    if target.exists() && !is_case_only_rename {
        return Err(format!(
            "An item named '{clean_new_name}' already exists in this folder."
        ));
    }

    fs::rename(&source, &target)
        .map_err(|err| format!("Failed to rename '{}': {err}", source.display()))?;

    let meta = fs::symlink_metadata(&target)
        .map_err(|err| format!("Renamed item could not be inspected: {err}"))?;

    build_entry(&target, parent, &meta)
        .ok_or_else(|| "Failed to construct workspace entry after rename.".to_string())
}

/// Moves a file or directory tree strictly inside `root_raw` to the OS Trash / Recycle Bin.
/// Never falls back to permanent deletion if Trash fails.
pub fn delete_workspace_entry_to_trash(root_raw: &str, target_raw: &str) -> Result<(), String> {
    let root = validate_workspace_root(root_raw)?;
    let target = resolve_within_workspace(&root, target_raw, false)?;

    trash::delete(&target).map_err(|err| {
        format!(
            "Could not move '{}' to Trash (item was not deleted): {err}",
            target.display()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filesystem::path_guard::canonicalize_clean;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sutra-ops-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        canonicalize_clean(&dir).expect("canonical dir")
    }

    #[test]
    fn creates_renames_and_prevents_duplicates() {
        let root = make_temp_dir("crud");
        let root_str = root.to_string_lossy().into_owned();

        let folder =
            create_workspace_folder(&root_str, &root_str, "module").expect("create folder");
        assert!(folder.is_dir);
        assert!(create_workspace_folder(&root_str, &root_str, "module").is_err());

        let file = create_workspace_file(&root_str, &folder.path, "index.ts").expect("create file");
        assert!(!file.is_dir);
        assert!(create_workspace_file(&root_str, &folder.path, "index.ts").is_err());
        assert!(create_workspace_file(&root_str, &folder.path, "../escape.ts").is_err());

        let renamed =
            rename_workspace_entry(&root_str, &file.path, "main.ts").expect("rename file");
        assert_eq!(renamed.name, "main.ts");
        assert!(PathBuf::from(&renamed.path).exists());
        assert!(!PathBuf::from(&file.path).exists());

        // Cannot delete workspace root itself.
        assert!(delete_workspace_entry_to_trash(&root_str, &root_str).is_err());

        let _ = fs::remove_dir_all(&root);
    }
}

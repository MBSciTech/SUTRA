use crate::filesystem::path_guard::{resolve_within_workspace, validate_workspace_root};
use serde::Serialize;
use std::cmp::Ordering;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceEntry {
    pub name: String,
    pub path: String,
    pub parent_path: String,
    pub is_dir: bool,
    pub is_hidden: bool,
    pub is_symlink: bool,
    pub has_children: bool,
}

#[cfg(windows)]
fn is_hidden_entry(name: &str, metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    name.starts_with('.') || (metadata.file_attributes() & FILE_ATTRIBUTE_HIDDEN) != 0
}

#[cfg(not(windows))]
fn is_hidden_entry(name: &str, _metadata: &fs::Metadata) -> bool {
    name.starts_with('.')
}

fn directory_has_children(path: &Path, is_symlink: bool) -> bool {
    if is_symlink {
        return false;
    }
    match fs::read_dir(path) {
        Ok(mut iter) => iter.next().is_some(),
        Err(_) => false,
    }
}

pub fn build_entry(
    path: &Path,
    parent_path: &Path,
    metadata: &fs::Metadata,
) -> Option<WorkspaceEntry> {
    let name = path.file_name()?.to_str()?.to_string();
    let is_symlink = metadata.file_type().is_symlink();
    let is_dir = if is_symlink {
        fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
    } else {
        metadata.is_dir()
    };
    let is_hidden = is_hidden_entry(&name, metadata);
    let has_children = if is_dir {
        directory_has_children(path, is_symlink)
    } else {
        false
    };

    Some(WorkspaceEntry {
        name,
        path: path.to_string_lossy().into_owned(),
        parent_path: parent_path.to_string_lossy().into_owned(),
        is_dir,
        is_hidden,
        is_symlink,
        has_children,
    })
}

pub fn sort_entries(entries: &mut [WorkspaceEntry]) {
    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => {
            let lower_cmp = a.name.to_lowercase().cmp(&b.name.to_lowercase());
            if lower_cmp != Ordering::Equal {
                lower_cmp
            } else {
                a.name.cmp(&b.name)
            }
        }
    });
}

/// Lazily scans only the immediate children of `dir_raw` inside `root_raw`.
/// Never recurses into subdirectories or follows symlinks recursively.
pub fn list_directory_entries(
    root_raw: &str,
    dir_raw: &str,
    include_hidden: bool,
) -> Result<Vec<WorkspaceEntry>, String> {
    let root = validate_workspace_root(root_raw)?;
    let target_dir = resolve_within_workspace(&root, dir_raw, true)?;

    let dir_meta = fs::symlink_metadata(&target_dir)
        .map_err(|err| format!("Unable to inspect folder '{}': {err}", target_dir.display()))?;
    if dir_meta.file_type().is_symlink() {
        return Err("Refusing to traverse symlinked directory.".to_string());
    }
    if !dir_meta.is_dir() {
        return Err(format!("Path is not a directory: {}", target_dir.display()));
    }

    let read_dir = fs::read_dir(&target_dir)
        .map_err(|err| format!("Unable to read directory '{}': {err}", target_dir.display()))?;

    let mut entries = Vec::new();
    for item_res in read_dir {
        let Ok(item) = item_res else {
            continue;
        };
        let item_path = item.path();
        let Ok(meta) = fs::symlink_metadata(&item_path) else {
            continue;
        };
        let Some(entry) = build_entry(&item_path, &target_dir, &meta) else {
            continue;
        };
        if !include_hidden && entry.is_hidden {
            continue;
        }
        entries.push(entry);
    }

    sort_entries(&mut entries);
    Ok(entries)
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
        let dir = std::env::temp_dir().join(format!("sutra-dir-{label}-{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        canonicalize_clean(&dir).expect("canonical dir")
    }

    #[test]
    fn sorts_folders_before_files_case_insensitively_including_hidden() {
        let root = make_temp_dir("sort");
        fs::create_dir_all(root.join("src/nested")).expect("src/nested");
        fs::create_dir_all(root.join(".github")).expect(".github");
        fs::create_dir_all(root.join("Alpha")).expect("Alpha");
        fs::write(root.join("zeta.txt"), "z").expect("zeta");
        fs::write(root.join(".env"), "KEY=VAL").expect(".env");
        fs::write(root.join("Beta.ts"), "b").expect("Beta");

        let root_str = root.to_string_lossy().into_owned();
        let all = list_directory_entries(&root_str, &root_str, true).expect("list all");
        let names: Vec<String> = all.iter().map(|e| e.name.clone()).collect();
        assert_eq!(
            names,
            vec![".github", "Alpha", "src", ".env", "Beta.ts", "zeta.txt"]
        );
        assert!(all[0].is_hidden);
        assert!(all[2].has_children); // src has nested
        assert!(!all[1].has_children); // Alpha is empty

        let visible_only =
            list_directory_entries(&root_str, &root_str, false).expect("list visible");
        let visible_names: Vec<String> = visible_only.iter().map(|e| e.name.clone()).collect();
        assert_eq!(visible_names, vec!["Alpha", "src", "Beta.ts", "zeta.txt"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn lazy_loading_only_returns_immediate_children() {
        let root = make_temp_dir("lazy");
        fs::create_dir_all(root.join("a/b/c")).expect("nested dirs");
        fs::write(root.join("a/b/c/deep.txt"), "deep").expect("deep file");

        let root_str = root.to_string_lossy().into_owned();
        let root_entries = list_directory_entries(&root_str, &root_str, true).expect("list root");
        assert_eq!(root_entries.len(), 1);
        assert_eq!(root_entries[0].name, "a");
        assert!(root_entries[0].has_children);

        let _ = fs::remove_dir_all(&root);
    }
}

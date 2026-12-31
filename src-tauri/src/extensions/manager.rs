use crate::ai::permissions::is_sensitive_agent_path;
use crate::extensions::manifest::{parse_and_validate_manifest, ExtensionManifest};
use crate::filesystem::path_guard::{
    canonicalize_clean, resolve_within_workspace, validate_workspace_root,
};
use crate::storage::db::DatabaseState;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const PREF_EXTENSIONS_STATE: &str = "extensions_registry_state";
const BUILTIN_WORKSPACE_STATS_MANIFEST: &str =
    include_str!("../../../extensions/sutra-workspace-stats/sutra-extension.json");

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedExtensionState {
    pub enabled: bool,
    pub granted_permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionDescriptor {
    pub manifest: ExtensionManifest,
    pub builtin: bool,
    pub enabled: bool,
    pub granted_permissions: Vec<String>,
    pub install_path: Option<String>,
    pub validation_error: Option<String>,
}

#[derive(Clone)]
pub struct ExtensionManagerState {
    extensions_dir: PathBuf,
}

impl ExtensionManagerState {
    pub fn new(extensions_dir: PathBuf) -> Self {
        Self { extensions_dir }
    }

    fn load_state_map(db: &DatabaseState) -> HashMap<String, PersistedExtensionState> {
        if let Ok(Some(raw)) = db.get_preference(PREF_EXTENSIONS_STATE) {
            if let Ok(parsed) =
                serde_json::from_str::<HashMap<String, PersistedExtensionState>>(&raw)
            {
                return parsed;
            }
        }
        HashMap::new()
    }

    fn save_state_map(
        db: &DatabaseState,
        map: &HashMap<String, PersistedExtensionState>,
    ) -> Result<(), String> {
        let json = serde_json::to_string(map)
            .map_err(|err| format!("Failed serializing extension state: {err}"))?;
        db.set_preference(PREF_EXTENSIONS_STATE, &json)
    }

    fn builtin_descriptors(
        state_map: &HashMap<String, PersistedExtensionState>,
    ) -> Vec<ExtensionDescriptor> {
        let mut out = Vec::new();
        if let Ok(manifest) = parse_and_validate_manifest(BUILTIN_WORKSPACE_STATS_MANIFEST) {
            let st = state_map.get(&manifest.id);
            let enabled = st.map(|s| s.enabled).unwrap_or(true);
            let granted_permissions = st
                .map(|s| {
                    s.granted_permissions
                        .iter()
                        .filter(|p| manifest.permissions.contains(p))
                        .cloned()
                        .collect()
                })
                .unwrap_or_else(|| manifest.permissions.clone());

            out.push(ExtensionDescriptor {
                manifest,
                builtin: true,
                enabled,
                granted_permissions,
                install_path: None,
                validation_error: None,
            });
        }
        out
    }

    pub fn discover_extensions(&self, db: &DatabaseState) -> Vec<ExtensionDescriptor> {
        let state_map = Self::load_state_map(db);
        let mut list = Self::builtin_descriptors(&state_map);

        if let Ok(entries) = fs::read_dir(&self.extensions_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let manifest_path = path.join("sutra-extension.json");
                let Ok(raw) = fs::read_to_string(&manifest_path) else {
                    continue;
                };
                match parse_and_validate_manifest(&raw) {
                    Ok(manifest) => {
                        // Built-in IDs cannot be shadowed by user installs
                        if list.iter().any(|b| b.manifest.id == manifest.id) {
                            continue;
                        }
                        let st = state_map.get(&manifest.id);
                        let enabled = st.map(|s| s.enabled).unwrap_or(false);
                        let granted_permissions = st
                            .map(|s| {
                                s.granted_permissions
                                    .iter()
                                    .filter(|p| manifest.permissions.contains(p))
                                    .cloned()
                                    .collect()
                            })
                            .unwrap_or_default();

                        list.push(ExtensionDescriptor {
                            manifest,
                            builtin: false,
                            enabled,
                            granted_permissions,
                            install_path: Some(path.to_string_lossy().into_owned()),
                            validation_error: None,
                        });
                    }
                    Err(err) => {
                        let fallback_id = path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("invalid.extension")
                            .to_string();
                        if let Ok(invalid_manifest) = parse_and_validate_manifest(&format!(
                            r#"{{"id":"invalid.{}","name":"Invalid Extension","version":"0.0.0","main":"index.js","engines":{{"sutra":">=0.1.0"}}}}"#,
                            fallback_id
                                .chars()
                                .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                                .collect::<String>()
                                .to_ascii_lowercase()
                        )) {
                            list.push(ExtensionDescriptor {
                                manifest: invalid_manifest,
                                builtin: false,
                                enabled: false,
                                granted_permissions: Vec::new(),
                                install_path: Some(path.to_string_lossy().into_owned()),
                                validation_error: Some(err),
                            });
                        }
                    }
                }
            }
        }

        list
    }

    pub fn install_from_folder(
        &self,
        db: &DatabaseState,
        source_folder: &str,
    ) -> Result<ExtensionDescriptor, String> {
        let src_raw = Path::new(source_folder.trim());
        if !src_raw.is_dir() {
            return Err("Selected extension source is not an accessible directory.".to_string());
        }
        let src_canon = canonicalize_clean(src_raw)?;
        let manifest_path = src_canon.join("sutra-extension.json");
        let raw_manifest = fs::read_to_string(&manifest_path).map_err(|_| {
            "Extension folder must contain a 'sutra-extension.json' manifest.".to_string()
        })?;
        let manifest = parse_and_validate_manifest(&raw_manifest)?;

        if Self::builtin_descriptors(&HashMap::new())
            .iter()
            .any(|b| b.manifest.id == manifest.id)
        {
            return Err(format!(
                "Cannot override first-party built-in extension '{}'.",
                manifest.id
            ));
        }

        let entry_str = src_canon
            .join(&manifest.main)
            .to_string_lossy()
            .into_owned();
        let entry_path = resolve_within_workspace(&src_canon, &entry_str, false)?;
        if !entry_path.is_file() {
            return Err(format!(
                "Declared entry file '{}' does not exist inside extension folder.",
                manifest.main
            ));
        }

        fs::create_dir_all(&self.extensions_dir)
            .map_err(|err| format!("Failed creating managed extensions directory: {err}"))?;
        let target_dir = self.extensions_dir.join(&manifest.id);
        if target_dir.exists() {
            fs::remove_dir_all(&target_dir)
                .map_err(|err| format!("Failed replacing existing extension folder: {err}"))?;
        }
        copy_dir_no_symlinks(&src_canon, &src_canon, &target_dir)?;

        let mut map = Self::load_state_map(db);
        let granted = manifest.permissions.clone();
        map.insert(
            manifest.id.clone(),
            PersistedExtensionState {
                enabled: true,
                granted_permissions: granted.clone(),
            },
        );
        Self::save_state_map(db, &map)?;

        Ok(ExtensionDescriptor {
            manifest,
            builtin: false,
            enabled: true,
            granted_permissions: granted,
            install_path: Some(target_dir.to_string_lossy().into_owned()),
            validation_error: None,
        })
    }

    pub fn set_enabled(
        &self,
        db: &DatabaseState,
        extension_id: &str,
        enabled: bool,
    ) -> Result<(), String> {
        let descriptors = self.discover_extensions(db);
        let desc = descriptors
            .into_iter()
            .find(|d| d.manifest.id == extension_id)
            .ok_or_else(|| format!("Extension '{extension_id}' is not installed."))?;
        if desc.validation_error.is_some() && enabled {
            return Err("Cannot enable an extension with an invalid manifest.".to_string());
        }

        let mut map = Self::load_state_map(db);
        let entry =
            map.entry(extension_id.to_string())
                .or_insert_with(|| PersistedExtensionState {
                    enabled,
                    granted_permissions: desc.granted_permissions.clone(),
                });
        entry.enabled = enabled;
        Self::save_state_map(db, &map)
    }

    pub fn set_permissions(
        &self,
        db: &DatabaseState,
        extension_id: &str,
        granted_permissions: Vec<String>,
    ) -> Result<Vec<String>, String> {
        let descriptors = self.discover_extensions(db);
        let desc = descriptors
            .into_iter()
            .find(|d| d.manifest.id == extension_id)
            .ok_or_else(|| format!("Extension '{extension_id}' is not installed."))?;

        let filtered: Vec<String> = granted_permissions
            .into_iter()
            .filter(|p| desc.manifest.permissions.contains(p))
            .collect();

        let mut map = Self::load_state_map(db);
        let entry =
            map.entry(extension_id.to_string())
                .or_insert_with(|| PersistedExtensionState {
                    enabled: desc.enabled,
                    granted_permissions: filtered.clone(),
                });
        entry.granted_permissions = filtered.clone();
        Self::save_state_map(db, &map)?;
        Ok(filtered)
    }

    pub fn uninstall_extension(
        &self,
        db: &DatabaseState,
        extension_id: &str,
    ) -> Result<(), String> {
        let descriptors = self.discover_extensions(db);
        let desc = descriptors
            .into_iter()
            .find(|d| d.manifest.id == extension_id)
            .ok_or_else(|| format!("Extension '{extension_id}' is not installed."))?;
        if desc.builtin {
            return Err(
                "First-party built-in extensions can be disabled but not uninstalled.".to_string(),
            );
        }

        let target_dir = self.extensions_dir.join(extension_id);
        if target_dir.exists() {
            fs::remove_dir_all(&target_dir)
                .map_err(|err| format!("Failed removing extension files: {err}"))?;
        }
        let mut map = Self::load_state_map(db);
        map.remove(extension_id);
        Self::save_state_map(db, &map)
    }

    pub fn scoped_read_workspace_file(
        &self,
        db: &DatabaseState,
        extension_id: &str,
        workspace_root: Option<&str>,
        relative_path: &str,
    ) -> Result<String, String> {
        let descriptors = self.discover_extensions(db);
        let desc = descriptors
            .into_iter()
            .find(|d| d.manifest.id == extension_id)
            .ok_or_else(|| format!("Extension '{extension_id}' is not installed."))?;

        if !desc.enabled {
            return Err(format!("Extension '{extension_id}' is disabled."));
        }
        if !desc
            .granted_permissions
            .iter()
            .any(|p| p == "workspace:read")
        {
            return Err(format!(
                "Permission denied: extension '{extension_id}' lacks 'workspace:read' capability."
            ));
        }

        let ws_raw = workspace_root
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "No active workspace is open.".to_string())?;
        let ws_canon = validate_workspace_root(ws_raw)?;

        let rel_trimmed = relative_path.trim().trim_start_matches(['/', '\\']);
        if rel_trimmed.is_empty() || Path::new(rel_trimmed).is_absolute() {
            return Err("Extensions must request clean workspace-relative paths.".to_string());
        }
        let candidate = ws_canon.join(rel_trimmed);
        let candidate_str = candidate.to_string_lossy().into_owned();
        let resolved = resolve_within_workspace(&ws_canon, &candidate_str, false)?;
        if is_sensitive_agent_path(&resolved, &[]).is_some() {
            return Err(format!(
                "Access blocked: '{}' matches SUTRA sensitive-file exclusions.",
                rel_trimmed
            ));
        }
        if !resolved.is_file() {
            return Err(format!("File not found: '{}'.", rel_trimmed));
        }
        let bytes = fs::read(&resolved).map_err(|err| format!("Failed reading file: {err}"))?;
        if bytes.len() > 512 * 1024 {
            return Err("File exceeds 512 KB extension read limit.".to_string());
        }
        String::from_utf8(bytes).map_err(|_| "File is not valid UTF-8 text.".to_string())
    }

    pub fn shutdown_all(&self) {
        // Native extension processes, if added later, are terminated cleanly here.
    }
}

fn copy_dir_no_symlinks(root: &Path, src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|err| format!("Failed creating '{}': {err}", dst.display()))?;
    for entry in
        fs::read_dir(src).map_err(|err| format!("Failed reading extension folder: {err}"))?
    {
        let entry = entry.map_err(|err| format!("Failed iterating extension entry: {err}"))?;
        let src_path = entry.path();
        let meta = fs::symlink_metadata(&src_path)
            .map_err(|err| format!("Failed inspecting '{}': {err}", src_path.display()))?;
        if meta.file_type().is_symlink() {
            return Err("Extension package cannot contain symlinks.".to_string());
        }
        let resolved = canonicalize_clean(&src_path)?;
        if !resolved.starts_with(root) {
            return Err("Extension package path escaped source root.".to_string());
        }
        let target = dst.join(entry.file_name());
        if meta.is_dir() {
            copy_dir_no_symlinks(root, &src_path, &target)?;
        } else if meta.is_file() {
            fs::copy(&src_path, &target)
                .map_err(|err| format!("Failed copying '{}': {err}", src_path.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn enforces_manifest_permissions_lifecycle_and_scoped_workspace_read() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("sutra-ext-test-{nanos}"));
        let ext_store = root.join("store");
        let pkg_dir = root.join("sample-ext");
        let ws_dir = root.join("workspace");
        fs::create_dir_all(&pkg_dir).unwrap();
        fs::create_dir_all(&ws_dir).unwrap();

        fs::write(
            pkg_dir.join("sutra-extension.json"),
            r#"{
                "id": "example.hello",
                "name": "Hello Extension",
                "version": "0.2.0",
                "publisher": "Example",
                "main": "index.js",
                "engines": { "sutra": ">=0.1.0" },
                "permissions": ["workspace:read", "commands:register"]
            }"#,
        )
        .unwrap();
        fs::write(pkg_dir.join("index.js"), "export function activate() {}").unwrap();
        fs::write(ws_dir.join("README.md"), "# Demo Project").unwrap();
        fs::write(ws_dir.join(".env"), "SECRET=123").unwrap();

        let db = DatabaseState::open_in_memory().unwrap();
        let mgr = ExtensionManagerState::new(ext_store);

        // Built-in first-party reference extension present cleanly
        let initial = mgr.discover_extensions(&db);
        assert!(initial
            .iter()
            .any(|d| d.manifest.id == "sutra.workspace-stats" && d.builtin));

        // Install external extension cleanly
        let installed = mgr
            .install_from_folder(&db, &pkg_dir.to_string_lossy())
            .expect("install succeeds");
        assert!(installed.enabled);

        // Scoped workspace read succeeds for allowed non-sensitive file
        let ws_str = ws_dir.to_string_lossy().into_owned();
        let readme = mgr
            .scoped_read_workspace_file(&db, "example.hello", Some(&ws_str), "README.md")
            .expect("allowed read");
        assert_eq!(readme, "# Demo Project");

        // Rejects sensitive files & traversal
        assert!(mgr
            .scoped_read_workspace_file(&db, "example.hello", Some(&ws_str), ".env")
            .is_err());
        assert!(mgr
            .scoped_read_workspace_file(
                &db,
                "example.hello",
                Some(&ws_str),
                "../sample-ext/index.js"
            )
            .is_err());

        // Revoking workspace:read permission blocks file read immediately
        mgr.set_permissions(&db, "example.hello", vec!["commands:register".to_string()])
            .unwrap();
        let denied = mgr
            .scoped_read_workspace_file(&db, "example.hello", Some(&ws_str), "README.md")
            .unwrap_err();
        assert!(denied.contains("lacks 'workspace:read'"));

        // Disable & uninstall lifecycle
        mgr.set_enabled(&db, "example.hello", false).unwrap();
        mgr.uninstall_extension(&db, "example.hello").unwrap();
        assert!(!mgr
            .discover_extensions(&db)
            .iter()
            .any(|d| d.manifest.id == "example.hello"));

        let _ = fs::remove_dir_all(&root);
    }
}

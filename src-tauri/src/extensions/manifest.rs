use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Component, Path};

pub const ALLOWED_CAPABILITIES: &[&str] = &[
    "workspace:read",
    "editor:read",
    "commands:register",
    "notifications:show",
    "output:log",
    "languages:register",
    "panels:contribute",
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionEngines {
    pub sutra: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCommandContribution {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionPanelContribution {
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionLanguageContribution {
    pub id: String,
    pub label: String,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionContributes {
    #[serde(default)]
    pub commands: Vec<ExtensionCommandContribution>,
    #[serde(default)]
    pub panels: Vec<ExtensionPanelContribution>,
    #[serde(default)]
    pub languages: Vec<ExtensionLanguageContribution>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_publisher")]
    pub publisher: String,
    pub main: String,
    pub engines: ExtensionEngines,
    #[serde(default)]
    pub activation_events: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub contributes: ExtensionContributes,
}

fn default_publisher() -> String {
    "unknown".to_string()
}

pub fn is_valid_extension_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if !(3..=64).contains(&bytes.len()) {
        return false;
    }
    let first = bytes[0];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    bytes
        .iter()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'.' || *b == b'-')
}

pub fn is_valid_relative_entry(main_path: &str) -> bool {
    let trimmed = main_path.trim();
    if trimmed.is_empty() || trimmed.contains('\\') && Path::new(trimmed).is_absolute() {
        return false;
    }
    if trimmed.starts_with('/') || trimmed.starts_with('\\') {
        return false;
    }
    if trimmed.len() >= 2 && trimmed.as_bytes()[1] == b':' {
        return false;
    }
    let p = Path::new(trimmed);
    let mut has_normal = false;
    for comp in p.components() {
        match comp {
            Component::Normal(_) => has_normal = true,
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    has_normal
}

pub fn parse_and_validate_manifest(raw_json: &str) -> Result<ExtensionManifest, String> {
    let mut manifest: ExtensionManifest = serde_json::from_str(raw_json)
        .map_err(|err| format!("Invalid extension manifest JSON: {err}"))?;

    manifest.id = manifest.id.trim().to_string();
    manifest.name = manifest.name.trim().to_string();
    manifest.version = manifest.version.trim().to_string();
    manifest.main = manifest.main.trim().to_string();
    manifest.engines.sutra = manifest.engines.sutra.trim().to_string();

    if !is_valid_extension_id(&manifest.id) {
        return Err(
            "Invalid extension id: expected 3-64 lowercase alphanumeric, '.', or '-' characters."
                .to_string(),
        );
    }
    if manifest.name.is_empty() {
        return Err("Extension manifest 'name' must not be empty.".to_string());
    }
    if manifest.version.is_empty() || !manifest.version.contains('.') {
        return Err("Extension manifest 'version' must be semver (e.g. 0.1.0).".to_string());
    }
    if manifest.engines.sutra.is_empty() {
        return Err("Extension manifest 'engines.sutra' is required.".to_string());
    }
    if !is_valid_relative_entry(&manifest.main) {
        return Err(
            "Extension manifest 'main' must be a safe relative file path without '..' traversal."
                .to_string(),
        );
    }

    let mut seen = HashSet::new();
    let mut normalized_perms = Vec::new();
    for perm in &manifest.permissions {
        let p = perm.trim();
        if !ALLOWED_CAPABILITIES.contains(&p) {
            return Err(format!("Unsupported extension permission '{p}'."));
        }
        if seen.insert(p.to_string()) {
            normalized_perms.push(p.to_string());
        }
    }
    manifest.permissions = normalized_perms;

    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_good_manifest_and_rejects_traversal_and_bad_permissions() {
        let ok = parse_and_validate_manifest(
            r#"{
                "id": "sutra.workspace-stats",
                "name": "Workspace Summary",
                "version": "0.1.0",
                "publisher": "SUTRA",
                "main": "src/index.ts",
                "engines": { "sutra": ">=0.1.0" },
                "permissions": ["workspace:read", "commands:register"]
            }"#,
        )
        .expect("valid manifest");
        assert_eq!(ok.permissions.len(), 2);

        let traversal = parse_and_validate_manifest(
            r#"{
                "id": "bad.ext",
                "name": "Bad",
                "version": "0.1.0",
                "main": "../escape.js",
                "engines": { "sutra": ">=0.1.0" }
            }"#,
        );
        assert!(traversal.is_err());

        let unknown_perm = parse_and_validate_manifest(
            r#"{
                "id": "bad.perm",
                "name": "Bad Perm",
                "version": "0.1.0",
                "main": "index.js",
                "engines": { "sutra": ">=0.1.0" },
                "permissions": ["os:exec"]
            }"#,
        );
        assert!(unknown_perm.is_err());
    }
}

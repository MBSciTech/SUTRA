use crate::filesystem::directory::WorkspaceEntry;
use crate::storage::db::{RecentWorkspaceRecord, WorkspaceSessionRecord};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    pub root_path: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentWorkspaceStatus {
    pub root_path: String,
    pub name: String,
    pub last_opened_at: i64,
    pub exists: bool,
    pub is_accessible: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenWorkspacePayload {
    pub workspace: WorkspaceInfo,
    pub root_entries: Vec<WorkspaceEntry>,
    pub session: Option<WorkspaceSessionRecord>,
    pub recent_workspaces: Vec<RecentWorkspaceStatus>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupWorkspacePayload {
    pub opened: Option<OpenWorkspacePayload>,
    pub missing_workspace_path: Option<String>,
    pub recent_workspaces: Vec<RecentWorkspaceStatus>,
    pub theme: Option<String>,
    pub sidebar_visible: bool,
    pub sidebar_width: i64,
    pub show_hidden_files: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RenamedPathPair {
    pub from_path: String,
    pub to_path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceFsEvent {
    pub workspace_root: String,
    pub changed_directories: Vec<String>,
    pub modified_files: Vec<String>,
    pub removed_paths: Vec<String>,
    pub renamed_paths: Vec<RenamedPathPair>,
}

impl From<RecentWorkspaceRecord> for RecentWorkspaceStatus {
    fn from(rec: RecentWorkspaceRecord) -> Self {
        let p = std::path::Path::new(&rec.root_path);
        let exists = p.exists();
        let is_accessible = exists && p.is_dir() && std::fs::read_dir(p).is_ok();
        Self {
            root_path: rec.root_path,
            name: rec.name,
            last_opened_at: rec.last_opened_at,
            exists,
            is_accessible,
        }
    }
}

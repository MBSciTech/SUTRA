use crate::storage::migrations::run_migrations;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecentWorkspaceRecord {
    pub root_path: String,
    pub name: String,
    pub last_opened_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedDocumentRecord {
    pub file_path: String,
    pub tab_order: i64,
    pub is_preview: bool,
    pub cursor_line: i64,
    pub cursor_column: i64,
    pub scroll_top: f64,
    pub scroll_left: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSessionRecord {
    pub workspace_root: String,
    pub active_document_path: Option<String>,
    pub preview_document_path: Option<String>,
    pub sidebar_visible: bool,
    pub sidebar_width: i64,
    pub show_hidden_files: bool,
    pub open_documents: Vec<PersistedDocumentRecord>,
    pub expanded_folders: Vec<String>,
    #[serde(default)]
    pub pinned_folders: Vec<String>,
    #[serde(default)]
    pub active_explorer_view: Option<String>,
    #[serde(default)]
    pub pinned_expanded_folders: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PanelLayoutRecord {
    pub placement: String,
    pub size_px: i64,
    pub is_open: bool,
    pub active_tab: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTerminalSessionRecord {
    pub id: String,
    pub tab_order: i64,
    pub name: String,
    pub shell_id: String,
    pub shell_executable: String,
    pub cwd: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TerminalWorkspacePersistenceRecord {
    pub scope_key: String,
    pub active_terminal_id: Option<String>,
    pub preferred_shell_id: Option<String>,
    pub sessions: Vec<PersistedTerminalSessionRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedRemoteProfileRecord {
    pub id: String,
    pub provider_id: String,
    pub profile_name: String,
    pub sanitized_endpoint: String,
    pub credential_key: String,
    pub remote_working_dir: String,
    pub last_connected_at: Option<i64>,
    pub last_runtime_summary: Option<String>,
    pub last_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedRemoteSyncConfigRecord {
    pub scope_key: String,
    pub profile_id: String,
    pub remote_working_dir: String,
    pub selected_paths_json: String,
    pub exclusions_json: String,
    pub max_file_size_mb: i64,
    pub auto_sync_notebook: bool,
    pub paused: bool,
    pub last_synced_at: Option<i64>,
    pub synced_manifest_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedNotebookBindingRecord {
    pub notebook_key: String,
    pub runtime_mode: String,
    pub profile_id: Option<String>,
    pub remote_kernel_id: Option<String>,
    pub remote_kernel_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTrustedRootRecord {
    pub id: String,
    pub root_path: String,
    pub label: String,
    pub remote_subdir: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedPathMappingRecord {
    pub profile_id: String,
    pub scope_key: String,
    pub local_path: String,
    pub remote_path: String,
    pub kind: String,
    pub sha256: String,
    pub size_bytes: i64,
    pub last_synced_at: i64,
}

/// Thread-safe SQLite metadata store for workspaces, sessions, and app preferences.
#[derive(Clone)]
pub struct DatabaseState {
    pub(crate) conn: Arc<Mutex<Connection>>,
}

fn unix_timestamp_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn configure_and_migrate(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )
    .map_err(|err| format!("Failed to configure SQLite pragmas: {err}"))?;

    let integrity: String = conn
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|err| format!("SQLite integrity check failed: {err}"))?;

    if integrity.to_lowercase() != "ok" {
        return Err(format!("SQLite integrity check returned: {integrity}"));
    }

    run_migrations(conn)
}

impl DatabaseState {
    /// Opens or creates the SQLite database at `db_path`, recovering gracefully
    /// by backing up corrupt database files instead of blocking startup.
    pub fn open(db_path: &Path) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Failed to create app data directory: {err}"))?;
        }

        match Connection::open(db_path) {
            Ok(conn) => match configure_and_migrate(&conn) {
                Ok(()) => Ok(Self {
                    conn: Arc::new(Mutex::new(conn)),
                }),
                Err(_) => {
                    drop(conn);
                    Self::recover_corrupt_database(db_path)
                }
            },
            Err(_) => Self::recover_corrupt_database(db_path),
        }
    }

    fn recover_corrupt_database(db_path: &Path) -> Result<Self, String> {
        if db_path.exists() {
            let backup_name = format!(
                "{}.corrupt.{}",
                db_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("sutra.db"),
                unix_timestamp_secs()
            );
            let backup_path: PathBuf = db_path.with_file_name(backup_name);
            let _ = fs::rename(db_path, backup_path);
        }

        let conn = Connection::open(db_path)
            .map_err(|err| format!("Failed to recreate SQLite database: {err}"))?;
        configure_and_migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|err| format!("Failed to open in-memory SQLite: {err}"))?;
        configure_and_migrate(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn record_workspace_open(&self, root_path: &str, name: &str) -> Result<i64, String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        conn.execute(
            "INSERT INTO workspaces (root_path, name, last_opened_at, created_at)
             VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT(root_path) DO UPDATE SET
               name = excluded.name,
               last_opened_at = excluded.last_opened_at",
            params![root_path, name, now],
        )
        .map_err(|err| format!("Failed to record workspace: {err}"))?;

        let workspace_id: i64 = conn
            .query_row(
                "SELECT id FROM workspaces WHERE root_path = ?1",
                params![root_path],
                |row| row.get(0),
            )
            .map_err(|err| format!("Failed to query workspace id: {err}"))?;

        conn.execute(
            "INSERT INTO app_preferences (key, value, updated_at)
             VALUES ('last_workspace_path', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET
               value = excluded.value,
               updated_at = excluded.updated_at",
            params![root_path, now],
        )
        .map_err(|err| format!("Failed to persist last_workspace_path: {err}"))?;

        Ok(workspace_id)
    }

    pub fn get_last_workspace_path(&self) -> Result<Option<String>, String> {
        self.get_preference("last_workspace_path")
    }

    pub fn clear_last_workspace_path(&self) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM app_preferences WHERE key = 'last_workspace_path'",
            [],
        )
        .map_err(|err| format!("Failed to clear last_workspace_path: {err}"))?;
        Ok(())
    }

    pub fn list_recent_workspaces(&self, limit: i64) -> Result<Vec<RecentWorkspaceRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT root_path, name, last_opened_at
                 FROM workspaces
                 ORDER BY last_opened_at DESC
                 LIMIT ?1",
            )
            .map_err(|err| format!("Failed to prepare recent workspaces query: {err}"))?;

        let rows = stmt
            .query_map(params![limit], |row| {
                Ok(RecentWorkspaceRecord {
                    root_path: row.get(0)?,
                    name: row.get(1)?,
                    last_opened_at: row.get(2)?,
                })
            })
            .map_err(|err| format!("Failed to query recent workspaces: {err}"))?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row.map_err(|err| format!("Failed to read workspace row: {err}"))?);
        }
        Ok(results)
    }

    pub fn remove_workspace(&self, root_path: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM workspaces WHERE root_path = ?1",
            params![root_path],
        )
        .map_err(|err| format!("Failed to remove workspace: {err}"))?;

        conn.execute(
            "DELETE FROM app_preferences WHERE key = 'last_workspace_path' AND value = ?1",
            params![root_path],
        )
        .map_err(|err| format!("Failed to clear removed last workspace: {err}"))?;

        Ok(())
    }

    pub fn save_workspace_session(&self, session: &WorkspaceSessionRecord) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let tx = conn
            .transaction()
            .map_err(|err| format!("Failed to start session transaction: {err}"))?;

        let workspace_id: Option<i64> = tx
            .query_row(
                "SELECT id FROM workspaces WHERE root_path = ?1",
                params![session.workspace_root],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| format!("Failed to look up workspace for session: {err}"))?;

        let workspace_id = match workspace_id {
            Some(id) => id,
            None => {
                let name = Path::new(&session.workspace_root)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Workspace")
                    .to_string();
                tx.execute(
                    "INSERT INTO workspaces (root_path, name, last_opened_at, created_at)
                     VALUES (?1, ?2, ?3, ?3)",
                    params![session.workspace_root, name, now],
                )
                .map_err(|err| format!("Failed to insert workspace during session save: {err}"))?;
                tx.last_insert_rowid()
            }
        };

        tx.execute(
            "INSERT INTO workspace_sessions (
                workspace_id,
                active_document_path,
                preview_document_path,
                sidebar_visible,
                sidebar_width,
                show_hidden_files,
                active_explorer_view,
                updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(workspace_id) DO UPDATE SET
                active_document_path = excluded.active_document_path,
                preview_document_path = excluded.preview_document_path,
                sidebar_visible = excluded.sidebar_visible,
                sidebar_width = excluded.sidebar_width,
                show_hidden_files = excluded.show_hidden_files,
                active_explorer_view = excluded.active_explorer_view,
                updated_at = excluded.updated_at",
            params![
                workspace_id,
                session.active_document_path,
                session.preview_document_path,
                if session.sidebar_visible { 1i64 } else { 0i64 },
                session.sidebar_width.clamp(160, 640),
                if session.show_hidden_files {
                    1i64
                } else {
                    0i64
                },
                session.active_explorer_view,
                now,
            ],
        )
        .map_err(|err| format!("Failed to save workspace session: {err}"))?;

        tx.execute(
            "DELETE FROM open_documents WHERE workspace_id = ?1",
            params![workspace_id],
        )
        .map_err(|err| format!("Failed to clear old open_documents: {err}"))?;

        {
            let mut doc_stmt = tx
                .prepare(
                    "INSERT INTO open_documents (
                        workspace_id, file_path, tab_order, is_preview,
                        cursor_line, cursor_column, scroll_top, scroll_left
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )
                .map_err(|err| format!("Failed to prepare open_documents insert: {err}"))?;

            for doc in &session.open_documents {
                doc_stmt
                    .execute(params![
                        workspace_id,
                        doc.file_path,
                        doc.tab_order,
                        if doc.is_preview { 1i64 } else { 0i64 },
                        doc.cursor_line.max(1),
                        doc.cursor_column.max(1),
                        doc.scroll_top.max(0.0),
                        doc.scroll_left.max(0.0),
                    ])
                    .map_err(|err| format!("Failed to persist open document: {err}"))?;
            }
        }

        tx.execute(
            "DELETE FROM expanded_folders WHERE workspace_id = ?1",
            params![workspace_id],
        )
        .map_err(|err| format!("Failed to clear old expanded_folders: {err}"))?;

        {
            let mut folder_stmt = tx
                .prepare(
                    "INSERT OR IGNORE INTO expanded_folders (workspace_id, folder_path)
                     VALUES (?1, ?2)",
                )
                .map_err(|err| format!("Failed to prepare expanded_folders insert: {err}"))?;

            for folder in &session.expanded_folders {
                folder_stmt
                    .execute(params![workspace_id, folder])
                    .map_err(|err| format!("Failed to persist expanded folder: {err}"))?;
            }
        }

        tx.execute(
            "DELETE FROM pinned_folders WHERE workspace_id = ?1",
            params![workspace_id],
        )
        .map_err(|err| format!("Failed to clear old pinned_folders: {err}"))?;

        {
            let mut pin_stmt = tx
                .prepare(
                    "INSERT OR IGNORE INTO pinned_folders (workspace_id, folder_path, pin_order)
                     VALUES (?1, ?2, ?3)",
                )
                .map_err(|err| format!("Failed to prepare pinned_folders insert: {err}"))?;

            for (order, folder) in session.pinned_folders.iter().enumerate() {
                pin_stmt
                    .execute(params![workspace_id, folder, order as i64])
                    .map_err(|err| format!("Failed to persist pinned folder: {err}"))?;
            }
        }

        tx.execute(
            "DELETE FROM pinned_expanded_folders WHERE workspace_id = ?1",
            params![workspace_id],
        )
        .map_err(|err| format!("Failed to clear old pinned_expanded_folders: {err}"))?;

        {
            let mut pe_stmt = tx
                .prepare(
                    "INSERT OR IGNORE INTO pinned_expanded_folders (workspace_id, view_key, folder_path)
                     VALUES (?1, ?2, ?3)",
                )
                .map_err(|err| format!("Failed to prepare pinned_expanded_folders insert: {err}"))?;

            for (view_key, folders) in &session.pinned_expanded_folders {
                for folder in folders {
                    pe_stmt
                        .execute(params![workspace_id, view_key, folder])
                        .map_err(|err| {
                            format!("Failed to persist pinned expanded folder: {err}")
                        })?;
                }
            }
        }

        tx.commit()
            .map_err(|err| format!("Failed to commit session transaction: {err}"))?;

        Ok(())
    }

    pub fn load_workspace_session(
        &self,
        workspace_root: &str,
    ) -> Result<Option<WorkspaceSessionRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let workspace_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM workspaces WHERE root_path = ?1",
                params![workspace_root],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| format!("Failed to query workspace id: {err}"))?;

        let Some(workspace_id) = workspace_id else {
            return Ok(None);
        };

        let session_meta = conn
            .query_row(
                "SELECT active_document_path, preview_document_path,
                        sidebar_visible, sidebar_width, show_hidden_files,
                        active_explorer_view
                 FROM workspace_sessions
                 WHERE workspace_id = ?1",
                params![workspace_id],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, i64>(2)? != 0,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)? != 0,
                        row.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()
            .map_err(|err| format!("Failed to load workspace session metadata: {err}"))?;

        let Some((
            active_document_path,
            preview_document_path,
            sidebar_visible,
            sidebar_width,
            show_hidden_files,
            active_explorer_view,
        )) = session_meta
        else {
            return Ok(None);
        };

        let mut doc_stmt = conn
            .prepare(
                "SELECT file_path, tab_order, is_preview, cursor_line, cursor_column, scroll_top, scroll_left
                 FROM open_documents
                 WHERE workspace_id = ?1
                 ORDER BY tab_order ASC",
            )
            .map_err(|err| format!("Failed to prepare open_documents query: {err}"))?;

        let doc_rows = doc_stmt
            .query_map(params![workspace_id], |row| {
                Ok(PersistedDocumentRecord {
                    file_path: row.get(0)?,
                    tab_order: row.get(1)?,
                    is_preview: row.get::<_, i64>(2)? != 0,
                    cursor_line: row.get(3)?,
                    cursor_column: row.get(4)?,
                    scroll_top: row.get(5)?,
                    scroll_left: row.get(6)?,
                })
            })
            .map_err(|err| format!("Failed to query open_documents: {err}"))?;

        let mut open_documents = Vec::new();
        for row in doc_rows {
            open_documents.push(row.map_err(|err| format!("Failed to read document row: {err}"))?);
        }

        let mut folder_stmt = conn
            .prepare(
                "SELECT folder_path FROM expanded_folders
                 WHERE workspace_id = ?1
                 ORDER BY folder_path ASC",
            )
            .map_err(|err| format!("Failed to prepare expanded_folders query: {err}"))?;

        let folder_rows = folder_stmt
            .query_map(params![workspace_id], |row| row.get::<_, String>(0))
            .map_err(|err| format!("Failed to query expanded_folders: {err}"))?;

        let mut expanded_folders = Vec::new();
        for row in folder_rows {
            expanded_folders.push(row.map_err(|err| format!("Failed to read folder row: {err}"))?);
        }

        let mut pin_stmt = conn
            .prepare(
                "SELECT folder_path FROM pinned_folders
                 WHERE workspace_id = ?1
                 ORDER BY pin_order ASC",
            )
            .map_err(|err| format!("Failed to prepare pinned_folders query: {err}"))?;

        let pin_rows = pin_stmt
            .query_map(params![workspace_id], |row| row.get::<_, String>(0))
            .map_err(|err| format!("Failed to query pinned_folders: {err}"))?;

        let mut pinned_folders = Vec::new();
        for row in pin_rows {
            pinned_folders.push(row.map_err(|err| format!("Failed to read pinned row: {err}"))?);
        }

        let mut pe_stmt = conn
            .prepare(
                "SELECT view_key, folder_path FROM pinned_expanded_folders
                 WHERE workspace_id = ?1
                 ORDER BY view_key ASC, folder_path ASC",
            )
            .map_err(|err| format!("Failed to prepare pinned_expanded_folders query: {err}"))?;

        let pe_rows = pe_stmt
            .query_map(params![workspace_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|err| format!("Failed to query pinned_expanded_folders: {err}"))?;

        let mut pinned_expanded_folders: HashMap<String, Vec<String>> = HashMap::new();
        for row in pe_rows {
            let (view_key, folder_path) =
                row.map_err(|err| format!("Failed to read pinned expanded row: {err}"))?;
            pinned_expanded_folders
                .entry(view_key)
                .or_default()
                .push(folder_path);
        }

        Ok(Some(WorkspaceSessionRecord {
            workspace_root: workspace_root.to_string(),
            active_document_path,
            preview_document_path,
            sidebar_visible,
            sidebar_width,
            show_hidden_files,
            open_documents,
            expanded_folders,
            pinned_folders,
            active_explorer_view,
            pinned_expanded_folders,
        }))
    }

    pub fn set_preference(&self, key: &str, value: &str) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO app_preferences (key, value, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET
                value = excluded.value,
                updated_at = excluded.updated_at",
            params![key, value, now],
        )
        .map_err(|err| format!("Failed to persist preference '{key}': {err}"))?;
        Ok(())
    }

    pub fn get_preference(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT value FROM app_preferences WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| format!("Failed to query preference '{key}': {err}"))
    }

    pub fn save_panel_layout(
        &self,
        scope_key: &str,
        layout: &PanelLayoutRecord,
    ) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let placement = match layout.placement.as_str() {
            "left" | "right" | "bottom" => layout.placement.as_str(),
            _ => "bottom",
        };
        let active_tab = match layout.active_tab.as_str() {
            "terminal" | "output" | "problems" | "debug-console" => layout.active_tab.as_str(),
            _ => "terminal",
        };
        conn.execute(
            "INSERT INTO panel_layouts (scope_key, placement, size_px, is_open, active_tab, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(scope_key) DO UPDATE SET
               placement = excluded.placement,
               size_px = excluded.size_px,
               is_open = excluded.is_open,
               active_tab = excluded.active_tab,
               updated_at = excluded.updated_at",
            params![
                scope_key,
                placement,
                layout.size_px.clamp(140, 900),
                if layout.is_open { 1i64 } else { 0i64 },
                active_tab,
                now,
            ],
        )
        .map_err(|err| format!("Failed to save panel layout: {err}"))?;
        Ok(())
    }

    pub fn load_panel_layout(&self, scope_key: &str) -> Result<Option<PanelLayoutRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT placement, size_px, is_open, active_tab
             FROM panel_layouts
             WHERE scope_key = ?1",
            params![scope_key],
            |row| {
                Ok(PanelLayoutRecord {
                    placement: row.get(0)?,
                    size_px: row.get(1)?,
                    is_open: row.get::<_, i64>(2)? != 0,
                    active_tab: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed to load panel layout: {err}"))
    }

    pub fn save_terminal_state(
        &self,
        record: &TerminalWorkspacePersistenceRecord,
    ) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        conn.execute_batch("BEGIN IMMEDIATE;")
            .map_err(|err| format!("Failed to begin terminal persistence transaction: {err}"))?;

        let result = (|| -> Result<(), rusqlite::Error> {
            conn.execute(
                "INSERT INTO terminal_workspace_state (scope_key, active_terminal_id, preferred_shell_id, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(scope_key) DO UPDATE SET
                   active_terminal_id = excluded.active_terminal_id,
                   preferred_shell_id = excluded.preferred_shell_id,
                   updated_at = excluded.updated_at",
                params![
                    record.scope_key,
                    record.active_terminal_id,
                    record.preferred_shell_id,
                    now
                ],
            )?;

            conn.execute(
                "DELETE FROM terminal_sessions WHERE scope_key = ?1",
                params![record.scope_key],
            )?;

            for (idx, session) in record.sessions.iter().enumerate() {
                conn.execute(
                    "INSERT INTO terminal_sessions
                        (id, scope_key, tab_order, name, shell_id, shell_executable, cwd, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        session.id,
                        record.scope_key,
                        idx as i64,
                        session.name,
                        session.shell_id,
                        session.shell_executable,
                        session.cwd,
                        session.created_at,
                    ],
                )?;
            }

            Ok(())
        })();

        match result {
            Ok(()) => conn
                .execute_batch("COMMIT;")
                .map_err(|err| format!("Failed to commit terminal persistence transaction: {err}")),
            Err(err) => {
                let _ = conn.execute_batch("ROLLBACK;");
                Err(format!("Failed to persist terminal state: {err}"))
            }
        }
    }

    pub fn load_terminal_state(
        &self,
        scope_key: &str,
    ) -> Result<Option<TerminalWorkspacePersistenceRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;

        let header: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT active_terminal_id, preferred_shell_id
                 FROM terminal_workspace_state
                 WHERE scope_key = ?1",
                params![scope_key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|err| format!("Failed to query terminal workspace state: {err}"))?;

        let mut stmt = conn
            .prepare(
                "SELECT id, tab_order, name, shell_id, shell_executable, cwd, created_at
                 FROM terminal_sessions
                 WHERE scope_key = ?1
                 ORDER BY tab_order ASC",
            )
            .map_err(|err| format!("Failed to prepare terminal sessions query: {err}"))?;

        let rows = stmt
            .query_map(params![scope_key], |row| {
                Ok(PersistedTerminalSessionRecord {
                    id: row.get(0)?,
                    tab_order: row.get(1)?,
                    name: row.get(2)?,
                    shell_id: row.get(3)?,
                    shell_executable: row.get(4)?,
                    cwd: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .map_err(|err| format!("Failed to query terminal sessions: {err}"))?;

        let mut sessions = Vec::new();
        for row in rows {
            sessions.push(row.map_err(|err| format!("Failed to read terminal row: {err}"))?);
        }

        if header.is_none() && sessions.is_empty() {
            return Ok(None);
        }

        let (active_terminal_id, preferred_shell_id) = header.unwrap_or((None, None));
        Ok(Some(TerminalWorkspacePersistenceRecord {
            scope_key: scope_key.to_string(),
            active_terminal_id,
            preferred_shell_id,
            sessions,
        }))
    }

    pub fn save_remote_profile(&self, record: &PersistedRemoteProfileRecord) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO remote_compute_profiles (
                id, provider_id, profile_name, sanitized_endpoint, credential_key,
                remote_working_dir, last_connected_at, last_runtime_summary, last_status, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                provider_id = excluded.provider_id,
                profile_name = excluded.profile_name,
                sanitized_endpoint = excluded.sanitized_endpoint,
                credential_key = excluded.credential_key,
                remote_working_dir = excluded.remote_working_dir,
                last_connected_at = COALESCE(excluded.last_connected_at, remote_compute_profiles.last_connected_at),
                last_runtime_summary = COALESCE(excluded.last_runtime_summary, remote_compute_profiles.last_runtime_summary),
                last_status = excluded.last_status,
                updated_at = excluded.updated_at",
            params![
                record.id,
                record.provider_id,
                record.profile_name,
                record.sanitized_endpoint,
                record.credential_key,
                record.remote_working_dir,
                record.last_connected_at,
                record.last_runtime_summary,
                record.last_status,
                now,
            ],
        )
        .map_err(|err| format!("Failed to save remote compute profile: {err}"))?;
        Ok(())
    }

    pub fn list_remote_profiles(&self) -> Result<Vec<PersistedRemoteProfileRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, provider_id, profile_name, sanitized_endpoint, credential_key,
                        remote_working_dir, last_connected_at, last_runtime_summary, last_status
                 FROM remote_compute_profiles
                 ORDER BY updated_at DESC",
            )
            .map_err(|err| format!("Failed to prepare remote profile query: {err}"))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(PersistedRemoteProfileRecord {
                    id: row.get(0)?,
                    provider_id: row.get(1)?,
                    profile_name: row.get(2)?,
                    sanitized_endpoint: row.get(3)?,
                    credential_key: row.get(4)?,
                    remote_working_dir: row.get(5)?,
                    last_connected_at: row.get(6)?,
                    last_runtime_summary: row.get(7)?,
                    last_status: row.get(8)?,
                })
            })
            .map_err(|err| format!("Failed to query remote profiles: {err}"))?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| format!("Failed to read remote profile: {err}"))?);
        }
        Ok(out)
    }

    pub fn delete_remote_profile(&self, profile_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM remote_compute_profiles WHERE id = ?1",
            params![profile_id],
        )
        .map_err(|err| format!("Failed to delete remote profile: {err}"))?;
        Ok(())
    }

    pub fn save_remote_sync_config(
        &self,
        record: &PersistedRemoteSyncConfigRecord,
    ) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO remote_sync_configs (
                scope_key, profile_id, remote_working_dir, selected_paths_json,
                exclusions_json, max_file_size_mb, auto_sync_notebook, paused,
                last_synced_at, synced_manifest_json, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(scope_key) DO UPDATE SET
                profile_id = excluded.profile_id,
                remote_working_dir = excluded.remote_working_dir,
                selected_paths_json = excluded.selected_paths_json,
                exclusions_json = excluded.exclusions_json,
                max_file_size_mb = excluded.max_file_size_mb,
                auto_sync_notebook = excluded.auto_sync_notebook,
                paused = excluded.paused,
                last_synced_at = excluded.last_synced_at,
                synced_manifest_json = excluded.synced_manifest_json,
                updated_at = excluded.updated_at",
            params![
                record.scope_key,
                record.profile_id,
                record.remote_working_dir,
                record.selected_paths_json,
                record.exclusions_json,
                record.max_file_size_mb.clamp(1, 2048),
                if record.auto_sync_notebook {
                    1i64
                } else {
                    0i64
                },
                if record.paused { 1i64 } else { 0i64 },
                record.last_synced_at,
                record.synced_manifest_json,
                now,
            ],
        )
        .map_err(|err| format!("Failed to save remote sync config: {err}"))?;
        Ok(())
    }

    pub fn load_remote_sync_config(
        &self,
        scope_key: &str,
    ) -> Result<Option<PersistedRemoteSyncConfigRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT scope_key, profile_id, remote_working_dir, selected_paths_json,
                    exclusions_json, max_file_size_mb, auto_sync_notebook, paused,
                    last_synced_at, synced_manifest_json
             FROM remote_sync_configs WHERE scope_key = ?1",
            params![scope_key],
            |row| {
                let auto_sync: i64 = row.get(6)?;
                let paused: i64 = row.get(7)?;
                Ok(PersistedRemoteSyncConfigRecord {
                    scope_key: row.get(0)?,
                    profile_id: row.get(1)?,
                    remote_working_dir: row.get(2)?,
                    selected_paths_json: row.get(3)?,
                    exclusions_json: row.get(4)?,
                    max_file_size_mb: row.get(5)?,
                    auto_sync_notebook: auto_sync != 0,
                    paused: paused != 0,
                    last_synced_at: row.get(8)?,
                    synced_manifest_json: row.get(9)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed to load remote sync config: {err}"))
    }

    pub fn save_notebook_binding(
        &self,
        record: &PersistedNotebookBindingRecord,
    ) -> Result<(), String> {
        let now = unix_timestamp_secs();
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO remote_notebook_bindings (
                notebook_key, runtime_mode, profile_id, remote_kernel_id, remote_kernel_name, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(notebook_key) DO UPDATE SET
                runtime_mode = excluded.runtime_mode,
                profile_id = excluded.profile_id,
                remote_kernel_id = excluded.remote_kernel_id,
                remote_kernel_name = excluded.remote_kernel_name,
                updated_at = excluded.updated_at",
            params![
                record.notebook_key,
                record.runtime_mode,
                record.profile_id,
                record.remote_kernel_id,
                record.remote_kernel_name,
                now,
            ],
        )
        .map_err(|err| format!("Failed to save notebook binding: {err}"))?;
        Ok(())
    }

    pub fn load_notebook_binding(
        &self,
        notebook_key: &str,
    ) -> Result<Option<PersistedNotebookBindingRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT notebook_key, runtime_mode, profile_id, remote_kernel_id, remote_kernel_name
             FROM remote_notebook_bindings WHERE notebook_key = ?1",
            params![notebook_key],
            |row| {
                Ok(PersistedNotebookBindingRecord {
                    notebook_key: row.get(0)?,
                    runtime_mode: row.get(1)?,
                    profile_id: row.get(2)?,
                    remote_kernel_id: row.get(3)?,
                    remote_kernel_name: row.get(4)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed to load notebook binding: {err}"))
    }

    pub fn list_trusted_roots(&self) -> Result<Vec<PersistedTrustedRootRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, root_path, label, remote_subdir, added_at
                 FROM trusted_local_roots
                 ORDER BY added_at ASC, root_path ASC",
            )
            .map_err(|err| format!("Failed preparing trusted roots query: {err}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(PersistedTrustedRootRecord {
                    id: row.get(0)?,
                    root_path: row.get(1)?,
                    label: row.get(2)?,
                    remote_subdir: row.get(3)?,
                    added_at: row.get(4)?,
                })
            })
            .map_err(|err| format!("Failed querying trusted roots: {err}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|err| format!("Failed reading trusted root row: {err}"))?);
        }
        Ok(out)
    }

    pub fn save_trusted_root(&self, record: &PersistedTrustedRootRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO trusted_local_roots (id, root_path, label, remote_subdir, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(root_path) DO UPDATE SET
                label = excluded.label,
                remote_subdir = excluded.remote_subdir",
            params![
                record.id,
                record.root_path,
                record.label,
                record.remote_subdir,
                record.added_at,
            ],
        )
        .map_err(|err| format!("Failed saving trusted root: {err}"))?;
        Ok(())
    }

    pub fn remove_trusted_root(&self, root_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM trusted_local_roots WHERE id = ?1",
            params![root_id],
        )
        .map_err(|err| format!("Failed removing trusted root: {err}"))?;
        Ok(())
    }

    pub fn save_remote_path_mapping(
        &self,
        record: &PersistedPathMappingRecord,
    ) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO remote_path_mappings (
                profile_id, scope_key, local_path, remote_path, kind, sha256, size_bytes, last_synced_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(profile_id, scope_key, local_path) DO UPDATE SET
                remote_path = excluded.remote_path,
                kind = excluded.kind,
                sha256 = excluded.sha256,
                size_bytes = excluded.size_bytes,
                last_synced_at = excluded.last_synced_at",
            params![
                record.profile_id,
                record.scope_key,
                record.local_path,
                record.remote_path,
                record.kind,
                record.sha256,
                record.size_bytes,
                record.last_synced_at,
            ],
        )
        .map_err(|err| format!("Failed saving remote path mapping: {err}"))?;
        Ok(())
    }

    pub fn list_remote_path_mappings(
        &self,
        profile_id: &str,
        scope_key: &str,
    ) -> Result<Vec<PersistedPathMappingRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT profile_id, scope_key, local_path, remote_path, kind, sha256, size_bytes, last_synced_at
                 FROM remote_path_mappings
                 WHERE profile_id = ?1 AND scope_key = ?2
                 ORDER BY local_path ASC",
            )
            .map_err(|err| format!("Failed preparing path mappings query: {err}"))?;
        let rows = stmt
            .query_map(params![profile_id, scope_key], |row| {
                Ok(PersistedPathMappingRecord {
                    profile_id: row.get(0)?,
                    scope_key: row.get(1)?,
                    local_path: row.get(2)?,
                    remote_path: row.get(3)?,
                    kind: row.get(4)?,
                    sha256: row.get(5)?,
                    size_bytes: row.get(6)?,
                    last_synced_at: row.get(7)?,
                })
            })
            .map_err(|err| format!("Failed querying path mappings: {err}"))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|err| format!("Failed reading path mapping row: {err}"))?);
        }
        Ok(out)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn load_remote_path_mapping(
        &self,
        profile_id: &str,
        scope_key: &str,
        local_path: &str,
    ) -> Result<Option<PersistedPathMappingRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT profile_id, scope_key, local_path, remote_path, kind, sha256, size_bytes, last_synced_at
             FROM remote_path_mappings
             WHERE profile_id = ?1 AND scope_key = ?2 AND local_path = ?3",
            params![profile_id, scope_key, local_path],
            |row| {
                Ok(PersistedPathMappingRecord {
                    profile_id: row.get(0)?,
                    scope_key: row.get(1)?,
                    local_path: row.get(2)?,
                    remote_path: row.get(3)?,
                    kind: row.get(4)?,
                    sha256: row.get(5)?,
                    size_bytes: row.get(6)?,
                    last_synced_at: row.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed loading remote path mapping: {err}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_db_path(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        std::env::temp_dir()
            .join(format!("sutra-db-test-{label}-{nanos}"))
            .join("sutra.db")
    }

    #[test]
    fn initializes_migrates_and_recovers_corrupt_database() {
        let db_path = temp_db_path("corrupt-recover");
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).expect("create temp db parent");
        }
        fs::write(&db_path, b"not a valid sqlite file!").expect("write corrupt header");

        let db = DatabaseState::open(&db_path).expect("should recover corrupt db");
        db.set_preference("theme", "light")
            .expect("set preference on recovered db");
        assert_eq!(
            db.get_preference("theme").expect("get preference"),
            Some("light".to_string())
        );

        if let Some(parent) = db_path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn persists_workspaces_and_sessions() {
        let db = DatabaseState::open_in_memory().expect("in-memory db");
        db.record_workspace_open("/projects/alpha", "alpha")
            .expect("record alpha");
        assert_eq!(
            db.get_last_workspace_path().expect("last ws"),
            Some("/projects/alpha".to_string())
        );

        let session = WorkspaceSessionRecord {
            workspace_root: "/projects/alpha".to_string(),
            active_document_path: Some("/projects/alpha/src/main.rs".to_string()),
            preview_document_path: Some("/projects/alpha/README.md".to_string()),
            sidebar_visible: true,
            sidebar_width: 280,
            show_hidden_files: false,
            open_documents: vec![
                PersistedDocumentRecord {
                    file_path: "/projects/alpha/src/main.rs".to_string(),
                    tab_order: 0,
                    is_preview: false,
                    cursor_line: 14,
                    cursor_column: 5,
                    scroll_top: 120.5,
                    scroll_left: 0.0,
                },
                PersistedDocumentRecord {
                    file_path: "/projects/alpha/README.md".to_string(),
                    tab_order: 1,
                    is_preview: true,
                    cursor_line: 1,
                    cursor_column: 1,
                    scroll_top: 0.0,
                    scroll_left: 0.0,
                },
            ],
            expanded_folders: vec!["/projects/alpha/src".to_string()],
            pinned_folders: vec![
                "/projects/alpha/frontend".to_string(),
                "/projects/alpha/backend".to_string(),
            ],
            active_explorer_view: Some("/projects/alpha/backend".to_string()),
            pinned_expanded_folders: HashMap::from([(
                "/projects/alpha/backend".to_string(),
                vec!["/projects/alpha/backend/api".to_string()],
            )]),
        };

        db.save_workspace_session(&session).expect("save session");
        let loaded = db
            .load_workspace_session("/projects/alpha")
            .expect("load session")
            .expect("session exists");

        assert_eq!(loaded, session);
        let recents = db.list_recent_workspaces(10).expect("recents");
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].name, "alpha");

        db.clear_last_workspace_path().expect("clear last");
        assert_eq!(db.get_last_workspace_path().expect("last cleared"), None);
    }

    #[test]
    fn persists_panel_layout_and_terminal_sessions_across_migrations() {
        let db = DatabaseState::open_in_memory().expect("in-memory db");

        let panel = PanelLayoutRecord {
            placement: "right".to_string(),
            size_px: 340,
            is_open: true,
            active_tab: "output".to_string(),
        };
        db.save_panel_layout("__global__", &panel)
            .expect("save panel layout");
        let loaded_panel = db
            .load_panel_layout("__global__")
            .expect("load panel layout")
            .expect("panel layout exists");
        assert_eq!(loaded_panel, panel);

        let term_state = TerminalWorkspacePersistenceRecord {
            scope_key: "/projects/alpha".to_string(),
            active_terminal_id: Some("term-2".to_string()),
            preferred_shell_id: Some("pwsh".to_string()),
            sessions: vec![
                PersistedTerminalSessionRecord {
                    id: "term-1".to_string(),
                    tab_order: 0,
                    name: "Build".to_string(),
                    shell_id: "pwsh".to_string(),
                    shell_executable: "pwsh.exe".to_string(),
                    cwd: "/projects/alpha".to_string(),
                    created_at: 1700000000,
                },
                PersistedTerminalSessionRecord {
                    id: "term-2".to_string(),
                    tab_order: 1,
                    name: "Git".to_string(),
                    shell_id: "git-bash".to_string(),
                    shell_executable: "bash.exe".to_string(),
                    cwd: "/projects/alpha/src".to_string(),
                    created_at: 1700000010,
                },
            ],
        };
        db.save_terminal_state(&term_state)
            .expect("save terminal state");
        let loaded_term = db
            .load_terminal_state("/projects/alpha")
            .expect("load terminal state")
            .expect("terminal state exists");
        assert_eq!(loaded_term, term_state);
    }

    #[test]
    fn persists_remote_profiles_sync_configs_and_bindings_without_secrets() {
        let db = DatabaseState::open_in_memory().expect("in-memory db");

        let profile = PersistedRemoteProfileRecord {
            id: "kaggle:default".to_string(),
            provider_id: "kaggle".to_string(),
            profile_name: "Kaggle GPU T4".to_string(),
            sanitized_endpoint: "https://kkb-production.jupyter-proxy.kaggle.net/k/12345/***/proxy"
                .to_string(),
            credential_key: "sutra.remote.kaggle:default".to_string(),
            remote_working_dir: "sutra-project".to_string(),
            last_connected_at: Some(1765000000),
            last_runtime_summary: Some("Python 3.10 · Tesla T4".to_string()),
            last_status: "disconnected".to_string(),
        };
        db.save_remote_profile(&profile)
            .expect("save remote profile");
        let list = db.list_remote_profiles().expect("list profiles");
        assert_eq!(list, vec![profile]);

        let sync_cfg = PersistedRemoteSyncConfigRecord {
            scope_key: "/projects/alpha".to_string(),
            profile_id: "kaggle:default".to_string(),
            remote_working_dir: "sutra-project".to_string(),
            selected_paths_json: "[\"src\",\"train.py\"]".to_string(),
            exclusions_json: "[\".git\",\".env\"]".to_string(),
            max_file_size_mb: 100,
            auto_sync_notebook: true,
            paused: false,
            last_synced_at: Some(1765000100),
            synced_manifest_json: "{}".to_string(),
        };
        db.save_remote_sync_config(&sync_cfg)
            .expect("save sync config");
        assert_eq!(
            db.load_remote_sync_config("/projects/alpha")
                .expect("load sync config"),
            Some(sync_cfg)
        );

        let binding = PersistedNotebookBindingRecord {
            notebook_key: "/projects/alpha/train.ipynb".to_string(),
            runtime_mode: "remote".to_string(),
            profile_id: Some("kaggle:default".to_string()),
            remote_kernel_id: Some("kernel-abc".to_string()),
            remote_kernel_name: Some("python3".to_string()),
        };
        db.save_notebook_binding(&binding).expect("save binding");
        assert_eq!(
            db.load_notebook_binding("/projects/alpha/train.ipynb")
                .expect("load binding"),
            Some(binding)
        );

        db.delete_remote_profile("kaggle:default")
            .expect("delete profile");
        assert!(db
            .list_remote_profiles()
            .expect("list after delete")
            .is_empty());

        let trusted = PersistedTrustedRootRecord {
            id: "root-1".to_string(),
            root_path: "C:\\Users\\MaharshiJB\\RDD".to_string(),
            label: "RDD".to_string(),
            remote_subdir: "RDD".to_string(),
            added_at: 1765000200,
        };
        db.save_trusted_root(&trusted).expect("save trusted root");
        assert_eq!(db.list_trusted_roots().expect("list roots"), vec![trusted]);

        let mapping = PersistedPathMappingRecord {
            profile_id: "kaggle:default".to_string(),
            scope_key: "C:\\Users\\MaharshiJB\\RDD".to_string(),
            local_path: "C:\\Users\\MaharshiJB\\RDD\\models\\pothole.pt".to_string(),
            remote_path: "/kaggle/working/sutra-project/RDD/models/pothole.pt".to_string(),
            kind: "file".to_string(),
            sha256: "deadbeef".to_string(),
            size_bytes: 1024,
            last_synced_at: 1765000300,
        };
        db.save_remote_path_mapping(&mapping).expect("save mapping");
        assert_eq!(
            db.load_remote_path_mapping(
                "kaggle:default",
                "C:\\Users\\MaharshiJB\\RDD",
                "C:\\Users\\MaharshiJB\\RDD\\models\\pothole.pt"
            )
            .expect("load mapping"),
            Some(mapping.clone())
        );
        assert_eq!(
            db.list_remote_path_mappings("kaggle:default", "C:\\Users\\MaharshiJB\\RDD")
                .expect("list mappings"),
            vec![mapping]
        );
        db.remove_trusted_root("root-1").expect("remove root");
        assert!(db
            .list_trusted_roots()
            .expect("list after remove")
            .is_empty());
    }
}

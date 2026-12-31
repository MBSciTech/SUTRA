use rusqlite::Connection;

pub const CURRENT_SCHEMA_VERSION: i64 = 6;

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS workspaces (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    root_path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    last_opened_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_workspaces_last_opened
    ON workspaces (last_opened_at DESC);

CREATE TABLE IF NOT EXISTS workspace_sessions (
    workspace_id INTEGER PRIMARY KEY,
    active_document_path TEXT,
    preview_document_path TEXT,
    sidebar_visible INTEGER NOT NULL DEFAULT 1,
    sidebar_width INTEGER NOT NULL DEFAULT 260,
    show_hidden_files INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS open_documents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL,
    file_path TEXT NOT NULL,
    tab_order INTEGER NOT NULL,
    is_preview INTEGER NOT NULL DEFAULT 0,
    cursor_line INTEGER NOT NULL DEFAULT 1,
    cursor_column INTEGER NOT NULL DEFAULT 1,
    scroll_top REAL NOT NULL DEFAULT 0,
    scroll_left REAL NOT NULL DEFAULT 0,
    UNIQUE (workspace_id, file_path),
    FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_open_documents_order
    ON open_documents (workspace_id, tab_order ASC);

CREATE TABLE IF NOT EXISTS expanded_folders (
    workspace_id INTEGER NOT NULL,
    folder_path TEXT NOT NULL,
    PRIMARY KEY (workspace_id, folder_path),
    FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS app_preferences (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
"#;

const MIGRATION_V2: &str = r#"
CREATE TABLE IF NOT EXISTS panel_layouts (
    scope_key TEXT PRIMARY KEY,
    placement TEXT NOT NULL DEFAULT 'bottom',
    size_px INTEGER NOT NULL DEFAULT 260,
    is_open INTEGER NOT NULL DEFAULT 0,
    active_tab TEXT NOT NULL DEFAULT 'terminal',
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS terminal_workspace_state (
    scope_key TEXT PRIMARY KEY,
    active_terminal_id TEXT,
    preferred_shell_id TEXT,
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS terminal_sessions (
    id TEXT PRIMARY KEY,
    scope_key TEXT NOT NULL,
    tab_order INTEGER NOT NULL,
    name TEXT NOT NULL,
    shell_id TEXT NOT NULL,
    shell_executable TEXT NOT NULL,
    cwd TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_terminal_sessions_scope_order
    ON terminal_sessions (scope_key, tab_order ASC);
"#;

const MIGRATION_V3: &str = r#"
ALTER TABLE workspace_sessions ADD COLUMN active_explorer_view TEXT;

CREATE TABLE IF NOT EXISTS pinned_folders (
    workspace_id INTEGER NOT NULL,
    folder_path TEXT NOT NULL,
    pin_order INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, folder_path),
    FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_pinned_folders_order
    ON pinned_folders (workspace_id, pin_order ASC);

CREATE TABLE IF NOT EXISTS pinned_expanded_folders (
    workspace_id INTEGER NOT NULL,
    view_key TEXT NOT NULL,
    folder_path TEXT NOT NULL,
    PRIMARY KEY (workspace_id, view_key, folder_path),
    FOREIGN KEY (workspace_id) REFERENCES workspaces(id) ON DELETE CASCADE
);
"#;

const MIGRATION_V4: &str = r#"
CREATE TABLE IF NOT EXISTS remote_compute_profiles (
    id TEXT PRIMARY KEY,
    provider_id TEXT NOT NULL,
    profile_name TEXT NOT NULL,
    sanitized_endpoint TEXT NOT NULL,
    credential_key TEXT NOT NULL,
    remote_working_dir TEXT NOT NULL,
    last_connected_at INTEGER,
    last_runtime_summary TEXT,
    last_status TEXT NOT NULL DEFAULT 'disconnected',
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_sync_configs (
    scope_key TEXT PRIMARY KEY,
    profile_id TEXT NOT NULL,
    remote_working_dir TEXT NOT NULL,
    selected_paths_json TEXT NOT NULL,
    exclusions_json TEXT NOT NULL,
    max_file_size_mb INTEGER NOT NULL DEFAULT 100,
    auto_sync_notebook INTEGER NOT NULL DEFAULT 1,
    paused INTEGER NOT NULL DEFAULT 0,
    last_synced_at INTEGER,
    synced_manifest_json TEXT NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_notebook_bindings (
    notebook_key TEXT PRIMARY KEY,
    runtime_mode TEXT NOT NULL,
    profile_id TEXT,
    remote_kernel_id TEXT,
    remote_kernel_name TEXT,
    updated_at INTEGER NOT NULL
);
"#;

const MIGRATION_V5: &str = r#"
CREATE TABLE IF NOT EXISTS trusted_local_roots (
    id TEXT PRIMARY KEY,
    root_path TEXT NOT NULL UNIQUE,
    label TEXT NOT NULL,
    remote_subdir TEXT NOT NULL,
    added_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS remote_path_mappings (
    profile_id TEXT NOT NULL,
    scope_key TEXT NOT NULL,
    local_path TEXT NOT NULL,
    remote_path TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'file',
    sha256 TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    last_synced_at INTEGER NOT NULL,
    PRIMARY KEY (profile_id, scope_key, local_path)
);

CREATE INDEX IF NOT EXISTS idx_remote_path_mappings_remote
    ON remote_path_mappings (profile_id, remote_path);
"#;

const MIGRATION_V6: &str = r#"
CREATE TABLE IF NOT EXISTS ai_conversations (
    id TEXT PRIMARY KEY,
    workspace_scope TEXT NOT NULL,
    title TEXT NOT NULL,
    model TEXT NOT NULL,
    thinking_level TEXT NOT NULL DEFAULT 'medium',
    last_interaction_id TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_conversations_scope_updated
    ON ai_conversations (workspace_scope, updated_at DESC);

CREATE TABLE IF NOT EXISTS ai_messages (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    thinking_summary TEXT,
    interaction_id TEXT,
    attachments_json TEXT NOT NULL DEFAULT '[]',
    status TEXT NOT NULL DEFAULT 'completed',
    created_at INTEGER NOT NULL,
    FOREIGN KEY (conversation_id) REFERENCES ai_conversations(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ai_messages_conv_created
    ON ai_messages (conversation_id, created_at ASC);

CREATE TABLE IF NOT EXISTS ai_tasks (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    goal TEXT NOT NULL,
    status TEXT NOT NULL,
    plan_title TEXT,
    error_message TEXT,
    tool_call_count INTEGER NOT NULL DEFAULT 0,
    started_at INTEGER NOT NULL,
    completed_at INTEGER,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY (conversation_id) REFERENCES ai_conversations(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ai_tasks_conv_started
    ON ai_tasks (conversation_id, started_at DESC);

CREATE TABLE IF NOT EXISTS ai_task_steps (
    task_id TEXT NOT NULL,
    step_index INTEGER NOT NULL,
    title TEXT NOT NULL,
    status TEXT NOT NULL,
    details TEXT,
    PRIMARY KEY (task_id, step_index),
    FOREIGN KEY (task_id) REFERENCES ai_tasks(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ai_tool_calls (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    arguments_json TEXT NOT NULL,
    permission_status TEXT NOT NULL,
    execution_status TEXT NOT NULL,
    result_summary TEXT,
    result_json TEXT,
    error_message TEXT,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    started_at INTEGER NOT NULL,
    completed_at INTEGER,
    FOREIGN KEY (task_id) REFERENCES ai_tasks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ai_tool_calls_task
    ON ai_tool_calls (task_id, started_at ASC);

CREATE TABLE IF NOT EXISTS ai_approval_requests (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    tool_call_id TEXT NOT NULL,
    operation_kind TEXT NOT NULL,
    target_resource TEXT NOT NULL,
    reason TEXT NOT NULL,
    impact TEXT NOT NULL,
    reversible INTEGER NOT NULL DEFAULT 1,
    preview_json TEXT NOT NULL DEFAULT '{}',
    decision TEXT NOT NULL DEFAULT 'pending',
    remember_scope TEXT,
    created_at INTEGER NOT NULL,
    decided_at INTEGER,
    FOREIGN KEY (task_id) REFERENCES ai_tasks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ai_approvals_task
    ON ai_approval_requests (task_id, created_at DESC);

CREATE TABLE IF NOT EXISTS ai_permission_rules (
    id TEXT PRIMARY KEY,
    workspace_scope TEXT NOT NULL,
    category TEXT NOT NULL,
    target_pattern TEXT NOT NULL,
    decision TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_ai_perm_scope
    ON ai_permission_rules (workspace_scope, category);

CREATE TABLE IF NOT EXISTS ai_workspace_roots (
    id TEXT PRIMARY KEY,
    workspace_scope TEXT NOT NULL,
    root_path TEXT NOT NULL,
    can_read INTEGER NOT NULL DEFAULT 1,
    can_write INTEGER NOT NULL DEFAULT 0,
    added_at INTEGER NOT NULL,
    UNIQUE (workspace_scope, root_path)
);

CREATE TABLE IF NOT EXISTS ai_change_journal (
    id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    file_path TEXT NOT NULL,
    operation TEXT NOT NULL,
    before_content TEXT,
    after_content TEXT,
    before_sha256 TEXT,
    after_sha256 TEXT,
    diff_text TEXT NOT NULL DEFAULT '',
    added_lines INTEGER NOT NULL DEFAULT 0,
    removed_lines INTEGER NOT NULL DEFAULT 0,
    reverted INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (task_id) REFERENCES ai_tasks(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ai_journal_task
    ON ai_change_journal (task_id, created_at ASC);

CREATE TABLE IF NOT EXISTS ai_usage_records (
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL,
    task_id TEXT NOT NULL,
    interaction_id TEXT,
    model TEXT NOT NULL,
    thinking_level TEXT NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cached_tokens INTEGER NOT NULL DEFAULT 0,
    thought_tokens INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    FOREIGN KEY (conversation_id) REFERENCES ai_conversations(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_ai_usage_conv
    ON ai_usage_records (conversation_id, created_at DESC);
"#;

fn apply_versioned_migration(conn: &Connection, version: i64, sql: &str) -> Result<(), String> {
    conn.execute_batch("BEGIN IMMEDIATE;")
        .map_err(|err| format!("Failed to begin migration v{version}: {err}"))?;

    if let Err(err) = (|| -> Result<(), rusqlite::Error> {
        conn.execute_batch(sql)?;
        conn.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, strftime('%s', 'now'))",
            [version],
        )?;
        Ok(())
    })() {
        let _ = conn.execute_batch("ROLLBACK;");
        return Err(format!(
            "Failed to apply SQLite migration v{version}: {err}"
        ));
    }

    conn.execute_batch("COMMIT;")
        .map_err(|err| format!("Failed to commit migration v{version}: {err}"))?;
    Ok(())
}

/// Applies pending SQLite schema migrations idempotently inside transactions.
pub fn run_migrations(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )
    .map_err(|err| format!("Failed to initialize schema_migrations table: {err}"))?;

    let current_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .map_err(|err| format!("Failed to read schema version: {err}"))?;

    if current_version < 1 {
        apply_versioned_migration(conn, 1, MIGRATION_V1)?;
    }
    if current_version < 2 {
        apply_versioned_migration(conn, 2, MIGRATION_V2)?;
    }
    if current_version < 3 {
        apply_versioned_migration(conn, 3, MIGRATION_V3)?;
    }
    if current_version < 4 {
        apply_versioned_migration(conn, 4, MIGRATION_V4)?;
    }
    if current_version < 5 {
        apply_versioned_migration(conn, 5, MIGRATION_V5)?;
    }
    if current_version < CURRENT_SCHEMA_VERSION {
        apply_versioned_migration(conn, 6, MIGRATION_V6)?;
    }

    Ok(())
}

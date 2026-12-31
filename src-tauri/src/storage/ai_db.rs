use crate::storage::db::DatabaseState;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiConversationRecord {
    pub id: String,
    pub workspace_scope: String,
    pub title: String,
    pub model: String,
    pub thinking_level: String,
    pub last_interaction_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiMessageRecord {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub thinking_summary: Option<String>,
    pub interaction_id: Option<String>,
    pub attachments_json: String,
    pub status: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiTaskRecord {
    pub id: String,
    pub conversation_id: String,
    pub goal: String,
    pub status: String,
    pub plan_title: Option<String>,
    pub error_message: Option<String>,
    pub tool_call_count: i64,
    pub started_at: i64,
    pub completed_at: Option<i64>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiTaskStepRecord {
    pub task_id: String,
    pub step_index: i64,
    pub title: String,
    pub status: String,
    pub details: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiToolCallRecord {
    pub id: String,
    pub task_id: String,
    pub conversation_id: String,
    pub tool_name: String,
    pub arguments_json: String,
    pub permission_status: String,
    pub execution_status: String,
    pub result_summary: Option<String>,
    pub result_json: Option<String>,
    pub error_message: Option<String>,
    pub duration_ms: i64,
    pub started_at: i64,
    pub completed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiApprovalRecord {
    pub id: String,
    pub task_id: String,
    pub tool_call_id: String,
    pub operation_kind: String,
    pub target_resource: String,
    pub reason: String,
    pub impact: String,
    pub reversible: bool,
    pub preview_json: String,
    pub decision: String,
    pub remember_scope: Option<String>,
    pub created_at: i64,
    pub decided_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiPermissionRuleRecord {
    pub id: String,
    pub workspace_scope: String,
    pub category: String,
    pub target_pattern: String,
    pub decision: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiWorkspaceRootRecord {
    pub id: String,
    pub workspace_scope: String,
    pub root_path: String,
    pub can_read: bool,
    pub can_write: bool,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiChangeJournalRecord {
    pub id: String,
    pub task_id: String,
    pub conversation_id: String,
    pub file_path: String,
    pub operation: String,
    pub before_content: Option<String>,
    pub after_content: Option<String>,
    pub before_sha256: Option<String>,
    pub after_sha256: Option<String>,
    pub diff_text: String,
    pub added_lines: i64,
    pub removed_lines: i64,
    pub reverted: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiUsageRecord {
    pub id: String,
    pub conversation_id: String,
    pub task_id: String,
    pub interaction_id: Option<String>,
    pub model: String,
    pub thinking_level: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cached_tokens: i64,
    pub thought_tokens: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AiUsageSummary {
    pub total_requests: i64,
    pub total_input_tokens: i64,
    pub total_output_tokens: i64,
    pub total_cached_tokens: i64,
    pub total_thought_tokens: i64,
}

impl DatabaseState {
    pub fn upsert_ai_conversation(&self, rec: &AiConversationRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_conversations (
                id, workspace_scope, title, model, thinking_level, last_interaction_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                model = excluded.model,
                thinking_level = excluded.thinking_level,
                last_interaction_id = excluded.last_interaction_id,
                updated_at = excluded.updated_at",
            params![
                rec.id,
                rec.workspace_scope,
                rec.title,
                rec.model,
                rec.thinking_level,
                rec.last_interaction_id,
                rec.created_at,
                rec.updated_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI conversation: {err}"))?;
        Ok(())
    }

    pub fn list_ai_conversations(
        &self,
        workspace_scope: &str,
        search_query: Option<&str>,
    ) -> Result<Vec<AiConversationRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let pattern = search_query
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(|q| format!("%{}%", q.to_ascii_lowercase()));

        let mut stmt = if pattern.is_some() {
            conn.prepare(
                "SELECT id, workspace_scope, title, model, thinking_level, last_interaction_id, created_at, updated_at
                 FROM ai_conversations
                 WHERE workspace_scope = ?1 AND lower(title) LIKE ?2
                 ORDER BY updated_at DESC",
            )
        } else {
            conn.prepare(
                "SELECT id, workspace_scope, title, model, thinking_level, last_interaction_id, created_at, updated_at
                 FROM ai_conversations
                 WHERE workspace_scope = ?1
                 ORDER BY updated_at DESC",
            )
        }
        .map_err(|err| format!("Failed preparing AI conversations query: {err}"))?;

        let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<AiConversationRecord> {
            Ok(AiConversationRecord {
                id: row.get(0)?,
                workspace_scope: row.get(1)?,
                title: row.get(2)?,
                model: row.get(3)?,
                thinking_level: row.get(4)?,
                last_interaction_id: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        };

        let mut out = Vec::new();
        if let Some(pat) = pattern {
            let rows = stmt
                .query_map(params![workspace_scope, pat], map_row)
                .map_err(|err| format!("Failed querying AI conversations: {err}"))?;
            for r in rows {
                out.push(r.map_err(|err| format!("Failed reading AI conversation: {err}"))?);
            }
        } else {
            let rows = stmt
                .query_map(params![workspace_scope], map_row)
                .map_err(|err| format!("Failed querying AI conversations: {err}"))?;
            for r in rows {
                out.push(r.map_err(|err| format!("Failed reading AI conversation: {err}"))?);
            }
        }
        Ok(out)
    }

    pub fn load_ai_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<Option<AiConversationRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT id, workspace_scope, title, model, thinking_level, last_interaction_id, created_at, updated_at
             FROM ai_conversations WHERE id = ?1",
            params![conversation_id],
            |row| {
                Ok(AiConversationRecord {
                    id: row.get(0)?,
                    workspace_scope: row.get(1)?,
                    title: row.get(2)?,
                    model: row.get(3)?,
                    thinking_level: row.get(4)?,
                    last_interaction_id: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed loading AI conversation: {err}"))
    }

    pub fn delete_ai_conversation(&self, conversation_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM ai_conversations WHERE id = ?1",
            params![conversation_id],
        )
        .map_err(|err| format!("Failed deleting AI conversation: {err}"))?;
        Ok(())
    }

    pub fn upsert_ai_message(&self, msg: &AiMessageRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_messages (
                id, conversation_id, role, content, thinking_summary, interaction_id, attachments_json, status, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(id) DO UPDATE SET
                content = excluded.content,
                thinking_summary = excluded.thinking_summary,
                interaction_id = excluded.interaction_id,
                attachments_json = excluded.attachments_json,
                status = excluded.status",
            params![
                msg.id,
                msg.conversation_id,
                msg.role,
                msg.content,
                msg.thinking_summary,
                msg.interaction_id,
                msg.attachments_json,
                msg.status,
                msg.created_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI message: {err}"))?;
        Ok(())
    }

    pub fn list_ai_messages(&self, conversation_id: &str) -> Result<Vec<AiMessageRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, conversation_id, role, content, thinking_summary, interaction_id, attachments_json, status, created_at
                 FROM ai_messages WHERE conversation_id = ?1 ORDER BY created_at ASC",
            )
            .map_err(|err| format!("Failed preparing AI messages query: {err}"))?;
        let rows = stmt
            .query_map(params![conversation_id], |row| {
                Ok(AiMessageRecord {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    role: row.get(2)?,
                    content: row.get(3)?,
                    thinking_summary: row.get(4)?,
                    interaction_id: row.get(5)?,
                    attachments_json: row.get(6)?,
                    status: row.get(7)?,
                    created_at: row.get(8)?,
                })
            })
            .map_err(|err| format!("Failed querying AI messages: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI message: {err}"))?);
        }
        Ok(out)
    }

    pub fn upsert_ai_task(&self, task: &AiTaskRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_tasks (
                id, conversation_id, goal, status, plan_title, error_message, tool_call_count, started_at, completed_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
                status = excluded.status,
                plan_title = excluded.plan_title,
                error_message = excluded.error_message,
                tool_call_count = excluded.tool_call_count,
                completed_at = excluded.completed_at,
                updated_at = excluded.updated_at",
            params![
                task.id,
                task.conversation_id,
                task.goal,
                task.status,
                task.plan_title,
                task.error_message,
                task.tool_call_count,
                task.started_at,
                task.completed_at,
                task.updated_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI task: {err}"))?;
        Ok(())
    }

    pub fn list_ai_tasks(&self, conversation_id: &str) -> Result<Vec<AiTaskRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, conversation_id, goal, status, plan_title, error_message, tool_call_count, started_at, completed_at, updated_at
                 FROM ai_tasks WHERE conversation_id = ?1 ORDER BY started_at DESC",
            )
            .map_err(|err| format!("Failed preparing AI tasks query: {err}"))?;
        let rows = stmt
            .query_map(params![conversation_id], |row| {
                Ok(AiTaskRecord {
                    id: row.get(0)?,
                    conversation_id: row.get(1)?,
                    goal: row.get(2)?,
                    status: row.get(3)?,
                    plan_title: row.get(4)?,
                    error_message: row.get(5)?,
                    tool_call_count: row.get(6)?,
                    started_at: row.get(7)?,
                    completed_at: row.get(8)?,
                    updated_at: row.get(9)?,
                })
            })
            .map_err(|err| format!("Failed querying AI tasks: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI task: {err}"))?);
        }
        Ok(out)
    }

    pub fn replace_ai_task_steps(
        &self,
        task_id: &str,
        steps: &[AiTaskStepRecord],
    ) -> Result<(), String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|err| format!("Failed beginning task steps transaction: {err}"))?;
        tx.execute(
            "DELETE FROM ai_task_steps WHERE task_id = ?1",
            params![task_id],
        )
        .map_err(|err| format!("Failed clearing AI task steps: {err}"))?;
        for st in steps {
            tx.execute(
                "INSERT INTO ai_task_steps (task_id, step_index, title, status, details)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![task_id, st.step_index, st.title, st.status, st.details],
            )
            .map_err(|err| format!("Failed inserting AI task step: {err}"))?;
        }
        tx.commit()
            .map_err(|err| format!("Failed committing AI task steps: {err}"))?;
        Ok(())
    }

    pub fn list_ai_task_steps(&self, task_id: &str) -> Result<Vec<AiTaskStepRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT task_id, step_index, title, status, details
                 FROM ai_task_steps WHERE task_id = ?1 ORDER BY step_index ASC",
            )
            .map_err(|err| format!("Failed preparing AI task steps query: {err}"))?;
        let rows = stmt
            .query_map(params![task_id], |row| {
                Ok(AiTaskStepRecord {
                    task_id: row.get(0)?,
                    step_index: row.get(1)?,
                    title: row.get(2)?,
                    status: row.get(3)?,
                    details: row.get(4)?,
                })
            })
            .map_err(|err| format!("Failed querying AI task steps: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI task step: {err}"))?);
        }
        Ok(out)
    }

    pub fn upsert_ai_tool_call(&self, rec: &AiToolCallRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_tool_calls (
                id, task_id, conversation_id, tool_name, arguments_json, permission_status,
                execution_status, result_summary, result_json, error_message, duration_ms, started_at, completed_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                permission_status = excluded.permission_status,
                execution_status = excluded.execution_status,
                result_summary = excluded.result_summary,
                result_json = excluded.result_json,
                error_message = excluded.error_message,
                duration_ms = excluded.duration_ms,
                completed_at = excluded.completed_at",
            params![
                rec.id,
                rec.task_id,
                rec.conversation_id,
                rec.tool_name,
                rec.arguments_json,
                rec.permission_status,
                rec.execution_status,
                rec.result_summary,
                rec.result_json,
                rec.error_message,
                rec.duration_ms,
                rec.started_at,
                rec.completed_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI tool call: {err}"))?;
        Ok(())
    }

    pub fn list_ai_tool_calls(&self, task_id: &str) -> Result<Vec<AiToolCallRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, task_id, conversation_id, tool_name, arguments_json, permission_status,
                        execution_status, result_summary, result_json, error_message, duration_ms, started_at, completed_at
                 FROM ai_tool_calls WHERE task_id = ?1 ORDER BY started_at ASC",
            )
            .map_err(|err| format!("Failed preparing AI tool calls query: {err}"))?;
        let rows = stmt
            .query_map(params![task_id], |row| {
                Ok(AiToolCallRecord {
                    id: row.get(0)?,
                    task_id: row.get(1)?,
                    conversation_id: row.get(2)?,
                    tool_name: row.get(3)?,
                    arguments_json: row.get(4)?,
                    permission_status: row.get(5)?,
                    execution_status: row.get(6)?,
                    result_summary: row.get(7)?,
                    result_json: row.get(8)?,
                    error_message: row.get(9)?,
                    duration_ms: row.get(10)?,
                    started_at: row.get(11)?,
                    completed_at: row.get(12)?,
                })
            })
            .map_err(|err| format!("Failed querying AI tool calls: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI tool call: {err}"))?);
        }
        Ok(out)
    }

    pub fn upsert_ai_approval(&self, rec: &AiApprovalRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_approval_requests (
                id, task_id, tool_call_id, operation_kind, target_resource, reason, impact,
                reversible, preview_json, decision, remember_scope, created_at, decided_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                decision = excluded.decision,
                remember_scope = excluded.remember_scope,
                decided_at = excluded.decided_at",
            params![
                rec.id,
                rec.task_id,
                rec.tool_call_id,
                rec.operation_kind,
                rec.target_resource,
                rec.reason,
                rec.impact,
                if rec.reversible { 1i64 } else { 0i64 },
                rec.preview_json,
                rec.decision,
                rec.remember_scope,
                rec.created_at,
                rec.decided_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI approval request: {err}"))?;
        Ok(())
    }

    pub fn list_ai_approvals(&self, task_id: &str) -> Result<Vec<AiApprovalRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, task_id, tool_call_id, operation_kind, target_resource, reason, impact,
                        reversible, preview_json, decision, remember_scope, created_at, decided_at
                 FROM ai_approval_requests WHERE task_id = ?1 ORDER BY created_at DESC",
            )
            .map_err(|err| format!("Failed preparing AI approvals query: {err}"))?;
        let rows = stmt
            .query_map(params![task_id], |row| {
                let rev: i64 = row.get(7)?;
                Ok(AiApprovalRecord {
                    id: row.get(0)?,
                    task_id: row.get(1)?,
                    tool_call_id: row.get(2)?,
                    operation_kind: row.get(3)?,
                    target_resource: row.get(4)?,
                    reason: row.get(5)?,
                    impact: row.get(6)?,
                    reversible: rev != 0,
                    preview_json: row.get(8)?,
                    decision: row.get(9)?,
                    remember_scope: row.get(10)?,
                    created_at: row.get(11)?,
                    decided_at: row.get(12)?,
                })
            })
            .map_err(|err| format!("Failed querying AI approvals: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI approval: {err}"))?);
        }
        Ok(out)
    }

    pub fn save_ai_permission_rule(&self, rule: &AiPermissionRuleRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_permission_rules (id, workspace_scope, category, target_pattern, decision, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET decision = excluded.decision",
            params![
                rule.id,
                rule.workspace_scope,
                rule.category,
                rule.target_pattern,
                rule.decision,
                rule.created_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI permission rule: {err}"))?;
        Ok(())
    }

    pub fn list_ai_permission_rules(
        &self,
        workspace_scope: &str,
    ) -> Result<Vec<AiPermissionRuleRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, workspace_scope, category, target_pattern, decision, created_at
                 FROM ai_permission_rules WHERE workspace_scope = ?1 ORDER BY created_at DESC",
            )
            .map_err(|err| format!("Failed preparing AI permission rules query: {err}"))?;
        let rows = stmt
            .query_map(params![workspace_scope], |row| {
                Ok(AiPermissionRuleRecord {
                    id: row.get(0)?,
                    workspace_scope: row.get(1)?,
                    category: row.get(2)?,
                    target_pattern: row.get(3)?,
                    decision: row.get(4)?,
                    created_at: row.get(5)?,
                })
            })
            .map_err(|err| format!("Failed querying AI permission rules: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI permission rule: {err}"))?);
        }
        Ok(out)
    }

    pub fn delete_ai_permission_rule(&self, rule_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM ai_permission_rules WHERE id = ?1",
            params![rule_id],
        )
        .map_err(|err| format!("Failed deleting AI permission rule: {err}"))?;
        Ok(())
    }

    pub fn save_ai_workspace_root(&self, rec: &AiWorkspaceRootRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_workspace_roots (id, workspace_scope, root_path, can_read, can_write, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(workspace_scope, root_path) DO UPDATE SET
                can_read = excluded.can_read,
                can_write = excluded.can_write",
            params![
                rec.id,
                rec.workspace_scope,
                rec.root_path,
                if rec.can_read { 1i64 } else { 0i64 },
                if rec.can_write { 1i64 } else { 0i64 },
                rec.added_at,
            ],
        )
        .map_err(|err| format!("Failed saving AI workspace root: {err}"))?;
        Ok(())
    }

    pub fn list_ai_workspace_roots(
        &self,
        workspace_scope: &str,
    ) -> Result<Vec<AiWorkspaceRootRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, workspace_scope, root_path, can_read, can_write, added_at
                 FROM ai_workspace_roots WHERE workspace_scope = ?1 ORDER BY added_at ASC",
            )
            .map_err(|err| format!("Failed preparing AI workspace roots query: {err}"))?;
        let rows = stmt
            .query_map(params![workspace_scope], |row| {
                let cr: i64 = row.get(3)?;
                let cw: i64 = row.get(4)?;
                Ok(AiWorkspaceRootRecord {
                    id: row.get(0)?,
                    workspace_scope: row.get(1)?,
                    root_path: row.get(2)?,
                    can_read: cr != 0,
                    can_write: cw != 0,
                    added_at: row.get(5)?,
                })
            })
            .map_err(|err| format!("Failed querying AI workspace roots: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI workspace root: {err}"))?);
        }
        Ok(out)
    }

    pub fn delete_ai_workspace_root(&self, root_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "DELETE FROM ai_workspace_roots WHERE id = ?1",
            params![root_id],
        )
        .map_err(|err| format!("Failed removing AI workspace root: {err}"))?;
        Ok(())
    }

    pub fn insert_ai_change_journal(&self, rec: &AiChangeJournalRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_change_journal (
                id, task_id, conversation_id, file_path, operation, before_content, after_content,
                before_sha256, after_sha256, diff_text, added_lines, removed_lines, reverted, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                rec.id,
                rec.task_id,
                rec.conversation_id,
                rec.file_path,
                rec.operation,
                rec.before_content,
                rec.after_content,
                rec.before_sha256,
                rec.after_sha256,
                rec.diff_text,
                rec.added_lines,
                rec.removed_lines,
                if rec.reverted { 1i64 } else { 0i64 },
                rec.created_at,
            ],
        )
        .map_err(|err| format!("Failed inserting AI change journal entry: {err}"))?;
        Ok(())
    }

    pub fn list_ai_change_journal_for_conversation(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<AiChangeJournalRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, task_id, conversation_id, file_path, operation, before_content, after_content,
                        before_sha256, after_sha256, diff_text, added_lines, removed_lines, reverted, created_at
                 FROM ai_change_journal WHERE conversation_id = ?1 ORDER BY created_at DESC",
            )
            .map_err(|err| format!("Failed preparing AI change journal query: {err}"))?;
        let rows = stmt
            .query_map(params![conversation_id], |row| {
                let rev: i64 = row.get(12)?;
                Ok(AiChangeJournalRecord {
                    id: row.get(0)?,
                    task_id: row.get(1)?,
                    conversation_id: row.get(2)?,
                    file_path: row.get(3)?,
                    operation: row.get(4)?,
                    before_content: row.get(5)?,
                    after_content: row.get(6)?,
                    before_sha256: row.get(7)?,
                    after_sha256: row.get(8)?,
                    diff_text: row.get(9)?,
                    added_lines: row.get(10)?,
                    removed_lines: row.get(11)?,
                    reverted: rev != 0,
                    created_at: row.get(13)?,
                })
            })
            .map_err(|err| format!("Failed querying AI change journal: {err}"))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| format!("Failed reading AI journal row: {err}"))?);
        }
        Ok(out)
    }

    pub fn load_ai_change_journal_entry(
        &self,
        entry_id: &str,
    ) -> Result<Option<AiChangeJournalRecord>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.query_row(
            "SELECT id, task_id, conversation_id, file_path, operation, before_content, after_content,
                    before_sha256, after_sha256, diff_text, added_lines, removed_lines, reverted, created_at
             FROM ai_change_journal WHERE id = ?1",
            params![entry_id],
            |row| {
                let rev: i64 = row.get(12)?;
                Ok(AiChangeJournalRecord {
                    id: row.get(0)?,
                    task_id: row.get(1)?,
                    conversation_id: row.get(2)?,
                    file_path: row.get(3)?,
                    operation: row.get(4)?,
                    before_content: row.get(5)?,
                    after_content: row.get(6)?,
                    before_sha256: row.get(7)?,
                    after_sha256: row.get(8)?,
                    diff_text: row.get(9)?,
                    added_lines: row.get(10)?,
                    removed_lines: row.get(11)?,
                    reverted: rev != 0,
                    created_at: row.get(13)?,
                })
            },
        )
        .optional()
        .map_err(|err| format!("Failed loading AI change journal entry: {err}"))
    }

    pub fn mark_ai_change_journal_reverted(&self, entry_id: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "UPDATE ai_change_journal SET reverted = 1 WHERE id = ?1",
            params![entry_id],
        )
        .map_err(|err| format!("Failed marking AI journal entry reverted: {err}"))?;
        Ok(())
    }

    pub fn insert_ai_usage_record(&self, rec: &AiUsageRecord) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        conn.execute(
            "INSERT INTO ai_usage_records (
                id, conversation_id, task_id, interaction_id, model, thinking_level,
                input_tokens, output_tokens, cached_tokens, thought_tokens, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                rec.id,
                rec.conversation_id,
                rec.task_id,
                rec.interaction_id,
                rec.model,
                rec.thinking_level,
                rec.input_tokens,
                rec.output_tokens,
                rec.cached_tokens,
                rec.thought_tokens,
                rec.created_at,
            ],
        )
        .map_err(|err| format!("Failed inserting AI usage record: {err}"))?;
        Ok(())
    }

    pub fn get_ai_usage_summary(
        &self,
        conversation_id: Option<&str>,
    ) -> Result<AiUsageSummary, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Database lock poisoned".to_string())?;
        if let Some(cid) = conversation_id {
            conn.query_row(
                "SELECT COUNT(*), COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),
                        COALESCE(SUM(cached_tokens), 0), COALESCE(SUM(thought_tokens), 0)
                 FROM ai_usage_records WHERE conversation_id = ?1",
                params![cid],
                |row| {
                    Ok(AiUsageSummary {
                        total_requests: row.get(0)?,
                        total_input_tokens: row.get(1)?,
                        total_output_tokens: row.get(2)?,
                        total_cached_tokens: row.get(3)?,
                        total_thought_tokens: row.get(4)?,
                    })
                },
            )
            .map_err(|err| format!("Failed summarizing conversation AI usage: {err}"))
        } else {
            conn.query_row(
                "SELECT COUNT(*), COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0),
                        COALESCE(SUM(cached_tokens), 0), COALESCE(SUM(thought_tokens), 0)
                 FROM ai_usage_records",
                [],
                |row| {
                    Ok(AiUsageSummary {
                        total_requests: row.get(0)?,
                        total_input_tokens: row.get(1)?,
                        total_output_tokens: row.get(2)?,
                        total_cached_tokens: row.get(3)?,
                        total_thought_tokens: row.get(4)?,
                    })
                },
            )
            .map_err(|err| format!("Failed summarizing global AI usage: {err}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_ai_conversations_tasks_tools_approvals_journal_and_usage() {
        let db = DatabaseState::open_in_memory().expect("in-memory db");
        let conv = AiConversationRecord {
            id: "conv-1".to_string(),
            workspace_scope: "C:\\ws".to_string(),
            title: "Fix bug".to_string(),
            model: "gemini-4-neon".to_string(),
            thinking_level: "high".to_string(),
            last_interaction_id: Some("int_1".to_string()),
            created_at: 100,
            updated_at: 200,
        };
        db.upsert_ai_conversation(&conv).expect("upsert conv");
        assert_eq!(
            db.list_ai_conversations("C:\\ws", Some("bug"))
                .expect("search conv"),
            vec![conv.clone()]
        );

        let msg = AiMessageRecord {
            id: "m-1".to_string(),
            conversation_id: "conv-1".to_string(),
            role: "user".to_string(),
            content: "Inspect code".to_string(),
            thinking_summary: None,
            interaction_id: None,
            attachments_json: "[]".to_string(),
            status: "completed".to_string(),
            created_at: 101,
        };
        db.upsert_ai_message(&msg).expect("msg");
        assert_eq!(db.list_ai_messages("conv-1").expect("msgs"), vec![msg]);

        let task = AiTaskRecord {
            id: "task-1".to_string(),
            conversation_id: "conv-1".to_string(),
            goal: "Inspect code".to_string(),
            status: "completed".to_string(),
            plan_title: Some("Analysis Plan".to_string()),
            error_message: None,
            tool_call_count: 1,
            started_at: 102,
            completed_at: Some(105),
            updated_at: 105,
        };
        db.upsert_ai_task(&task).expect("task");
        db.replace_ai_task_steps(
            "task-1",
            &[AiTaskStepRecord {
                task_id: "task-1".to_string(),
                step_index: 0,
                title: "Read main file".to_string(),
                status: "done".to_string(),
                details: None,
            }],
        )
        .expect("steps");
        assert_eq!(
            db.list_ai_task_steps("task-1").expect("list steps").len(),
            1
        );

        db.insert_ai_usage_record(&AiUsageRecord {
            id: "u-1".to_string(),
            conversation_id: "conv-1".to_string(),
            task_id: "task-1".to_string(),
            interaction_id: Some("int_1".to_string()),
            model: "gemini-4-neon".to_string(),
            thinking_level: "high".to_string(),
            input_tokens: 150,
            output_tokens: 50,
            cached_tokens: 20,
            thought_tokens: 30,
            created_at: 105,
        })
        .expect("usage");
        let sum = db.get_ai_usage_summary(Some("conv-1")).expect("summary");
        assert_eq!(sum.total_requests, 1);
        assert_eq!(sum.total_input_tokens, 150);

        db.delete_ai_conversation("conv-1").expect("delete");
        assert!(db
            .list_ai_conversations("C:\\ws", None)
            .expect("empty")
            .is_empty());
    }
}

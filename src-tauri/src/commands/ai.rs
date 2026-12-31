use crate::ai::context::build_budgeted_context;
use crate::ai::orchestrator::{AiAgentManagerState, AiEventSink};
use crate::ai::patches::revert_journal_entry;
use crate::ai::permissions::{is_in_authorized_roots, PathAccessMode};
use crate::ai::types::{
    AgentApiKeyStatus, AgentConnectionTestResult, AgentSettings, ApprovalDecision,
    ContextAttachment, ContextBuildPreview, EditorOpResult, SendAgentPromptRequest, ThinkingLevel,
    DEFAULT_GEMINI_MODEL,
};
use crate::filesystem::path_guard::{canonicalize_clean, validate_workspace_root};
use crate::git::status::get_repository_status;
use crate::language::manager::LspManagerState;
use crate::notebook::manager::NotebookManagerState;
use crate::storage::ai_db::{
    AiApprovalRecord, AiChangeJournalRecord, AiConversationRecord, AiMessageRecord,
    AiPermissionRuleRecord, AiTaskRecord, AiTaskStepRecord, AiToolCallRecord, AiUsageSummary,
    AiWorkspaceRootRecord,
};
use crate::storage::db::DatabaseState;
use crate::workspace::watcher::WorkspaceWatcherState;
use serde::Serialize;
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;
use uuid::Uuid;

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConversationBundle {
    pub conversation: AiConversationRecord,
    pub messages: Vec<AiMessageRecord>,
    pub tasks: Vec<AiTaskRecord>,
    pub steps_by_task: std::collections::HashMap<String, Vec<AiTaskStepRecord>>,
    pub tool_calls_by_task: std::collections::HashMap<String, Vec<AiToolCallRecord>>,
    pub approvals_by_task: std::collections::HashMap<String, Vec<AiApprovalRecord>>,
    pub change_journal: Vec<AiChangeJournalRecord>,
    pub usage_summary: AiUsageSummary,
}

#[tauri::command]
pub fn ai_get_api_key_status(agent: tauri::State<'_, AiAgentManagerState>) -> AgentApiKeyStatus {
    let masked = agent.credentials.masked_preview();
    AgentApiKeyStatus {
        configured: masked.is_some(),
        stored_in_os_keyring: agent.credentials.is_stored_in_os_keyring(),
        masked_preview: masked,
    }
}

#[tauri::command]
pub fn ai_save_api_key(
    agent: tauri::State<'_, AiAgentManagerState>,
    api_key: String,
) -> Result<AgentApiKeyStatus, String> {
    let in_keyring = agent.credentials.store_gemini_api_key(&api_key)?;
    Ok(AgentApiKeyStatus {
        configured: true,
        stored_in_os_keyring: in_keyring,
        masked_preview: agent.credentials.masked_preview(),
    })
}

#[tauri::command]
pub fn ai_delete_api_key(agent: tauri::State<'_, AiAgentManagerState>) -> AgentApiKeyStatus {
    agent.credentials.delete_gemini_api_key();
    AgentApiKeyStatus {
        configured: false,
        stored_in_os_keyring: false,
        masked_preview: None,
    }
}

fn classify_connection_error(err: &str) -> &'static str {
    let lower = err.to_ascii_lowercase();
    if lower.contains("authentication failed")
        || lower.contains("http 401")
        || lower.contains("http 403")
    {
        "auth_failed"
    } else if lower.contains("unavailable or unsupported")
        || (lower.contains("http 404") && lower.contains("model"))
        || lower.contains("model") && lower.contains("not found")
    {
        "model_unavailable"
    } else if lower.contains("unable to reach") || lower.contains("timed out") {
        "network_error"
    } else {
        "request_failed"
    }
}

#[tauri::command]
pub async fn ai_test_connection(
    db: tauri::State<'_, DatabaseState>,
    agent: tauri::State<'_, AiAgentManagerState>,
    model: Option<String>,
) -> Result<AgentConnectionTestResult, String> {
    let api_key = agent
        .credentials
        .load_gemini_api_key()
        .ok_or_else(|| "No AI API key configured. Save your API key first.".to_string())?;
    let settings = AiAgentManagerState::load_settings(&db);
    let target_model = match model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
    {
        Some(m) => m,
        None => {
            if settings.model.trim().is_empty() {
                return Err("No AI model configured in Agent Settings.".to_string());
            }
            settings.model.clone()
        }
    };

    let started = Instant::now();
    match agent
        .provider
        .test_connection(&api_key, &target_model)
        .await
    {
        Ok((interaction_id, message)) => Ok(AgentConnectionTestResult {
            ok: true,
            status: "connected".to_string(),
            model: target_model,
            latency_ms: started.elapsed().as_millis() as u64,
            interaction_id,
            message,
        }),
        Err(err) => Ok(AgentConnectionTestResult {
            ok: false,
            status: classify_connection_error(&err).to_string(),
            model: target_model,
            latency_ms: started.elapsed().as_millis() as u64,
            interaction_id: None,
            message: err,
        }),
    }
}

#[tauri::command]
pub fn ai_get_settings(db: tauri::State<'_, DatabaseState>) -> AgentSettings {
    AiAgentManagerState::load_settings(&db)
}

#[tauri::command]
pub fn ai_save_settings(
    db: tauri::State<'_, DatabaseState>,
    settings: AgentSettings,
) -> Result<(), String> {
    if settings.model.trim().is_empty() {
        return Err("Model identifier must not be empty.".to_string());
    }
    AiAgentManagerState::save_settings(&db, &settings)
}

fn normalize_scope(workspace_root: Option<&str>) -> String {
    workspace_root
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| "__global__".to_string())
}

#[tauri::command]
pub fn ai_list_conversations(
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
    search_query: Option<String>,
) -> Result<Vec<AiConversationRecord>, String> {
    let scope = normalize_scope(workspace_root.as_deref());
    db.list_ai_conversations(&scope, search_query.as_deref())
}

#[tauri::command]
pub fn ai_create_conversation(
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
    title: Option<String>,
    model: Option<String>,
    thinking_level: Option<ThinkingLevel>,
) -> Result<AiConversationRecord, String> {
    let settings = AiAgentManagerState::load_settings(&db);
    let now = unix_now();
    let rec = AiConversationRecord {
        id: format!("conv-{}", Uuid::new_v4()),
        workspace_scope: normalize_scope(workspace_root.as_deref()),
        title: title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("New SUTRA Agent Task")
            .to_string(),
        model: model.unwrap_or_else(|| {
            if settings.model.trim().is_empty() {
                DEFAULT_GEMINI_MODEL.to_string()
            } else {
                settings.model
            }
        }),
        thinking_level: thinking_level
            .unwrap_or(settings.thinking_level)
            .as_str()
            .to_string(),
        last_interaction_id: None,
        created_at: now,
        updated_at: now,
    };
    db.upsert_ai_conversation(&rec)?;
    Ok(rec)
}

#[tauri::command]
pub fn ai_rename_conversation(
    db: tauri::State<'_, DatabaseState>,
    conversation_id: String,
    new_title: String,
) -> Result<(), String> {
    let trimmed = new_title.trim();
    if trimmed.is_empty() {
        return Err("Conversation title must not be empty.".to_string());
    }
    let mut conv = db
        .load_ai_conversation(&conversation_id)?
        .ok_or_else(|| "Conversation not found.".to_string())?;
    conv.title = trimmed.to_string();
    conv.updated_at = unix_now();
    db.upsert_ai_conversation(&conv)
}

#[tauri::command]
pub fn ai_delete_conversation(
    db: tauri::State<'_, DatabaseState>,
    conversation_id: String,
) -> Result<(), String> {
    db.delete_ai_conversation(&conversation_id)
}

#[tauri::command]
pub fn ai_load_conversation_bundle(
    db: tauri::State<'_, DatabaseState>,
    agent: tauri::State<'_, AiAgentManagerState>,
    conversation_id: String,
) -> Result<AiConversationBundle, String> {
    let conv = db
        .load_ai_conversation(&conversation_id)?
        .ok_or_else(|| "Conversation not found.".to_string())?;
    let messages = db.list_ai_messages(&conversation_id)?;
    let mut tasks = db.list_ai_tasks(&conversation_id)?;

    let mut steps_by_task = std::collections::HashMap::new();
    let mut tool_calls_by_task = std::collections::HashMap::new();
    let mut approvals_by_task = std::collections::HashMap::new();

    agent.reconcile_interrupted_tasks(&db, &mut tasks);

    for t in &mut tasks {
        let steps = db.list_ai_task_steps(&t.id)?;
        let tools = db.list_ai_tool_calls(&t.id)?;
        let aprs = db.list_ai_approvals(&t.id)?;
        steps_by_task.insert(t.id.clone(), steps);
        tool_calls_by_task.insert(t.id.clone(), tools);
        approvals_by_task.insert(t.id.clone(), aprs);
    }

    let change_journal = db.list_ai_change_journal_for_conversation(&conversation_id)?;
    let usage_summary = db.get_ai_usage_summary(Some(&conversation_id))?;

    Ok(AiConversationBundle {
        conversation: conv,
        messages,
        tasks,
        steps_by_task,
        tool_calls_by_task,
        approvals_by_task,
        change_journal,
        usage_summary,
    })
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn ai_preview_context(
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
    attachments: Vec<ContextAttachment>,
    active_file_path: Option<String>,
    selected_text: Option<String>,
    diagnostics_summary: Option<String>,
) -> ContextBuildPreview {
    let settings = AiAgentManagerState::load_settings(&db);
    let scope = normalize_scope(workspace_root.as_deref());
    let extra_roots = db.list_ai_workspace_roots(&scope).unwrap_or_default();
    let git_summary = workspace_root.as_deref().and_then(|ws| {
        get_repository_status(ws)
            .ok()
            .filter(|st| st.is_repository)
            .map(|st| {
                format!(
                    "Branch: {} ({} changed)",
                    st.current_branch.as_deref().unwrap_or("(detached)"),
                    st.changes.len()
                )
            })
    });
    let (_ctx, preview) = build_budgeted_context(
        workspace_root.as_deref().map(Path::new),
        &extra_roots,
        &attachments,
        active_file_path.as_deref(),
        selected_text.as_deref(),
        git_summary.as_deref(),
        diagnostics_summary.as_deref(),
        settings.context_budget_chars,
        &settings.extra_sensitive_patterns,
    );
    preview
}

#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn ai_send_prompt(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    lsp: tauri::State<'_, LspManagerState>,
    notebook: tauri::State<'_, NotebookManagerState>,
    agent: tauri::State<'_, AiAgentManagerState>,
    request: SendAgentPromptRequest,
    diagnostics_summary: Option<String>,
) -> Result<(AiConversationRecord, AiTaskRecord), String> {
    let sink = AiEventSink::Tauri(app);
    let prepared = agent.prepare_agent_turn(
        sink,
        db.inner().clone(),
        Some(watcher.inner().clone()),
        Some(lsp.inner().clone()),
        Some(notebook.inner().clone()),
        request,
        diagnostics_summary,
    )?;
    let initial = (prepared.conversation.clone(), prepared.task.clone());
    let agent_bg = agent.inner().clone();
    tauri::async_runtime::spawn(async move {
        let _ = agent_bg.execute_prepared_agent_turn(prepared).await;
    });
    Ok(initial)
}

#[tauri::command]
pub fn ai_resolve_approval(
    agent: tauri::State<'_, AiAgentManagerState>,
    approval_id: String,
    decision: ApprovalDecision,
) -> Result<(), String> {
    agent.resolve_approval(&approval_id, decision)
}

#[tauri::command]
pub fn ai_set_active_workspace(
    agent: tauri::State<'_, AiAgentManagerState>,
    workspace_root: Option<String>,
) -> Option<String> {
    agent.set_active_workspace(workspace_root.as_deref())
}

#[tauri::command]
pub fn ai_resolve_editor_op(
    agent: tauri::State<'_, AiAgentManagerState>,
    request_id: String,
    result: EditorOpResult,
) -> Result<(), String> {
    agent.resolve_editor_op(&request_id, result)
}

#[tauri::command]
pub fn ai_cancel_task(agent: tauri::State<'_, AiAgentManagerState>, task_id: String) -> bool {
    agent.cancel_task(&task_id)
}

#[tauri::command]
pub fn ai_revert_journal_entry(
    db: tauri::State<'_, DatabaseState>,
    watcher: tauri::State<'_, WorkspaceWatcherState>,
    entry_id: String,
) -> Result<(), String> {
    let entry = db
        .load_ai_change_journal_entry(&entry_id)?
        .ok_or_else(|| "Change journal entry not found.".to_string())?;
    revert_journal_entry(&entry, Some(watcher.inner()), &db)
}

#[tauri::command]
pub fn ai_list_permission_rules(
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
) -> Result<Vec<AiPermissionRuleRecord>, String> {
    let scope = normalize_scope(workspace_root.as_deref());
    db.list_ai_permission_rules(&scope)
}

#[tauri::command]
pub fn ai_revoke_permission_rule(
    db: tauri::State<'_, DatabaseState>,
    rule_id: String,
) -> Result<(), String> {
    db.delete_ai_permission_rule(&rule_id)
}

#[tauri::command]
pub fn ai_list_workspace_roots(
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
) -> Result<Vec<AiWorkspaceRootRecord>, String> {
    let scope = normalize_scope(workspace_root.as_deref());
    db.list_ai_workspace_roots(&scope)
}

#[tauri::command]
pub fn ai_add_workspace_root(
    db: tauri::State<'_, DatabaseState>,
    workspace_root: Option<String>,
    root_path: String,
    can_read: bool,
    can_write: bool,
) -> Result<AiWorkspaceRootRecord, String> {
    let ws_raw = workspace_root
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            "Strict active-workspace confinement requires an open workspace root.".to_string()
        })?;
    let ws_canon = validate_workspace_root(ws_raw)?;

    let p = Path::new(root_path.trim());
    if !p.exists() || !p.is_dir() {
        return Err(format!("Directory does not exist: '{}'", root_path.trim()));
    }
    let canon = canonicalize_clean(p)?;
    if canon.components().count() <= 2 {
        return Err(
            "Refusing to authorize an entire filesystem root or drive. Pick a specific directory."
                .to_string(),
        );
    }
    if !is_in_authorized_roots(&canon, Some(&ws_canon), &[], PathAccessMode::Read) {
        return Err(
            "Strict active-workspace confinement rejects folders outside the active workspace root."
                .to_string(),
        );
    }
    let rec = AiWorkspaceRootRecord {
        id: format!("airoot-{}", Uuid::new_v4()),
        workspace_scope: normalize_scope(workspace_root.as_deref()),
        root_path: canon.to_string_lossy().into_owned(),
        can_read,
        can_write,
        added_at: unix_now(),
    };
    db.save_ai_workspace_root(&rec)?;
    Ok(rec)
}

#[tauri::command]
pub fn ai_remove_workspace_root(
    db: tauri::State<'_, DatabaseState>,
    root_id: String,
) -> Result<(), String> {
    db.delete_ai_workspace_root(&root_id)
}

#[tauri::command]
pub fn ai_get_usage_summary(
    db: tauri::State<'_, DatabaseState>,
    conversation_id: Option<String>,
) -> Result<AiUsageSummary, String> {
    db.get_ai_usage_summary(conversation_id.as_deref())
}

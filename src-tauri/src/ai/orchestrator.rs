use crate::ai::context::build_budgeted_context;
use crate::ai::credentials::{redact_sensitive_text, AiCredentialStore};
use crate::ai::gemini::client::GeminiInteractionsClient;
use crate::ai::permissions::{normalize_cmp_path, to_workspace_relative};
use crate::ai::provider::{
    AiModelProvider, ProviderFunctionResult, ProviderStreamDelta, ProviderTurnInput,
    ProviderTurnRequest, ProviderTurnResponse,
};
use crate::ai::terminal::AgentTerminalRunner;
use crate::ai::tools::editor_tools::{self, editor_result_to_json};
use crate::ai::tools::registry::{
    execute_prepared_tool, list_tool_definitions, prepare_tool_invocation, PreparedToolAction,
    ToolExecContext,
};
use crate::ai::types::{
    AgentRunEvent, AgentSettings, AgentStreamEvent, AgentTerminalOutputEvent, ApprovalDecision,
    ApprovalRequestPayload, EditorOpRequestEvent, EditorOpResult, PlanStepPayload,
    SendAgentPromptRequest, TaskRunStatus, DEFAULT_GEMINI_MODEL,
};
use crate::filesystem::path_guard::validate_workspace_root;
use crate::git::status::get_repository_status;
use crate::language::manager::LspManagerState;
use crate::notebook::manager::NotebookManagerState;
use crate::storage::ai_db::{
    AiApprovalRecord, AiChangeJournalRecord, AiConversationRecord, AiMessageRecord,
    AiPermissionRuleRecord, AiTaskRecord, AiTaskStepRecord, AiToolCallRecord, AiUsageRecord,
    AiUsageSummary,
};
use crate::storage::db::DatabaseState;
use crate::workspace::watcher::WorkspaceWatcherState;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;
use uuid::Uuid;

pub const PREF_AI_AGENT_SETTINGS: &str = "ai_agent_settings";

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTaskPlanEvent {
    pub conversation_id: String,
    pub task_id: String,
    pub plan_title: String,
    pub steps: Vec<PlanStepPayload>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentJournalUpdatedEvent {
    pub conversation_id: String,
    pub task_id: String,
    pub entry: AiChangeJournalRecord,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentUsageUpdatedEvent {
    pub conversation_id: String,
    pub summary: AiUsageSummary,
}

#[cfg(test)]
#[derive(Debug, Clone)]
pub enum AiTestEvent {
    Run(AgentRunEvent),
    Stream(AgentStreamEvent),
    Plan(AgentTaskPlanEvent),
    Tool(AiToolCallRecord),
    Approval(ApprovalRequestPayload),
    Terminal(AgentTerminalOutputEvent),
    Journal(AgentJournalUpdatedEvent),
    Usage(AgentUsageUpdatedEvent),
    EditorOp(EditorOpRequestEvent),
}

#[derive(Clone)]
pub enum AiEventSink {
    Tauri(AppHandle),
    #[cfg(test)]
    TestChannel(std::sync::mpsc::Sender<AiTestEvent>),
}

impl AiEventSink {
    pub fn emit_run(&self, payload: AgentRunEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://run-state", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Run(payload));
            }
        }
    }

    pub fn emit_stream(&self, payload: AgentStreamEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://stream-delta", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Stream(payload));
            }
        }
    }

    pub fn emit_plan(&self, payload: AgentTaskPlanEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://task-plan", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Plan(payload));
            }
        }
    }

    pub fn emit_tool(&self, payload: AiToolCallRecord) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://tool-call", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Tool(payload));
            }
        }
    }

    pub fn emit_approval(&self, payload: ApprovalRequestPayload) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://approval-request", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Approval(payload));
            }
        }
    }

    pub fn emit_terminal(&self, payload: AgentTerminalOutputEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://terminal-output", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Terminal(payload));
            }
        }
    }

    pub fn emit_journal(&self, payload: AgentJournalUpdatedEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://journal-updated", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Journal(payload));
            }
        }
    }

    pub fn emit_usage(&self, payload: AgentUsageUpdatedEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://usage-updated", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::Usage(payload));
            }
        }
    }

    pub fn emit_editor_op(&self, payload: EditorOpRequestEvent) {
        match self {
            AiEventSink::Tauri(app) => {
                let _ = app.emit("agent://editor-op-request", payload);
            }
            #[cfg(test)]
            AiEventSink::TestChannel(tx) => {
                let _ = tx.send(AiTestEvent::EditorOp(payload));
            }
        }
    }
}

type PendingEditorOpMap = Arc<StdMutex<HashMap<String, (String, oneshot::Sender<EditorOpResult>)>>>;

#[derive(Clone)]
pub struct AiAgentManagerState {
    pub credentials: Arc<AiCredentialStore>,
    pub terminal_runner: AgentTerminalRunner,
    pub provider: Arc<dyn AiModelProvider>,
    active_cancels: Arc<StdMutex<HashMap<String, Arc<AtomicBool>>>>,
    pending_approvals: Arc<StdMutex<HashMap<String, oneshot::Sender<ApprovalDecision>>>>,
    active_workspace_root: Arc<StdMutex<Option<String>>>,
    task_workspaces: Arc<StdMutex<HashMap<String, Option<String>>>>,
    pending_editor_ops: PendingEditorOpMap,
}

pub struct PreparedAgentTurn {
    pub sink: AiEventSink,
    pub db: DatabaseState,
    pub watcher: Option<WorkspaceWatcherState>,
    pub lsp: Option<LspManagerState>,
    pub notebook: Option<NotebookManagerState>,
    pub req: SendAgentPromptRequest,
    pub diagnostics_summary: Option<String>,
    pub api_key: String,
    pub settings: AgentSettings,
    pub bound_ws: Option<String>,
    pub scope: String,
    pub model: String,
    pub thinking_level: crate::ai::types::ThinkingLevel,
    pub conversation: AiConversationRecord,
    pub is_new_conv: bool,
    pub task: AiTaskRecord,
    pub cancel_flag: Arc<AtomicBool>,
}

impl Default for AiAgentManagerState {
    fn default() -> Self {
        Self::new()
    }
}

impl AiAgentManagerState {
    pub fn new() -> Self {
        Self::with_provider(Arc::new(GeminiInteractionsClient::new()))
    }

    pub fn with_provider(provider: Arc<dyn AiModelProvider>) -> Self {
        Self {
            credentials: Arc::new(AiCredentialStore::new()),
            terminal_runner: AgentTerminalRunner::new(),
            provider,
            active_cancels: Arc::new(StdMutex::new(HashMap::new())),
            pending_approvals: Arc::new(StdMutex::new(HashMap::new())),
            active_workspace_root: Arc::new(StdMutex::new(None)),
            task_workspaces: Arc::new(StdMutex::new(HashMap::new())),
            pending_editor_ops: Arc::new(StdMutex::new(HashMap::new())),
        }
    }

    #[cfg(test)]
    pub fn with_ephemeral_provider(
        provider: Arc<dyn AiModelProvider>,
        test_key: Option<&str>,
    ) -> Self {
        Self {
            credentials: Arc::new(AiCredentialStore::new_ephemeral(test_key)),
            terminal_runner: AgentTerminalRunner::new(),
            provider,
            active_cancels: Arc::new(StdMutex::new(HashMap::new())),
            pending_approvals: Arc::new(StdMutex::new(HashMap::new())),
            active_workspace_root: Arc::new(StdMutex::new(None)),
            task_workspaces: Arc::new(StdMutex::new(HashMap::new())),
            pending_editor_ops: Arc::new(StdMutex::new(HashMap::new())),
        }
    }

    pub fn load_settings(db: &DatabaseState) -> AgentSettings {
        if let Ok(Some(raw)) = db.get_preference(PREF_AI_AGENT_SETTINGS) {
            if let Ok(mut parsed) = serde_json::from_str::<AgentSettings>(&raw) {
                if parsed.model.trim().is_empty() {
                    parsed.model = DEFAULT_GEMINI_MODEL.to_string();
                }
                return parsed;
            }
        }
        AgentSettings::default()
    }

    pub fn save_settings(db: &DatabaseState, settings: &AgentSettings) -> Result<(), String> {
        let serialized = serde_json::to_string(settings)
            .map_err(|err| format!("Failed serializing agent settings: {err}"))?;
        db.set_preference(PREF_AI_AGENT_SETTINGS, &serialized)
    }

    pub fn is_task_running(&self, task_id: &str) -> bool {
        self.active_cancels
            .lock()
            .map(|g| g.contains_key(task_id))
            .unwrap_or(false)
    }

    pub fn reconcile_interrupted_tasks(
        &self,
        db: &DatabaseState,
        tasks: &mut [AiTaskRecord],
    ) -> usize {
        let now = unix_now();
        let mut reconciled = 0usize;
        for t in tasks.iter_mut() {
            let is_non_terminal = matches!(
                t.status.as_str(),
                "queued"
                    | "planning"
                    | "awaiting_approval"
                    | "waiting_approval"
                    | "executing"
                    | "awaiting_model"
                    | "verifying"
            );
            if is_non_terminal && !self.is_task_running(&t.id) {
                t.status = "failed".to_string();
                t.error_message = Some(
                    "Interrupted when SUTRA closed or restarted. Conversation history restored locally."
                        .to_string(),
                );
                t.completed_at = Some(now);
                t.updated_at = now;
                let _ = db.upsert_ai_task(t);
                reconciled += 1;
            }
        }
        reconciled
    }

    pub fn resolve_approval(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
    ) -> Result<(), String> {
        let tx = self
            .pending_approvals
            .lock()
            .map_err(|_| "Approval lock poisoned".to_string())?
            .remove(approval_id)
            .ok_or_else(|| {
                "Approval request is no longer pending (task may have finished or been cancelled)."
                    .to_string()
            })?;
        let _ = tx.send(decision);
        Ok(())
    }

    pub fn active_workspace_snapshot(&self) -> Option<String> {
        self.active_workspace_root
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    pub fn set_active_workspace(&self, workspace_root: Option<&str>) -> Option<String> {
        let next = workspace_root
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|raw| {
                validate_workspace_root(raw)
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_else(|_| raw.to_string())
            });

        let changed = if let Ok(mut guard) = self.active_workspace_root.lock() {
            let same = match (&*guard, &next) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    normalize_cmp_path(Path::new(a)) == normalize_cmp_path(Path::new(b))
                }
                _ => false,
            };
            if !same {
                *guard = next.clone();
            }
            !same
        } else {
            false
        };

        if changed {
            let tasks_to_cancel: Vec<String> = self
                .task_workspaces
                .lock()
                .ok()
                .map(|tw| {
                    tw.iter()
                        .filter_map(|(tid, bound)| match (bound, &next) {
                            (Some(b), Some(n))
                                if normalize_cmp_path(Path::new(b))
                                    == normalize_cmp_path(Path::new(n)) =>
                            {
                                None
                            }
                            (None, None) => None,
                            _ => Some(tid.clone()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            for tid in tasks_to_cancel {
                self.cancel_task(&tid);
            }
        }
        next
    }

    pub fn resolve_editor_op(
        &self,
        request_id: &str,
        result: EditorOpResult,
    ) -> Result<(), String> {
        let entry = self
            .pending_editor_ops
            .lock()
            .map_err(|_| "Editor operation lock poisoned".to_string())?
            .remove(request_id)
            .ok_or_else(|| {
                "Editor operation request is no longer pending (task may have timed out or been cancelled)."
                    .to_string()
            })?;
        let _ = entry.1.send(result);
        Ok(())
    }

    pub fn cancel_task(&self, task_id: &str) -> bool {
        let found = if let Ok(guard) = self.active_cancels.lock() {
            if let Some(flag) = guard.get(task_id) {
                flag.store(true, Ordering::Relaxed);
                true
            } else {
                false
            }
        } else {
            false
        };
        if let Ok(mut app_guard) = self.pending_approvals.lock() {
            let keys: Vec<String> = app_guard.keys().cloned().collect();
            for k in keys {
                if let Some(tx) = app_guard.remove(&k) {
                    let _ = tx.send(ApprovalDecision::CancelTask);
                }
            }
        }
        if let Ok(mut ed_guard) = self.pending_editor_ops.lock() {
            let keys: Vec<String> = ed_guard
                .iter()
                .filter_map(|(req_id, (tid, _))| {
                    if tid == task_id {
                        Some(req_id.clone())
                    } else {
                        None
                    }
                })
                .collect();
            for k in keys {
                if let Some((_tid, tx)) = ed_guard.remove(&k) {
                    let _ = tx.send(EditorOpResult {
                        ok: false,
                        operation_id: k,
                        file_path: None,
                        relative_path: None,
                        document_id: None,
                        new_version: None,
                        before_content: None,
                        after_content: None,
                        lines_affected: 0,
                        summary: "Cancelled".to_string(),
                        error: Some(
                            "Task cancelled while editor operation was pending.".to_string(),
                        ),
                    });
                }
            }
        }
        found
    }

    pub fn shutdown_all(&self) {
        if let Ok(guard) = self.active_cancels.lock() {
            for flag in guard.values() {
                flag.store(true, Ordering::Relaxed);
            }
        }
        if let Ok(mut app_guard) = self.pending_approvals.lock() {
            for (_id, tx) in app_guard.drain() {
                let _ = tx.send(ApprovalDecision::CancelTask);
            }
        }
        if let Ok(mut ed_guard) = self.pending_editor_ops.lock() {
            for (req_id, (_tid, tx)) in ed_guard.drain() {
                let _ = tx.send(EditorOpResult {
                    ok: false,
                    operation_id: req_id,
                    file_path: None,
                    relative_path: None,
                    document_id: None,
                    new_version: None,
                    before_content: None,
                    after_content: None,
                    lines_affected: 0,
                    summary: "Shutting down".to_string(),
                    error: Some("SUTRA shutting down.".to_string()),
                });
            }
        }
        self.terminal_runner.shutdown_all();
    }

    #[allow(clippy::too_many_arguments)]
    async fn dispatch_editor_op(
        &self,
        sink: &AiEventSink,
        db: &DatabaseState,
        conversation_id: &str,
        task_id: &str,
        bound_ws: Option<&str>,
        cancel_flag: &AtomicBool,
        op: EditorOpRequestEvent,
    ) -> Result<Value, String> {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err("Task was cancelled before editor operation ran.".to_string());
        }
        if let (Some(bound), Some(cur)) = (bound_ws, self.active_workspace_snapshot()) {
            if normalize_cmp_path(Path::new(bound)) != normalize_cmp_path(Path::new(&cur)) {
                return Err(
                    "Workspace switched while editor operation was starting; operation aborted."
                        .to_string(),
                );
            }
        }

        let req_id = op.request_id.clone();
        let op_name = op.operation.clone();
        let (tx, mut rx) = oneshot::channel::<EditorOpResult>();
        if let Ok(mut guard) = self.pending_editor_ops.lock() {
            guard.insert(req_id.clone(), (task_id.to_string(), tx));
        }

        sink.emit_editor_op(op.clone());

        let deadline = Instant::now() + Duration::from_secs(30);
        let result = loop {
            if cancel_flag.load(Ordering::Relaxed) {
                if let Ok(mut guard) = self.pending_editor_ops.lock() {
                    guard.remove(&req_id);
                }
                return Err("Task cancelled while waiting for active editor update.".to_string());
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                if let Ok(mut guard) = self.pending_editor_ops.lock() {
                    guard.remove(&req_id);
                }
                return Err("Timed out waiting for SUTRA CodeMirror editor response.".to_string());
            }
            let step = remaining.min(Duration::from_millis(120));
            match tokio::time::timeout(step, &mut rx).await {
                Ok(Ok(res)) => break res,
                Ok(Err(_closed)) => {
                    return Err("Editor operation channel closed before completion.".to_string());
                }
                Err(_elapsed) => continue,
            }
        };

        if !result.ok {
            let err_msg = result
                .error
                .unwrap_or_else(|| format!("Editor operation '{op_name}' failed."));
            return Err(err_msg);
        }

        let journal_op = match op_name.as_str() {
            "insert_at_cursor" => "editor_insert",
            "replace_selection" => "editor_replace_selection",
            "edit_active_file" => "editor_edit",
            other => other,
        };

        let journal_path = op
            .target_file_path
            .clone()
            .or_else(|| result.relative_path.clone())
            .unwrap_or_else(|| "untitled".to_string());
        let rel = result.relative_path.clone().or_else(|| {
            bound_ws.and_then(|ws| {
                op.target_file_path
                    .as_deref()
                    .map(|p| to_workspace_relative(Path::new(ws), Path::new(p)))
            })
        });

        let before_str = result.before_content.clone().unwrap_or_default();
        let after_str = result.after_content.clone().unwrap_or_default();
        let j_id = format!("jrn-{}", Uuid::new_v4());
        let entry = AiChangeJournalRecord {
            id: j_id.clone(),
            task_id: task_id.to_string(),
            conversation_id: conversation_id.to_string(),
            file_path: journal_path,
            operation: journal_op.to_string(),
            before_content: result.before_content.clone(),
            after_content: result.after_content.clone(),
            before_sha256: None,
            after_sha256: None,
            diff_text: format!(
                "@@ {} ({}) @@\n{}",
                op_name,
                rel.as_deref().unwrap_or("active buffer"),
                result.summary
            ),
            added_lines: after_str.lines().count() as i64,
            removed_lines: before_str.lines().count() as i64,
            reverted: false,
            created_at: unix_now(),
        };
        let _ = db.insert_ai_change_journal(&entry);
        sink.emit_journal(AgentJournalUpdatedEvent {
            conversation_id: conversation_id.to_string(),
            task_id: task_id.to_string(),
            entry,
        });

        Ok(editor_result_to_json(&op_name, &result, Some(&j_id)))
    }

    fn build_system_instruction(
        &self,
        has_workspace: bool,
        workspace_root: Option<&str>,
    ) -> String {
        let ws_desc = workspace_root.unwrap_or("No active workspace open");
        format!(
            "You are SUTRA Agent inside the SUTRA desktop developer environment.\n\
            Active Workspace Root: {ws_desc}\n\
            Has Workspace: {has_workspace}\n\n\
            Operating Rules:\n\
            1. For conversational greetings (e.g. 'hi', 'hello', 'thanks') or simple general questions that do not require inspecting files or modifying code, respond directly in plain text WITHOUT calling `update_task_plan` or any workspace tools.\n\
            2. `update_task_plan` is STRICTLY OPTIONAL. Only invoke `update_task_plan` for genuine multi-step coding, architectural analysis, or debugging tasks, and always pass a valid `planTitle` plus a non-empty `steps` array of `{{title, status}}` objects. Never repeat `update_task_plan` with unchanged steps.\n\
            3. STRICT WORKSPACE BOUNDARY: Every file, directory, inspection, search, creation, rename, move, or delete operation is strictly confined to the Active Workspace Root above. Never read or write paths outside the active workspace or follow external symlinks/junctions. Always refer to files using clean workspace-relative paths in responses.\n\
            4. ACTIVE EDITOR INTERACTION: When an active CodeMirror 6 editor buffer is attached, treat its in-memory content (including unsaved edits, cursor position, and selection) as authoritative. When the user explicitly asks to insert at the cursor, replace the selected code, or edit the active file directly, prefer `insert_at_cursor`, `replace_selection`, or `edit_active_file` rather than overwriting on disk; use `create_editor_content` to generate a new workspace file and open it.\n\
            5. WORKSPACE MANAGEMENT & APPROVALS: Read/inspection tools (`list_files`, `list_directory`, `search_files`, `search_code`, `read_file`, `read_file_range`, `inspect_file_metadata`, `inspect_directory_tree`, `inspect_workspace`, `find_empty_directories`, `find_duplicate_filenames`) auto-run within the workspace. Workspace mutations (`create_file`, `create_directory`, `edit_file`, `append_file`, `apply_patch`, `rename_file`, `move_file`, `delete_file`, `delete_directory`, `create_editor_content`) and commands (`run_command`, `run_tests`, `run_build`, `run_lint`, `run_typecheck`) enforce Balanced Autonomy approvals and never silently overwrite existing files or folders.\n\
            6. If a tool returns a validation error or rejection, correct the parameters according to the schema or respond directly without repeating the same invalid call.\n\
            7. Never fabricate test output, file paths, or verification status. Report only what tool results directly confirmed.\n\
            8. FORMAT CLEARLY: Structure substantive explanations with Markdown headings (## for sections, ### for subsections), concise bullet or numbered lists, tables where comparing items, and fenced code blocks with language tags. For mathematical expressions, equations, or derivations, use standard LaTeX delimiters ($...$ inline, $$...$$ on its own block) rather than raw Unicode/ASCII approximations."
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn prepare_agent_turn(
        &self,
        sink: AiEventSink,
        db: DatabaseState,
        watcher: Option<WorkspaceWatcherState>,
        lsp: Option<LspManagerState>,
        notebook: Option<NotebookManagerState>,
        req: SendAgentPromptRequest,
        diagnostics_summary: Option<String>,
    ) -> Result<PreparedAgentTurn, String> {
        let api_key = self.credentials.load_gemini_api_key().ok_or_else(|| {
            "SUTRA AI API key is not configured. Open Agent Settings to save your API key."
                .to_string()
        })?;

        let settings = Self::load_settings(&db);
        let bound_ws: Option<String> = match req
            .workspace_root
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => Some(validate_workspace_root(raw)?.to_string_lossy().into_owned()),
            None => None,
        };
        {
            let mut active_guard = self
                .active_workspace_root
                .lock()
                .map_err(|_| "Workspace lock poisoned".to_string())?;
            match (&*active_guard, &bound_ws) {
                (Some(active), Some(bound)) => {
                    if normalize_cmp_path(Path::new(active)) != normalize_cmp_path(Path::new(bound))
                    {
                        return Err(format!(
                            "Prompt rejected: active workspace is '{}' rather than '{}'.",
                            active, bound
                        ));
                    }
                }
                (None, Some(bound)) => {
                    *active_guard = Some(bound.clone());
                }
                _ => {}
            }
        }
        let scope = bound_ws.clone().unwrap_or_else(|| "__global__".to_string());
        let model = match req
            .model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(m) => m.to_string(),
            None => {
                if settings.model.trim().is_empty() {
                    DEFAULT_GEMINI_MODEL.to_string()
                } else {
                    settings.model.trim().to_string()
                }
            }
        };
        let thinking_level = req.thinking_level.unwrap_or(settings.thinking_level);
        let now = unix_now();

        let (mut conversation, is_new_conv) = if let Some(ref cid) = req.conversation_id {
            if let Some(existing) = db.load_ai_conversation(cid)? {
                (existing, false)
            } else {
                let title: String = req.prompt.chars().take(54).collect();
                (
                    AiConversationRecord {
                        id: cid.clone(),
                        workspace_scope: scope.clone(),
                        title: if title.trim().is_empty() {
                            "New SUTRA Agent Task".to_string()
                        } else {
                            title
                        },
                        model: model.clone(),
                        thinking_level: thinking_level.as_str().to_string(),
                        last_interaction_id: None,
                        created_at: now,
                        updated_at: now,
                    },
                    true,
                )
            }
        } else {
            let cid = format!("conv-{}", Uuid::new_v4());
            let title: String = req.prompt.chars().take(54).collect();
            (
                AiConversationRecord {
                    id: cid,
                    workspace_scope: scope.clone(),
                    title: if title.trim().is_empty() {
                        "New SUTRA Agent Task".to_string()
                    } else {
                        title
                    },
                    model: model.clone(),
                    thinking_level: thinking_level.as_str().to_string(),
                    last_interaction_id: None,
                    created_at: now,
                    updated_at: now,
                },
                true,
            )
        };
        conversation.model = model.clone();
        conversation.thinking_level = thinking_level.as_str().to_string();
        conversation.updated_at = now;
        db.upsert_ai_conversation(&conversation)?;

        let user_msg = AiMessageRecord {
            id: format!("msg-{}", Uuid::new_v4()),
            conversation_id: conversation.id.clone(),
            role: "user".to_string(),
            content: req.prompt.clone(),
            thinking_summary: None,
            interaction_id: None,
            attachments_json: serde_json::to_string(&req.attachments)
                .unwrap_or_else(|_| "[]".to_string()),
            status: "completed".to_string(),
            created_at: now,
        };
        db.upsert_ai_message(&user_msg)?;

        let task_id = format!("task-{}", Uuid::new_v4());
        let task = AiTaskRecord {
            id: task_id.clone(),
            conversation_id: conversation.id.clone(),
            goal: req.prompt.clone(),
            status: TaskRunStatus::Planning.as_str().to_string(),
            plan_title: None,
            error_message: None,
            tool_call_count: 0,
            started_at: now,
            completed_at: None,
            updated_at: now,
        };
        db.upsert_ai_task(&task)?;

        let cancel_flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.active_cancels.lock() {
            guard.insert(task_id.clone(), Arc::clone(&cancel_flag));
        }
        if let Ok(mut tw_guard) = self.task_workspaces.lock() {
            tw_guard.insert(task_id.clone(), bound_ws.clone());
        }

        sink.emit_run(AgentRunEvent {
            conversation_id: conversation.id.clone(),
            task_id: task_id.clone(),
            status: TaskRunStatus::Planning,
            phase_label: "Accepted prompt — preparing context...".to_string(),
            error_message: None,
            tool_call_count: 0,
        });

        Ok(PreparedAgentTurn {
            sink,
            db,
            watcher,
            lsp,
            notebook,
            req,
            diagnostics_summary,
            api_key,
            settings,
            bound_ws,
            scope,
            model,
            thinking_level,
            conversation,
            is_new_conv,
            task,
            cancel_flag,
        })
    }

    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub async fn run_agent_turn_async(
        &self,
        sink: AiEventSink,
        db: DatabaseState,
        watcher: Option<WorkspaceWatcherState>,
        lsp: Option<LspManagerState>,
        notebook: Option<NotebookManagerState>,
        req: SendAgentPromptRequest,
        diagnostics_summary: Option<String>,
    ) -> Result<(AiConversationRecord, AiTaskRecord), String> {
        let prepared =
            self.prepare_agent_turn(sink, db, watcher, lsp, notebook, req, diagnostics_summary)?;
        self.execute_prepared_agent_turn(prepared).await
    }

    pub async fn execute_prepared_agent_turn(
        &self,
        prepared: PreparedAgentTurn,
    ) -> Result<(AiConversationRecord, AiTaskRecord), String> {
        let PreparedAgentTurn {
            sink,
            db,
            watcher,
            lsp,
            notebook,
            req,
            diagnostics_summary,
            api_key,
            settings,
            bound_ws,
            scope,
            model,
            thinking_level,
            mut conversation,
            is_new_conv,
            mut task,
            cancel_flag,
        } = prepared;
        let task_id = task.id.clone();

        let emit_run = |status: TaskRunStatus, label: &str, err: Option<String>, count: usize| {
            sink.emit_run(AgentRunEvent {
                conversation_id: conversation.id.clone(),
                task_id: task_id.clone(),
                status,
                phase_label: label.to_string(),
                error_message: err,
                tool_call_count: count,
            });
        };

        emit_run(
            TaskRunStatus::Planning,
            "Scanning workspace context...",
            None,
            0,
        );

        let extra_roots = db.list_ai_workspace_roots(&scope).unwrap_or_default();
        let ws_ctx_root = req.workspace_root.clone();
        let ctx_attachments = req.attachments.clone();
        let ctx_active_file = req.active_file_path.clone();
        let ctx_selected = req.selected_text.clone();
        let ctx_diag = diagnostics_summary.clone();
        let ctx_budget = settings.context_budget_chars;
        let ctx_sensitive = settings.extra_sensitive_patterns.clone();

        let (ctx_text, _preview) = tokio::task::spawn_blocking(move || {
            let git_summary = ws_ctx_root.as_deref().and_then(|ws| {
                get_repository_status(ws)
                    .ok()
                    .filter(|st| st.is_repository)
                    .map(|st| {
                        format!(
                            "Branch: {} (ahead {}, behind {}), {} changed file(s)",
                            st.current_branch.as_deref().unwrap_or("(detached)"),
                            st.ahead,
                            st.behind,
                            st.changes.len()
                        )
                    })
            });

            build_budgeted_context(
                ws_ctx_root.as_deref().map(Path::new),
                &extra_roots,
                &ctx_attachments,
                ctx_active_file.as_deref(),
                ctx_selected.as_deref(),
                git_summary.as_deref(),
                ctx_diag.as_deref(),
                ctx_budget,
                &ctx_sensitive,
            )
        })
        .await
        .map_err(|err| format!("Context builder task failed: {err}"))?;

        let ctx_chars = ctx_text.chars().count();
        if ctx_chars > 0 {
            emit_run(
                TaskRunStatus::Planning,
                &format!("Context ready ({ctx_chars} chars) — starting turn..."),
                None,
                0,
            );
        }

        let mut composed_prompt = String::new();
        if !ctx_text.is_empty() {
            composed_prompt.push_str("## Workspace Context\n");
            composed_prompt.push_str(&ctx_text);
            composed_prompt.push_str("\n\n");
        }
        if let Some(ref ed) = req.active_editor_context {
            let ed_rel =
                ed.relative_path
                    .clone()
                    .unwrap_or_else(|| match (&bound_ws, &ed.file_path) {
                        (Some(ws), Some(fp)) => to_workspace_relative(Path::new(ws), Path::new(fp)),
                        (_, Some(fp)) => fp.clone(),
                        _ => "untitled".to_string(),
                    });
            composed_prompt.push_str("## Active CodeMirror 6 Editor Buffer (Authoritative)\n");
            composed_prompt.push_str(&format!(
                "- File: `{}` (documentId: `{}`, version: {}, language: `{}`)\n\
                 - State: dirty={}, readOnly={}, isNotebook={}\n\
                 - Cursor: line {}, column {}\n\
                 - Selection: hasSelection={}, range={}..{}\n",
                ed_rel,
                ed.document_id,
                ed.version,
                ed.language,
                ed.is_dirty,
                ed.is_read_only,
                ed.is_notebook,
                ed.cursor_line,
                ed.cursor_column,
                ed.has_selection,
                ed.selection_start_offset,
                ed.selection_end_offset,
            ));
            if ed.has_selection && !ed.selected_text.is_empty() {
                let capped_sel: String = ed.selected_text.chars().take(4_000).collect();
                composed_prompt.push_str(&format!("Selected text:\n```\n{capped_sel}\n```\n"));
            }
            if !ed.content.is_empty() {
                let capped_buf: String = ed.content.chars().take(16_000).collect();
                composed_prompt.push_str(&format!(
                    "Live editor buffer:\n```{}\n{capped_buf}\n```\n",
                    ed.language
                ));
            }
            composed_prompt.push('\n');
        }
        // If resuming a restored conversation after app restart cleanly without remote interaction ID,
        // or fallback context is needed, attach brief recent local turns when `last_interaction_id` is None
        if !is_new_conv && conversation.last_interaction_id.is_none() {
            if let Ok(past) = db.list_ai_messages(&conversation.id) {
                let tail: Vec<String> = past
                    .iter()
                    .rev()
                    .skip(1)
                    .take(6)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .map(|m| {
                        format!(
                            "[{}]: {}",
                            m.role,
                            m.content.chars().take(1200).collect::<String>()
                        )
                    })
                    .collect();
                if !tail.is_empty() {
                    composed_prompt.push_str("## Prior Local Conversation History\n");
                    composed_prompt.push_str(&tail.join("\n"));
                    composed_prompt.push_str("\n\n");
                }
            }
        }
        composed_prompt.push_str("## User Request\n");
        composed_prompt.push_str(&req.prompt);

        let has_nb_kernels = notebook
            .as_ref()
            .map(|n| !n.snapshot_kernel_states().is_empty())
            .unwrap_or(false);
        let tools = list_tool_definitions(bound_ws.is_some(), has_nb_kernels);
        let sys_instruction =
            self.build_system_instruction(bound_ws.is_some(), bound_ws.as_deref());
        let explicit_editor_auth = editor_tools::detect_explicit_editor_auth(&req.prompt);
        let mut direct_editor_op_consumed = false;

        let check_workspace_still_active = || -> Result<(), String> {
            let current = self.active_workspace_snapshot();
            match (&bound_ws, &current) {
                (Some(bound), Some(cur)) => {
                    if normalize_cmp_path(Path::new(bound)) != normalize_cmp_path(Path::new(&cur)) {
                        return Err(
                            "Active workspace switched while task was running; stale task aborted."
                                .to_string(),
                        );
                    }
                }
                (Some(_), None) => {
                    return Err(
                        "Active workspace closed while task was running; stale task aborted."
                            .to_string(),
                    );
                }
                _ => {}
            }
            Ok(())
        };

        let run_started = Instant::now();
        let max_duration = Duration::from_secs(settings.max_duration_secs.clamp(30, 3600));
        let max_tool_calls = settings.max_tool_calls.clamp(1, 100);

        let mut next_input = ProviderTurnInput::Text(composed_prompt);
        let mut prev_interaction_id = conversation.last_interaction_id.clone();
        let mut tool_call_count = 0usize;
        let mut last_call_signature: Option<String> = None;
        let mut repeat_signature_count = 0usize;
        let mut validation_failures_by_sig: HashMap<String, usize> = HashMap::new();
        let mut last_plan_signature: Option<String> = None;
        let mut assistant_final_text = String::new();
        let mut final_error: Option<String> = None;
        let mut cancelled_by_user = false;

        let mut turn_index = 0usize;

        'agent_loop: loop {
            turn_index += 1;
            if cancel_flag.load(Ordering::Relaxed) {
                cancelled_by_user = true;
                break 'agent_loop;
            }
            if let Err(ws_err) = check_workspace_still_active() {
                final_error = Some(ws_err);
                break 'agent_loop;
            }
            if run_started.elapsed() > max_duration {
                final_error = Some(format!(
                    "Task exceeded maximum execution duration ({}s).",
                    settings.max_duration_secs
                ));
                break 'agent_loop;
            }

            let model_phase = if turn_index == 1 {
                "Thinking...".to_string()
            } else {
                format!("Analyzing results (step {turn_index})...")
            };
            emit_run(
                TaskRunStatus::AwaitingModel,
                &model_phase,
                None,
                tool_call_count,
            );

            let msg_id = format!("msg-{}", Uuid::new_v4());
            let sink_stream = sink.clone();
            let conv_id_clone = conversation.id.clone();
            let tid_clone = task_id.clone();
            let mid_clone = msg_id.clone();

            let on_delta = Arc::new(move |delta: ProviderStreamDelta| match delta {
                ProviderStreamDelta::Text(txt) => {
                    sink_stream.emit_stream(AgentStreamEvent {
                        conversation_id: conv_id_clone.clone(),
                        task_id: tid_clone.clone(),
                        message_id: mid_clone.clone(),
                        kind: "text_delta".to_string(),
                        delta: txt,
                    });
                }
                ProviderStreamDelta::Thought(th) => {
                    sink_stream.emit_stream(AgentStreamEvent {
                        conversation_id: conv_id_clone.clone(),
                        task_id: tid_clone.clone(),
                        message_id: mid_clone.clone(),
                        kind: "thought_delta".to_string(),
                        delta: th,
                    });
                }
            });

            let turn_res: Result<ProviderTurnResponse, String> = self
                .provider
                .execute_turn_streaming(
                    &api_key,
                    ProviderTurnRequest {
                        model: model.clone(),
                        thinking_level,
                        system_instruction: sys_instruction.clone(),
                        previous_interaction_id: prev_interaction_id.clone(),
                        input: next_input.clone(),
                        tools: tools.clone(),
                        request_timeout_secs: settings.request_timeout_secs,
                        max_retries: settings.max_retries,
                    },
                    Arc::clone(&cancel_flag),
                    on_delta,
                )
                .await;

            let resp = match turn_res {
                Ok(r) => r,
                Err(err) => {
                    if cancel_flag.load(Ordering::Relaxed) {
                        cancelled_by_user = true;
                    } else {
                        let clean = redact_sensitive_text(&err, Some(&api_key));
                        final_error = Some(clean);
                    }
                    break 'agent_loop;
                }
            };

            if let Some(ref iid) = resp.interaction_id {
                prev_interaction_id = Some(iid.clone());
                conversation.last_interaction_id = Some(iid.clone());
                conversation.updated_at = unix_now();
                let _ = db.upsert_ai_conversation(&conversation);
            }

            let _ = db.insert_ai_usage_record(&AiUsageRecord {
                id: format!("use-{}", Uuid::new_v4()),
                conversation_id: conversation.id.clone(),
                task_id: task_id.clone(),
                interaction_id: resp.interaction_id.clone(),
                model: model.clone(),
                thinking_level: thinking_level.as_str().to_string(),
                input_tokens: resp.usage.input_tokens,
                output_tokens: resp.usage.output_tokens,
                cached_tokens: resp.usage.cached_tokens,
                thought_tokens: resp.usage.thought_tokens,
                created_at: unix_now(),
            });
            if let Ok(summary) = db.get_ai_usage_summary(Some(&conversation.id)) {
                sink.emit_usage(AgentUsageUpdatedEvent {
                    conversation_id: conversation.id.clone(),
                    summary,
                });
            }

            if !resp.text.is_empty() || resp.thinking_summary.is_some() {
                if !resp.text.is_empty() {
                    if !assistant_final_text.is_empty() && !assistant_final_text.ends_with('\n') {
                        assistant_final_text.push('\n');
                    }
                    assistant_final_text.push_str(&resp.text);
                }
                let assistant_msg = AiMessageRecord {
                    id: msg_id.clone(),
                    conversation_id: conversation.id.clone(),
                    role: "assistant".to_string(),
                    content: resp.text.clone(),
                    thinking_summary: resp.thinking_summary.clone(),
                    interaction_id: resp.interaction_id.clone(),
                    attachments_json: "[]".to_string(),
                    status: "completed".to_string(),
                    created_at: unix_now(),
                };
                let _ = db.upsert_ai_message(&assistant_msg);
                sink.emit_stream(AgentStreamEvent {
                    conversation_id: conversation.id.clone(),
                    task_id: task_id.clone(),
                    message_id: msg_id,
                    kind: "message_done".to_string(),
                    delta: String::new(),
                });
            }

            if resp.status == "failed" && resp.function_calls.is_empty() {
                final_error = Some("Provider interaction ended with failed status.".to_string());
                break 'agent_loop;
            }

            if resp.function_calls.is_empty() {
                break 'agent_loop;
            }

            let mut fn_results: Vec<ProviderFunctionResult> = Vec::new();
            let remembered_rules = db.list_ai_permission_rules(&scope).unwrap_or_default();
            let latest_roots = db.list_ai_workspace_roots(&scope).unwrap_or_default();

            for call in resp.function_calls {
                if cancel_flag.load(Ordering::Relaxed) {
                    cancelled_by_user = true;
                    break 'agent_loop;
                }
                if let Err(ws_err) = check_workspace_still_active() {
                    final_error = Some(ws_err);
                    break 'agent_loop;
                }
                if tool_call_count >= max_tool_calls {
                    final_error = Some(format!(
                        "Stopped safely after reaching max tool-call limit ({max_tool_calls})."
                    ));
                    break 'agent_loop;
                }

                // Loop detection on consecutive identical calls
                let sig = format!("{}:{}", call.name, call.arguments);
                if last_call_signature.as_ref() == Some(&sig) {
                    repeat_signature_count += 1;
                    if repeat_signature_count >= 3 {
                        final_error = Some(format!(
                            "Loop guard triggered: tool '{}' was invoked repeatedly with identical arguments.",
                            call.name
                        ));
                        break 'agent_loop;
                    }
                } else {
                    last_call_signature = Some(sig);
                    repeat_signature_count = 1;
                }

                tool_call_count += 1;
                let call_started = Instant::now();
                let start_ts = unix_now();
                let tc_id = call.call_id.clone();

                let mut tc_record = AiToolCallRecord {
                    id: tc_id.clone(),
                    task_id: task_id.clone(),
                    conversation_id: conversation.id.clone(),
                    tool_name: call.name.clone(),
                    arguments_json: serde_json::to_string(&call.arguments)
                        .unwrap_or_else(|_| "{}".to_string()),
                    permission_status: "checking".to_string(),
                    execution_status: "running".to_string(),
                    result_summary: None,
                    result_json: None,
                    error_message: None,
                    duration_ms: 0,
                    started_at: start_ts,
                    completed_at: None,
                };
                let _ = db.upsert_ai_tool_call(&tc_record);
                sink.emit_tool(tc_record.clone());

                let prep = {
                    let exec_ctx = ToolExecContext {
                        workspace_root: bound_ws.as_deref(),
                        task_id: &task_id,
                        conversation_id: &conversation.id,
                        tool_call_id: &tc_id,
                        settings: &settings,
                        extra_roots: &latest_roots,
                        remembered_rules: &remembered_rules,
                        allow_sensitive_override: false,
                        diagnostics_summary: diagnostics_summary.as_deref(),
                        active_editor_context: req.active_editor_context.as_ref(),
                        explicit_editor_auth: Some(&explicit_editor_auth),
                        direct_editor_op_consumed,
                        db: Some(&db),
                        watcher: watcher.as_ref(),
                        lsp: lsp.as_ref(),
                        notebook: notebook.as_ref(),
                        terminal_runner: Some(&self.terminal_runner),
                        cancel_flag: &cancel_flag,
                    };
                    prepare_tool_invocation(&call.name, &call.arguments, &exec_ctx)
                };

                let action = match prep {
                    Ok(a) => a,
                    Err(err_msg) => {
                        let clean_err = redact_sensitive_text(&err_msg, Some(&api_key));
                        let fail_sig = format!("{}:{}", call.name, call.arguments);
                        let fail_count = {
                            let entry = validation_failures_by_sig.entry(fail_sig).or_insert(0);
                            *entry += 1;
                            *entry
                        };

                        tc_record.permission_status = "invalid_args".to_string();
                        tc_record.execution_status = "error".to_string();
                        tc_record.error_message = Some(clean_err.clone());
                        tc_record.result_summary = Some(format!("Invalid args: {clean_err}"));
                        tc_record.duration_ms = call_started.elapsed().as_millis() as i64;
                        tc_record.completed_at = Some(unix_now());
                        let _ = db.upsert_ai_tool_call(&tc_record);
                        sink.emit_tool(tc_record);

                        // Allow one bounded self-correction retry; stop cleanly if the model repeats
                        // the exact same invalid invocation so it cannot spin indefinitely.
                        if fail_count >= 2 {
                            final_error = Some(format!(
                                "Stopped tool loop: '{}' repeatedly received invalid arguments ({}).",
                                call.name, clean_err
                            ));
                            break 'agent_loop;
                        }

                        fn_results.push(ProviderFunctionResult {
                            call_id: call.call_id,
                            name: call.name.clone(),
                            result: json!({
                                "ok": false,
                                "validationError": clean_err,
                                "tool": call.name,
                                "retryAllowed": true,
                                "hint": "Provide valid required arguments matching the tool schema, or answer the user directly without calling this tool."
                            }),
                            is_error: true,
                        });
                        continue;
                    }
                };

                if let PreparedToolAction::UpdatePlan { plan_title, steps } = action {
                    let plan_sig =
                        serde_json::to_string(&(&plan_title, &steps)).unwrap_or_default();
                    let unchanged = last_plan_signature.as_ref() == Some(&plan_sig);
                    if !unchanged {
                        last_plan_signature = Some(plan_sig);
                        let step_recs: Vec<AiTaskStepRecord> = steps
                            .iter()
                            .enumerate()
                            .map(|(i, s)| AiTaskStepRecord {
                                task_id: task_id.clone(),
                                step_index: i as i64,
                                title: s.title.clone(),
                                status: s.status.clone(),
                                details: s.details.clone(),
                            })
                            .collect();
                        task.plan_title = Some(plan_title.clone());
                        let _ = db.upsert_ai_task(&task);
                        let _ = db.replace_ai_task_steps(&task_id, &step_recs);
                        sink.emit_plan(AgentTaskPlanEvent {
                            conversation_id: conversation.id.clone(),
                            task_id: task_id.clone(),
                            plan_title,
                            steps,
                        });
                    }

                    tc_record.permission_status = "auto_allowed".to_string();
                    tc_record.execution_status = "completed".to_string();
                    tc_record.result_summary = Some(if unchanged {
                        "Task plan unchanged".to_string()
                    } else {
                        "Updated task plan".to_string()
                    });
                    tc_record.completed_at = Some(unix_now());
                    tc_record.duration_ms = call_started.elapsed().as_millis() as i64;
                    let _ = db.upsert_ai_tool_call(&tc_record);
                    sink.emit_tool(tc_record);

                    fn_results.push(ProviderFunctionResult {
                        call_id: call.call_id,
                        name: call.name,
                        result: if unchanged {
                            json!({
                                "updated": true,
                                "unchanged": true,
                                "note": "Plan already reflects these exact steps; do not call update_task_plan again unless steps change."
                            })
                        } else {
                            json!({ "updated": true })
                        },
                        is_error: false,
                    });
                    continue;
                }

                let (
                    pending_patch,
                    pending_command,
                    pending_editor_op,
                    one_time_editor,
                    allow_sensitive,
                ) = match action {
                    PreparedToolAction::AutoExecute => {
                        tc_record.permission_status = "auto_allowed".to_string();
                        (None, None, None, false, false)
                    }
                    PreparedToolAction::ExecuteEditorOp {
                        editor_op,
                        one_time_explicit,
                    } => {
                        tc_record.permission_status = "explicit_prompt_allowed".to_string();
                        (None, None, Some(*editor_op), one_time_explicit, false)
                    }
                    PreparedToolAction::RequiresApproval {
                        approval,
                        pending_patch,
                        pending_command,
                        pending_editor_op,
                    } => {
                        tc_record.permission_status = "awaiting_approval".to_string();
                        tc_record.execution_status = "awaiting_approval".to_string();
                        let _ = db.upsert_ai_tool_call(&tc_record);
                        sink.emit_tool(tc_record.clone());

                        let preview_json = serde_json::to_string(&json!({
                            "diffPreview": approval.diff_preview,
                            "commandPreview": approval.command_preview,
                        }))
                        .unwrap_or_else(|_| "{}".to_string());

                        let mut apr_rec = AiApprovalRecord {
                            id: approval.approval_id.clone(),
                            task_id: task_id.clone(),
                            tool_call_id: tc_id.clone(),
                            operation_kind: approval.operation_kind.clone(),
                            target_resource: approval.target_resource.clone(),
                            reason: approval.reason.clone(),
                            impact: approval.impact.clone(),
                            reversible: approval.reversible,
                            preview_json,
                            decision: "pending".to_string(),
                            remember_scope: None,
                            created_at: unix_now(),
                            decided_at: None,
                        };
                        let _ = db.upsert_ai_approval(&apr_rec);

                        let (apr_tx, apr_rx) = oneshot::channel::<ApprovalDecision>();
                        if let Ok(mut guard) = self.pending_approvals.lock() {
                            guard.insert(approval.approval_id.clone(), apr_tx);
                        }

                        task.status = TaskRunStatus::AwaitingApproval.as_str().to_string();
                        task.updated_at = unix_now();
                        let _ = db.upsert_ai_task(&task);
                        emit_run(
                            TaskRunStatus::AwaitingApproval,
                            &format!("Awaiting approval: {}", approval.operation_kind),
                            None,
                            tool_call_count,
                        );
                        sink.emit_approval((*approval).clone());

                        let decision = apr_rx.await.unwrap_or(ApprovalDecision::CancelTask);

                        apr_rec.decision = match decision {
                            ApprovalDecision::ApproveOnce => "approve_once",
                            ApprovalDecision::RememberScoped => "remember_scoped",
                            ApprovalDecision::Reject => "reject",
                            ApprovalDecision::CancelTask => "cancel_task",
                        }
                        .to_string();
                        apr_rec.decided_at = Some(unix_now());
                        let _ = db.upsert_ai_approval(&apr_rec);

                        match decision {
                            ApprovalDecision::CancelTask => {
                                cancelled_by_user = true;
                                tc_record.permission_status = "cancelled".to_string();
                                tc_record.execution_status = "cancelled".to_string();
                                let _ = db.upsert_ai_tool_call(&tc_record);
                                sink.emit_tool(tc_record);
                                break 'agent_loop;
                            }
                            ApprovalDecision::Reject => {
                                tc_record.permission_status = "rejected".to_string();
                                tc_record.execution_status = "rejected".to_string();
                                tc_record.result_summary = Some("Rejected by user".to_string());
                                tc_record.duration_ms = call_started.elapsed().as_millis() as i64;
                                tc_record.completed_at = Some(unix_now());
                                let _ = db.upsert_ai_tool_call(&tc_record);
                                sink.emit_tool(tc_record);
                                fn_results.push(ProviderFunctionResult {
                                    call_id: call.call_id,
                                    name: call.name,
                                    result: json!({
                                        "rejected": true,
                                        "message": "User rejected this operation. Do not retry identical operation without adjustment."
                                    }),
                                    is_error: true,
                                });
                                continue;
                            }
                            ApprovalDecision::RememberScoped => {
                                if approval.can_remember {
                                    let _ = db.save_ai_permission_rule(&AiPermissionRuleRecord {
                                        id: format!("rule-{}", Uuid::new_v4()),
                                        workspace_scope: scope.clone(),
                                        category: approval.category.as_str().to_string(),
                                        target_pattern: approval.target_resource.clone(),
                                        decision: "allow".to_string(),
                                        created_at: unix_now(),
                                    });
                                }
                                tc_record.permission_status = "approved".to_string();
                            }
                            ApprovalDecision::ApproveOnce => {
                                tc_record.permission_status = "approved".to_string();
                            }
                        }

                        (
                            pending_patch.map(|p| *p),
                            pending_command,
                            pending_editor_op.map(|op| *op),
                            false,
                            false,
                        )
                    }
                    PreparedToolAction::UpdatePlan { .. } => unreachable!(),
                };

                if let Err(ws_err) = check_workspace_still_active() {
                    final_error = Some(ws_err);
                    break 'agent_loop;
                }

                let exec_status_enum = if matches!(
                    call.name.as_str(),
                    "run_tests" | "run_build" | "run_lint" | "run_typecheck"
                ) {
                    TaskRunStatus::Verifying
                } else {
                    TaskRunStatus::Executing
                };
                emit_run(
                    exec_status_enum,
                    &format_tool_phase_label(&call.name, &call.arguments),
                    None,
                    tool_call_count,
                );

                let exec_res: Result<Value, String> = if let Some(ed_op) = pending_editor_op {
                    let res = self
                        .dispatch_editor_op(
                            &sink,
                            &db,
                            &conversation.id,
                            &task_id,
                            bound_ws.as_deref(),
                            &cancel_flag,
                            ed_op,
                        )
                        .await;
                    if one_time_editor && res.is_ok() {
                        direct_editor_op_consumed = true;
                    }
                    res
                } else {
                    // Run tool in blocking worker so Tokio async runtime remains responsive
                    let tool_name_run = call.name.clone();
                    let args_run = call.arguments.clone();
                    let ws_run = bound_ws.clone();
                    let tid_run = task_id.clone();
                    let cid_run = conversation.id.clone();
                    let tcid_run = tc_id.clone();
                    let settings_run = settings.clone();
                    let roots_run = latest_roots.clone();
                    let rules_run = remembered_rules.clone();
                    let diag_run = diagnostics_summary.clone();
                    let editor_ctx_run = req.active_editor_context.clone();
                    let explicit_auth_run = explicit_editor_auth.clone();
                    let consumed_run = direct_editor_op_consumed;
                    let db_run = db.clone();
                    let watcher_run = watcher.clone();
                    let lsp_run = lsp.clone();
                    let nb_run = notebook.clone();
                    let sink_run = sink.clone();
                    let cancel_run = Arc::clone(&cancel_flag);
                    let runner_run = self.terminal_runner.clone();
                    tokio::task::spawn_blocking(move || {
                        let ctx = ToolExecContext {
                            workspace_root: ws_run.as_deref(),
                            task_id: &tid_run,
                            conversation_id: &cid_run,
                            tool_call_id: &tcid_run,
                            settings: &settings_run,
                            extra_roots: &roots_run,
                            remembered_rules: &rules_run,
                            allow_sensitive_override: allow_sensitive,
                            diagnostics_summary: diag_run.as_deref(),
                            active_editor_context: editor_ctx_run.as_ref(),
                            explicit_editor_auth: Some(&explicit_auth_run),
                            direct_editor_op_consumed: consumed_run,
                            db: Some(&db_run),
                            watcher: watcher_run.as_ref(),
                            lsp: lsp_run.as_ref(),
                            notebook: nb_run.as_ref(),
                            terminal_runner: Some(&runner_run),
                            cancel_flag: &cancel_run,
                        };
                        execute_prepared_tool(
                            &tool_name_run,
                            &args_run,
                            pending_patch.as_ref(),
                            pending_command.as_ref(),
                            &ctx,
                            move |ev| sink_run.emit_terminal(ev),
                        )
                    })
                    .await
                    .map_err(|err| format!("Tool worker panic: {err}"))?
                };

                let dur_ms = call_started.elapsed().as_millis() as i64;
                tc_record.duration_ms = dur_ms;
                tc_record.completed_at = Some(unix_now());

                match exec_res {
                    Ok(val) => {
                        if call.name == "create_editor_content"
                            && val.get("applied").and_then(|v| v.as_bool()) == Some(true)
                        {
                            if let Some(ws_str) = bound_ws.as_deref() {
                                sink.emit_editor_op(EditorOpRequestEvent {
                                    request_id: format!("edopen-{}", Uuid::new_v4()),
                                    task_id: task_id.clone(),
                                    workspace_root: ws_str.to_string(),
                                    operation: "open_created_file".to_string(),
                                    target_document_id: None,
                                    expected_version: None,
                                    target_file_path: val
                                        .get("filePath")
                                        .and_then(|v| v.as_str())
                                        .map(ToString::to_string),
                                    relative_path: val
                                        .get("relativePath")
                                        .and_then(|v| v.as_str())
                                        .map(ToString::to_string),
                                    content: None,
                                    target_text: None,
                                    replacement_text: None,
                                    start_line: None,
                                    end_line: None,
                                    language: call
                                        .arguments
                                        .get("language")
                                        .and_then(|v| v.as_str())
                                        .map(ToString::to_string),
                                    description: None,
                                });
                            }
                        }
                        let clean_str = redact_sensitive_text(
                            &serde_json::to_string(&val).unwrap_or_default(),
                            Some(&api_key),
                        );
                        let capped_json: String = clean_str.chars().take(48_000).collect();
                        let summary = summarize_tool_result(&call.name, &val);
                        tc_record.execution_status = "completed".to_string();
                        tc_record.result_summary = Some(summary);
                        tc_record.result_json = Some(capped_json);
                        let _ = db.upsert_ai_tool_call(&tc_record);
                        sink.emit_tool(tc_record);

                        // If change journal was inserted, notify frontend UI live
                        if let Some(jid) = val.get("journalId").and_then(|v| v.as_str()) {
                            if let Ok(Some(entry)) = db.load_ai_change_journal_entry(jid) {
                                sink.emit_journal(AgentJournalUpdatedEvent {
                                    conversation_id: conversation.id.clone(),
                                    task_id: task_id.clone(),
                                    entry,
                                });
                            }
                        }

                        fn_results.push(ProviderFunctionResult {
                            call_id: call.call_id,
                            name: call.name,
                            result: val,
                            is_error: false,
                        });
                    }
                    Err(err_msg) => {
                        let clean_err = redact_sensitive_text(&err_msg, Some(&api_key));
                        tc_record.execution_status = "error".to_string();
                        tc_record.error_message = Some(clean_err.clone());
                        tc_record.result_summary = Some(format!("Failed: {clean_err}"));
                        let _ = db.upsert_ai_tool_call(&tc_record);
                        sink.emit_tool(tc_record);

                        fn_results.push(ProviderFunctionResult {
                            call_id: call.call_id,
                            name: call.name,
                            result: json!({ "error": clean_err }),
                            is_error: true,
                        });
                    }
                }
            }

            next_input = ProviderTurnInput::FunctionResults(fn_results);
        }

        if let Ok(mut guard) = self.active_cancels.lock() {
            guard.remove(&task_id);
        }
        if let Ok(mut tw_guard) = self.task_workspaces.lock() {
            tw_guard.remove(&task_id);
        }

        let final_status = if cancelled_by_user {
            TaskRunStatus::Cancelled
        } else if final_error.is_some() {
            TaskRunStatus::Failed
        } else {
            TaskRunStatus::Completed
        };

        if let Some(ref err_text) = final_error {
            let recovery_msg_id = format!("msg-{}", Uuid::new_v4());
            let notice_content = format!(
                "**Run stopped cleanly**\n\n{}\n\nYou can send another message or rephrase your request in this conversation to retry.",
                err_text
            );
            let _ = db.upsert_ai_message(&AiMessageRecord {
                id: recovery_msg_id.clone(),
                conversation_id: conversation.id.clone(),
                role: "assistant".to_string(),
                content: notice_content.clone(),
                thinking_summary: None,
                interaction_id: conversation.last_interaction_id.clone(),
                attachments_json: "[]".to_string(),
                status: "failed".to_string(),
                created_at: unix_now(),
            });
            sink.emit_stream(AgentStreamEvent {
                conversation_id: conversation.id.clone(),
                task_id: task_id.clone(),
                message_id: recovery_msg_id,
                kind: "message_done".to_string(),
                delta: String::new(),
            });
        }

        task.status = final_status.as_str().to_string();
        task.error_message = final_error.clone();
        task.tool_call_count = tool_call_count as i64;
        task.completed_at = Some(unix_now());
        task.updated_at = unix_now();
        let _ = db.upsert_ai_task(&task);

        emit_run(
            final_status,
            match final_status {
                TaskRunStatus::Completed => "Completed",
                TaskRunStatus::Cancelled => "Cancelled",
                _ => "Failed",
            },
            final_error,
            tool_call_count,
        );

        Ok((conversation, task))
    }
}

fn format_tool_phase_label(tool_name: &str, args: &Value) -> String {
    let target = args
        .get("path")
        .or_else(|| args.get("filePath"))
        .or_else(|| args.get("file_path"))
        .or_else(|| args.get("target"))
        .or_else(|| args.get("command"))
        .or_else(|| args.get("pattern"))
        .or_else(|| args.get("query"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let short_target = target.map(|raw| {
        let single_line: String = raw
            .chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .take(48)
            .collect();
        if raw.chars().count() > 48 {
            format!("{single_line}...")
        } else {
            single_line
        }
    });

    match (tool_name, short_target) {
        ("read_file" | "read_file_range", Some(t)) => format!("Reading {t}..."),
        ("search_files", Some(t)) => format!("Searching files matching {t}..."),
        ("search_code", Some(t)) => format!("Searching code for {t}..."),
        ("list_files" | "list_directory", Some(t)) => format!("Listing {t}..."),
        ("run_command", Some(t)) => format!("Running `{t}`..."),
        ("run_tests", _) => "Verifying tests...".to_string(),
        ("run_build", _) => "Verifying build...".to_string(),
        ("run_lint", _) => "Verifying lint checks...".to_string(),
        ("run_typecheck", _) => "Verifying types...".to_string(),
        (_, Some(t)) => format!("Running {tool_name} ({t})..."),
        (_, None) => format!("Running {tool_name}..."),
    }
}

fn summarize_tool_result(tool_name: &str, val: &Value) -> String {
    match tool_name {
        "read_file" | "read_file_range" => {
            let p = val
                .get("relativePath")
                .or_else(|| val.get("path"))
                .and_then(|v| v.as_str())
                .unwrap_or("file");
            format!("Read {p}")
        }
        "search_files" | "list_files" | "list_directory" => {
            let c = val.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            format!("Found {c} item(s)")
        }
        "search_code" => {
            let c = val.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            format!("Matched {c} line(s)")
        }
        "inspect_file_metadata" | "inspect_directory_tree" | "inspect_workspace" => {
            let p = val
                .get("relativePath")
                .or_else(|| val.get("rootName"))
                .and_then(|v| v.as_str())
                .unwrap_or("workspace");
            format!("Inspected {p}")
        }
        "find_empty_directories" | "find_duplicate_filenames" => {
            let c = val.get("count").and_then(|v| v.as_u64()).unwrap_or(0);
            format!("Found {c} match(es)")
        }
        "insert_at_cursor" | "replace_selection" | "edit_active_file" => val
            .get("summary")
            .and_then(|v| v.as_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("Updated active editor ({tool_name})")),
        "create_file"
        | "create_directory"
        | "edit_file"
        | "append_file"
        | "apply_patch"
        | "delete_file"
        | "delete_directory"
        | "rename_file"
        | "move_file"
        | "create_editor_content" => {
            if let Some(s) = val.get("summary").and_then(|v| v.as_str()) {
                return s.to_string();
            }
            let op = val
                .get("operation")
                .and_then(|v| v.as_str())
                .unwrap_or("modified");
            let fp = val
                .get("relativePath")
                .or_else(|| val.get("filePath"))
                .and_then(|v| v.as_str())
                .unwrap_or("file");
            format!("{op}: {fp}")
        }
        "run_command" | "run_tests" | "run_build" | "run_lint" | "run_typecheck" => {
            let st = val
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("completed");
            let code = val.get("exitCode").and_then(|v| v.as_i64());
            match code {
                Some(c) => format!("Command {st} (exit {c})"),
                None => format!("Command {st}"),
            }
        }
        _ => format!("Completed {tool_name}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::patches::revert_journal_entry;
    use crate::ai::provider::{ProviderFuture, ProviderUsage};
    use crate::ai::types::{ThinkingLevel, ToolCallInvocation};
    use std::collections::VecDeque;
    use std::fs;
    use std::sync::Mutex;

    struct ScriptedMockProvider {
        turns: Mutex<VecDeque<ProviderTurnResponse>>,
        recorded_inputs: Mutex<Vec<ProviderTurnRequest>>,
    }

    impl ScriptedMockProvider {
        fn new(turns: Vec<ProviderTurnResponse>) -> Self {
            Self {
                turns: Mutex::new(VecDeque::from(turns)),
                recorded_inputs: Mutex::new(Vec::new()),
            }
        }
    }

    impl AiModelProvider for ScriptedMockProvider {
        fn provider_id(&self) -> &'static str {
            "mock-gemini-4-neon"
        }

        fn execute_turn_streaming<'a>(
            &'a self,
            _api_key: &'a str,
            req: ProviderTurnRequest,
            _cancel_flag: Arc<AtomicBool>,
            on_delta: Arc<dyn Fn(ProviderStreamDelta) + Send + Sync + 'a>,
        ) -> ProviderFuture<'a, ProviderTurnResponse> {
            Box::pin(async move {
                self.recorded_inputs.lock().unwrap().push(req);
                let next = self
                    .turns
                    .lock()
                    .unwrap()
                    .pop_front()
                    .ok_or_else(|| "No remaining mock turns".to_string())?;
                if let Some(ref th) = next.thinking_summary {
                    on_delta(ProviderStreamDelta::Thought(th.clone()));
                }
                if !next.text.is_empty() {
                    on_delta(ProviderStreamDelta::Text(next.text.clone()));
                }
                Ok(next)
            })
        }

        fn test_connection<'a>(
            &'a self,
            _api_key: &'a str,
            model: &'a str,
        ) -> ProviderFuture<'a, (Option<String>, String)> {
            Box::pin(async move { Ok((Some("mock-conn".to_string()), format!("OK {model}"))) })
        }
    }

    #[tokio::test]
    async fn orchestrator_end_to_end_balanced_autonomy_diff_pty_and_undo() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let ws_dir = std::env::temp_dir().join(format!("sutra-ai-orch-e2e-{nanos}"));
        fs::create_dir_all(&ws_dir).unwrap();
        let sample_file = ws_dir.join("app.txt");
        fs::write(&sample_file, "line1\nbug\nline3\n").unwrap();
        fs::write(ws_dir.join(".env"), "SECRET_TOKEN=12345").unwrap();

        let ws_str = ws_dir.to_string_lossy().into_owned();
        let db = DatabaseState::open_in_memory().unwrap();

        let provider = Arc::new(ScriptedMockProvider::new(vec![
            // Turn 1: auto-approved planning + workspace inspection
            ProviderTurnResponse {
                interaction_id: Some("int-1".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: Some("Planning workspace inspection".to_string()),
                function_calls: vec![
                    ToolCallInvocation {
                        call_id: "tc-plan".to_string(),
                        name: "update_task_plan".to_string(),
                        arguments: json!({
                            "title": "Fix app.txt and verify",
                            "steps": [
                                {"id": "s1", "title": "Inspect file", "status": "in_progress"},
                                {"id": "s2", "title": "Apply fix", "status": "pending"}
                            ]
                        }),
                    },
                    ToolCallInvocation {
                        call_id: "tc-read".to_string(),
                        name: "read_file".to_string(),
                        arguments: json!({"path": "app.txt"}),
                    },
                    // Attempt sensitive read: must be blocked safely without aborting loop
                    ToolCallInvocation {
                        call_id: "tc-env".to_string(),
                        name: "read_file".to_string(),
                        arguments: json!({"path": ".env"}),
                    },
                ],
                usage: ProviderUsage {
                    input_tokens: 50,
                    output_tokens: 20,
                    cached_tokens: 0,
                    thought_tokens: 5,
                },
            },
            // Turn 2: propose edit_file (requires user approval)
            ProviderTurnResponse {
                interaction_id: Some("int-2".to_string()),
                status: "requires_action".to_string(),
                text: "Proposing fix to app.txt".to_string(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "tc-edit".to_string(),
                    name: "edit_file".to_string(),
                    arguments: json!({
                        "path": "app.txt",
                        "target": "bug",
                        "replacement": "fixed"
                    }),
                }],
                usage: ProviderUsage {
                    input_tokens: 70,
                    output_tokens: 15,
                    cached_tokens: 10,
                    thought_tokens: 0,
                },
            },
            // Turn 3: run_command (will test reject -> then approve_once via PTY)
            ProviderTurnResponse {
                interaction_id: Some("int-3".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "tc-cmd-1".to_string(),
                    name: "run_command".to_string(),
                    arguments: json!({
                        "command": "echo SUTRA_CHECK_1",
                        "reason": "First check"
                    }),
                }],
                usage: ProviderUsage {
                    input_tokens: 30,
                    output_tokens: 10,
                    cached_tokens: 0,
                    thought_tokens: 0,
                },
            },
            // Turn 4: adjusted command after rejection
            ProviderTurnResponse {
                interaction_id: Some("int-4".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "tc-cmd-2".to_string(),
                    name: "run_command".to_string(),
                    arguments: json!({
                        "command": "echo SUTRA_AGENT_PTY_OK",
                        "reason": "Verify output via PTY"
                    }),
                }],
                usage: ProviderUsage {
                    input_tokens: 35,
                    output_tokens: 12,
                    cached_tokens: 0,
                    thought_tokens: 0,
                },
            },
            // Turn 5: Final completion
            ProviderTurnResponse {
                interaction_id: Some("int-5".to_string()),
                status: "completed".to_string(),
                text: "All edits applied and verified.".to_string(),
                thinking_summary: None,
                function_calls: vec![],
                usage: ProviderUsage {
                    input_tokens: 40,
                    output_tokens: 18,
                    cached_tokens: 5,
                    thought_tokens: 0,
                },
            },
        ]));

        let mgr = Arc::new(AiAgentManagerState::with_ephemeral_provider(
            provider.clone(),
            Some("test-key-xyz"),
        ));
        let (tx, rx) = std::sync::mpsc::channel::<AiTestEvent>();
        let sink = AiEventSink::TestChannel(tx);

        let mgr_approver = Arc::clone(&mgr);
        let approver_handle = std::thread::spawn(move || {
            let mut saw_plan = false;
            let mut saw_tool = false;
            let mut saw_stream = false;
            let mut saw_journal = false;
            let mut saw_usage = false;
            let mut saw_terminal = false;
            let mut approval_count = 0usize;

            while let Ok(ev) = rx.recv_timeout(Duration::from_secs(10)) {
                match ev {
                    AiTestEvent::Plan(p) => {
                        assert_eq!(p.steps.len(), 2);
                        saw_plan = true;
                    }
                    AiTestEvent::Tool(t) => {
                        let _ = t.tool_name;
                        saw_tool = true;
                    }
                    AiTestEvent::Stream(s) => {
                        let _ = s.kind;
                        saw_stream = true;
                    }
                    AiTestEvent::Journal(j) => {
                        assert_eq!(j.entry.operation, "edit");
                        saw_journal = true;
                    }
                    AiTestEvent::Usage(u) => {
                        assert!(u.summary.total_requests >= 1);
                        saw_usage = true;
                    }
                    AiTestEvent::Terminal(term) => {
                        let _ = term.text;
                        saw_terminal = true;
                    }
                    AiTestEvent::EditorOp(_) => {}
                    AiTestEvent::Run(run) => {
                        if matches!(
                            run.status,
                            TaskRunStatus::Completed
                                | TaskRunStatus::Failed
                                | TaskRunStatus::Cancelled
                        ) {
                            break;
                        }
                    }
                    AiTestEvent::Approval(req) => {
                        approval_count += 1;
                        if req.tool_name == "edit_file" {
                            let preview = req.diff_preview.expect("diff preview");
                            assert!(preview.diff_text.contains("-bug"));
                            assert!(preview.diff_text.contains("+fixed"));
                            assert!(req.can_remember);
                            mgr_approver
                                .resolve_approval(&req.approval_id, ApprovalDecision::ApproveOnce)
                                .unwrap();
                        } else if req.tool_name == "run_command" {
                            assert!(!req.can_remember);
                            let decision = if req.target_resource.contains("SUTRA_CHECK_1") {
                                ApprovalDecision::Reject
                            } else {
                                ApprovalDecision::ApproveOnce
                            };
                            mgr_approver
                                .resolve_approval(&req.approval_id, decision)
                                .unwrap();
                        }
                    }
                }
            }
            (
                saw_plan,
                saw_tool,
                saw_stream,
                saw_journal,
                saw_usage,
                saw_terminal,
                approval_count,
            )
        });

        let (conv, task) = mgr
            .run_agent_turn_async(
                sink,
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: Some(ws_str.clone()),
                    prompt: "Fix bug in app.txt".to_string(),
                    model: Some("gemini-4-neon".to_string()),
                    thinking_level: Some(ThinkingLevel::High),
                    attachments: vec![],
                    active_file_path: Some(sample_file.to_string_lossy().into_owned()),
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                Some("[WARN] app.txt:2: bug marker".to_string()),
            )
            .await
            .expect("agent turn completes");

        let (saw_plan, saw_tool, saw_stream, saw_journal, saw_usage, saw_terminal, approvals) =
            approver_handle.join().unwrap();
        assert!(saw_plan);
        assert!(saw_tool);
        assert!(saw_stream);
        assert!(saw_journal);
        assert!(saw_usage);
        assert!(saw_terminal);
        assert_eq!(approvals, 3);
        assert_eq!(task.status, "completed");
        assert_eq!(conv.last_interaction_id.as_deref(), Some("int-5"));

        // Verify edit persisted on disk and commands were NEVER stored as permission rules
        let edited = fs::read_to_string(&sample_file).unwrap();
        assert_eq!(edited, "line1\nfixed\nline3\n");
        let rules = db.list_ai_permission_rules(&ws_str).unwrap();
        assert!(
            rules.is_empty(),
            "Commands must never become remembered rules"
        );

        // Verify change journal entry & revert restores original content
        let journal = db
            .list_ai_change_journal_for_conversation(&conv.id)
            .unwrap();
        assert_eq!(journal.len(), 1);
        revert_journal_entry(&journal[0], None, &db).expect("revert restores file");
        assert_eq!(
            fs::read_to_string(&sample_file).unwrap(),
            "line1\nbug\nline3\n"
        );

        // Verify previous_interaction_id chaining & sensitive .env blocking in recorded turns
        let recorded = provider.recorded_inputs.lock().unwrap();
        assert_eq!(recorded.len(), 5);
        assert_eq!(recorded[0].previous_interaction_id, None);
        assert_eq!(
            recorded[1].previous_interaction_id.as_deref(),
            Some("int-1")
        );
        assert!(matches!(
            &recorded[1].input,
            ProviderTurnInput::FunctionResults(res)
                if res.iter().any(|r| r.call_id == "tc-env"
                    && r.result.to_string().contains("sensitive")
                    && !r.result.to_string().contains("SECRET_TOKEN=12345"))
        ));

        let _ = fs::remove_dir_all(&ws_dir);
    }

    #[test]
    fn interrupted_tasks_reconcile_cleanly_on_startup() {
        let db = DatabaseState::open_in_memory().unwrap();
        db.upsert_ai_conversation(&AiConversationRecord {
            id: "c-rec".to_string(),
            workspace_scope: "__global__".to_string(),
            title: "Interrupted".to_string(),
            model: "gemini-4-neon".to_string(),
            thinking_level: "medium".to_string(),
            last_interaction_id: None,
            created_at: 1,
            updated_at: 1,
        })
        .unwrap();
        db.upsert_ai_task(&AiTaskRecord {
            id: "t-rec".to_string(),
            conversation_id: "c-rec".to_string(),
            goal: "Run build".to_string(),
            status: "waiting_approval".to_string(),
            plan_title: None,
            error_message: None,
            tool_call_count: 1,
            started_at: 1,
            completed_at: None,
            updated_at: 1,
        })
        .unwrap();

        let mgr = AiAgentManagerState::with_ephemeral_provider(
            Arc::new(ScriptedMockProvider::new(vec![])),
            None,
        );
        let mut tasks = db.list_ai_tasks("c-rec").unwrap();
        let count = mgr.reconcile_interrupted_tasks(&db, &mut tasks);
        assert_eq!(count, 1);
        assert_eq!(tasks[0].status, "failed");
        let reloaded = db.list_ai_tasks("c-rec").unwrap();
        assert_eq!(reloaded[0].status, "failed");
    }

    #[tokio::test]
    async fn test_a_simple_greeting_completes_without_tools_or_task_plan() {
        let db = DatabaseState::open_in_memory().unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![ProviderTurnResponse {
            interaction_id: Some("int-hi-1".to_string()),
            status: "completed".to_string(),
            text: "Hello! Ready to help whenever you want to inspect or edit files.".to_string(),
            thinking_summary: None,
            function_calls: vec![],
            usage: ProviderUsage {
                input_tokens: 15,
                output_tokens: 12,
                cached_tokens: 0,
                thought_tokens: 0,
            },
        }]));
        let mgr = AiAgentManagerState::with_ephemeral_provider(provider.clone(), Some("k-hi"));
        let (tx, _rx) = std::sync::mpsc::channel::<AiTestEvent>();

        let (conv, task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: None,
                    prompt: "hi".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .expect("greeting completes cleanly");

        assert_eq!(task.status, "completed");
        assert_eq!(task.tool_call_count, 0);
        assert!(task.plan_title.is_none());
        assert!(db.list_ai_task_steps(&task.id).unwrap().is_empty());
        assert!(db.list_ai_tool_calls(&task.id).unwrap().is_empty());
        let recorded = provider.recorded_inputs.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].model, DEFAULT_GEMINI_MODEL);
        assert!(recorded[0]
            .system_instruction
            .contains("WITHOUT calling `update_task_plan`"));
        assert_eq!(conv.model, "gemini-4-neon");
    }

    #[tokio::test]
    async fn test_b_valid_task_plan_creates_and_persists_steps() {
        let db = DatabaseState::open_in_memory().unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![
            ProviderTurnResponse {
                interaction_id: Some("int-plan-1".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "c-plan".to_string(),
                    name: "update_task_plan".to_string(),
                    arguments: json!({
                        "planTitle": "Architecture Review",
                        "steps": [
                            {"id": "s1", "title": "Inspect modules", "status": "in_progress"},
                            {"id": "s2", "title": "Propose improvements", "status": "pending"}
                        ]
                    }),
                }],
                usage: ProviderUsage::default(),
            },
            ProviderTurnResponse {
                interaction_id: Some("int-plan-2".to_string()),
                status: "completed".to_string(),
                text: "Published architecture review plan.".to_string(),
                thinking_summary: None,
                function_calls: vec![],
                usage: ProviderUsage::default(),
            },
        ]));
        let mgr = AiAgentManagerState::with_ephemeral_provider(provider, Some("k-plan"));
        let (tx, _rx) = std::sync::mpsc::channel::<AiTestEvent>();

        let (_conv, task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: None,
                    prompt: "Inspect this project and create a plan to improve its architecture."
                        .to_string(),
                    model: Some("gemini-4-neon".to_string()),
                    thinking_level: Some(ThinkingLevel::High),
                    attachments: vec![],
                    active_file_path: None,
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .expect("valid plan succeeds");

        assert_eq!(task.status, "completed");
        assert_eq!(task.plan_title.as_deref(), Some("Architecture Review"));
        let steps = db.list_ai_task_steps(&task.id).unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].title, "Inspect modules");
        assert_eq!(steps[1].status, "pending");
    }

    #[tokio::test]
    async fn test_c_invalid_task_plan_returns_structured_error_and_allows_bounded_recovery() {
        let db = DatabaseState::open_in_memory().unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![
            ProviderTurnResponse {
                interaction_id: Some("int-c-1".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "c-bad".to_string(),
                    name: "update_task_plan".to_string(),
                    arguments: json!({}),
                }],
                usage: ProviderUsage::default(),
            },
            ProviderTurnResponse {
                interaction_id: Some("int-c-2".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "c-good".to_string(),
                    name: "update_task_plan".to_string(),
                    arguments: json!({
                        "planTitle": "Corrected Plan",
                        "steps": [{"title": "Inspect architecture", "status": "in_progress"}]
                    }),
                }],
                usage: ProviderUsage::default(),
            },
            ProviderTurnResponse {
                interaction_id: Some("int-c-3".to_string()),
                status: "completed".to_string(),
                text: "Recovered with valid plan.".to_string(),
                thinking_summary: None,
                function_calls: vec![],
                usage: ProviderUsage::default(),
            },
        ]));
        let mgr = AiAgentManagerState::with_ephemeral_provider(provider.clone(), Some("k-rec"));
        let (tx, _rx) = std::sync::mpsc::channel::<AiTestEvent>();

        let (_conv, task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: None,
                    prompt: "Create a plan".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .expect("bounded recovery completes");

        assert_eq!(task.status, "completed");
        let steps = db.list_ai_task_steps(&task.id).unwrap();
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].title, "Inspect architecture");
        let recorded = provider.recorded_inputs.lock().unwrap();
        assert!(matches!(
            &recorded[1].input,
            ProviderTurnInput::FunctionResults(res)
                if res.len() == 1
                    && res[0].is_error
                    && res[0].result["retryAllowed"] == true
                    && res[0].result["validationError"].as_str().unwrap_or("").contains("steps")
        ));
    }

    #[tokio::test]
    async fn test_d_repeated_invalid_invocation_stops_non_consecutively_and_preserves_conversation()
    {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let ws_dir = std::env::temp_dir().join(format!("sutra-ai-loop-{nanos}"));
        fs::create_dir_all(&ws_dir).unwrap();
        let ws_str = ws_dir.to_string_lossy().into_owned();

        let db = DatabaseState::open_in_memory().unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![
            // Turn 1: update_task_plan({}) fails + list_files({}) succeeds (interleaved!)
            ProviderTurnResponse {
                interaction_id: Some("int-d-1".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![
                    ToolCallInvocation {
                        call_id: "c-bad-1".to_string(),
                        name: "update_task_plan".to_string(),
                        arguments: json!({}),
                    },
                    ToolCallInvocation {
                        call_id: "c-list".to_string(),
                        name: "list_files".to_string(),
                        arguments: json!({}),
                    },
                ],
                usage: ProviderUsage::default(),
            },
            // Turn 2: repeats update_task_plan({}) even though list_files ran in between -> must halt cleanly!
            ProviderTurnResponse {
                interaction_id: Some("int-d-2".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "c-bad-2".to_string(),
                    name: "update_task_plan".to_string(),
                    arguments: json!({}),
                }],
                usage: ProviderUsage::default(),
            },
            // Turn 3 (retry by user in same conversation) succeeds cleanly
            ProviderTurnResponse {
                interaction_id: Some("int-d-3".to_string()),
                status: "completed".to_string(),
                text: "Retry succeeded cleanly.".to_string(),
                thinking_summary: None,
                function_calls: vec![],
                usage: ProviderUsage::default(),
            },
        ]));
        let mgr = AiAgentManagerState::with_ephemeral_provider(provider, Some("k-loop"));
        let (tx, _rx) = std::sync::mpsc::channel::<AiTestEvent>();

        let (conv, task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx.clone()),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: Some(ws_str.clone()),
                    prompt: "hi".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .expect("returns failed task record cleanly");

        assert_eq!(task.status, "failed");
        assert!(task
            .error_message
            .as_deref()
            .unwrap_or("")
            .contains("repeatedly received invalid arguments"));
        let msgs = db.list_ai_messages(&conv.id).unwrap();
        assert!(msgs
            .iter()
            .any(|m| m.role == "assistant" && m.content.contains("Run stopped cleanly")));

        // User retries inside preserved conversation
        let (_conv2, retry_task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: Some(conv.id),
                    workspace_root: Some(ws_str),
                    prompt: "Try again simply".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .expect("retry succeeds");
        assert_eq!(retry_task.status, "completed");

        let _ = fs::remove_dir_all(&ws_dir);
    }

    #[tokio::test]
    async fn test_e_model_configuration_and_thinking_level_persist_without_silent_substitution() {
        let db = DatabaseState::open_in_memory().unwrap();
        let default_cfg = AiAgentManagerState::load_settings(&db);
        assert_eq!(default_cfg.model, "gemini-4-neon");

        let custom_cfg = AgentSettings {
            model: "gemini-4-neon".to_string(),
            thinking_level: ThinkingLevel::Xhigh,
            ..AgentSettings::default()
        };
        AiAgentManagerState::save_settings(&db, &custom_cfg).unwrap();
        let reloaded = AiAgentManagerState::load_settings(&db);
        assert_eq!(reloaded.model, "gemini-4-neon");
        assert_eq!(reloaded.thinking_level, ThinkingLevel::Xhigh);

        // Saving explicit custom model must NEVER silently fall back to another model
        let explicit_other = AgentSettings {
            model: "gemini-custom-test".to_string(),
            thinking_level: ThinkingLevel::Low,
            ..AgentSettings::default()
        };
        AiAgentManagerState::save_settings(&db, &explicit_other).unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![ProviderTurnResponse {
            interaction_id: Some("int-e-1".to_string()),
            status: "completed".to_string(),
            text: "OK".to_string(),
            thinking_summary: None,
            function_calls: vec![],
            usage: ProviderUsage::default(),
        }]));
        let mgr = AiAgentManagerState::with_ephemeral_provider(provider.clone(), Some("k-m"));
        let (tx, _rx) = std::sync::mpsc::channel::<AiTestEvent>();

        let (conv, _) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: None,
                    prompt: "ping".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    active_notebook_cells: None,
                    selected_text: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .unwrap();

        assert_eq!(conv.model, "gemini-custom-test");
        let recorded = provider.recorded_inputs.lock().unwrap();
        assert_eq!(recorded[0].model, "gemini-custom-test");
        assert_eq!(recorded[0].thinking_level, ThinkingLevel::Low);
    }

    #[tokio::test]
    async fn test_f_explicit_editor_prompt_inserts_once_and_requires_approval_on_second_call() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let ws_dir = std::env::temp_dir().join(format!("sutra-ai-ed-explicit-{nanos}"));
        fs::create_dir_all(ws_dir.join("src")).unwrap();
        let target_file = ws_dir.join("src").join("main.ts");
        fs::write(&target_file, "// disk version").unwrap();
        let ws_str = ws_dir.to_string_lossy().into_owned();
        let db = DatabaseState::open_in_memory().unwrap();

        let provider = Arc::new(ScriptedMockProvider::new(vec![
            ProviderTurnResponse {
                interaction_id: Some("int-f-1".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![
                    ToolCallInvocation {
                        call_id: "tc-ins-1".to_string(),
                        name: "insert_at_cursor".to_string(),
                        arguments: json!({
                            "content": "const x = 1;",
                            "description": "First direct insert"
                        }),
                    },
                    ToolCallInvocation {
                        call_id: "tc-ins-2".to_string(),
                        name: "insert_at_cursor".to_string(),
                        arguments: json!({
                            "content": "const y = 2;",
                            "description": "Second unrequested insert"
                        }),
                    },
                ],
                usage: ProviderUsage::default(),
            },
            ProviderTurnResponse {
                interaction_id: Some("int-f-2".to_string()),
                status: "completed".to_string(),
                text: "Inserted the first snippet directly at cursor.".to_string(),
                thinking_summary: None,
                function_calls: vec![],
                usage: ProviderUsage::default(),
            },
        ]));

        let mgr = Arc::new(AiAgentManagerState::with_ephemeral_provider(
            provider.clone(),
            Some("k-ed"),
        ));
        let (tx, rx) = std::sync::mpsc::channel::<AiTestEvent>();

        let mgr_h = Arc::clone(&mgr);
        let handle = std::thread::spawn(move || {
            let mut direct_ops = 0usize;
            let mut approvals = 0usize;
            while let Ok(ev) = rx.recv_timeout(Duration::from_secs(10)) {
                match ev {
                    AiTestEvent::EditorOp(op) => {
                        direct_ops += 1;
                        assert_eq!(op.operation, "insert_at_cursor");
                        assert_eq!(op.target_document_id.as_deref(), Some("doc-live-1"));
                        assert_eq!(op.expected_version, Some(3));
                        mgr_h
                            .resolve_editor_op(
                                &op.request_id,
                                EditorOpResult {
                                    ok: true,
                                    operation_id: op.request_id.clone(),
                                    file_path: op.target_file_path.clone(),
                                    relative_path: op.relative_path.clone(),
                                    document_id: Some("doc-live-1".to_string()),
                                    new_version: Some(4),
                                    before_content: Some(String::new()),
                                    after_content: op.content.clone(),
                                    lines_affected: 1,
                                    summary: "Inserted 1 line".to_string(),
                                    error: None,
                                },
                            )
                            .unwrap();
                    }
                    AiTestEvent::Approval(apr) => {
                        approvals += 1;
                        assert_eq!(apr.tool_name, "insert_at_cursor");
                        assert!(!apr.can_remember);
                        mgr_h
                            .resolve_approval(&apr.approval_id, ApprovalDecision::Reject)
                            .unwrap();
                    }
                    AiTestEvent::Run(r)
                        if matches!(
                            r.status,
                            TaskRunStatus::Completed
                                | TaskRunStatus::Failed
                                | TaskRunStatus::Cancelled
                        ) =>
                    {
                        break
                    }
                    _ => {}
                }
            }
            (direct_ops, approvals)
        });

        let (conv, task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: Some(ws_str),
                    prompt: "Insert this helper directly at the cursor".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: Some(target_file.to_string_lossy().into_owned()),
                    selected_text: None,
                    active_notebook_cells: None,
                    active_editor_context: Some(crate::ai::types::ActiveEditorContext {
                        document_id: "doc-live-1".to_string(),
                        version: 3,
                        file_path: Some(target_file.to_string_lossy().into_owned()),
                        relative_path: Some("src/main.ts".to_string()),
                        language: "typescript".to_string(),
                        is_dirty: true,
                        is_read_only: false,
                        is_notebook: false,
                        content: "// unsaved live edit\n".to_string(),
                        cursor_line: 2,
                        cursor_column: 1,
                        selection_start_offset: 0,
                        selection_end_offset: 0,
                        selected_text: String::new(),
                        has_selection: false,
                    }),
                },
                None,
            )
            .await
            .unwrap();

        let (direct_ops, approvals) = handle.join().unwrap();
        assert_eq!(direct_ops, 1);
        assert_eq!(approvals, 1);
        assert_eq!(task.status, "completed");

        // Unsaved active buffer was sent in prompt & journal recorded editor_insert
        let recorded = provider.recorded_inputs.lock().unwrap();
        assert!(matches!(
            &recorded[0].input,
            ProviderTurnInput::Text(txt) if txt.contains("// unsaved live edit")
        ));
        let journal = db
            .list_ai_change_journal_for_conversation(&conv.id)
            .unwrap();
        assert_eq!(journal.len(), 1);
        assert_eq!(journal[0].operation, "editor_insert");

        let _ = fs::remove_dir_all(&ws_dir);
    }

    #[tokio::test]
    async fn test_g_general_prompt_never_auto_inserts_into_editor() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let ws_dir = std::env::temp_dir().join(format!("sutra-ai-ed-gen-{nanos}"));
        fs::create_dir_all(&ws_dir).unwrap();
        let f = ws_dir.join("notes.ts");
        fs::write(&f, "const a = 1;").unwrap();
        let db = DatabaseState::open_in_memory().unwrap();

        let provider = Arc::new(ScriptedMockProvider::new(vec![
            ProviderTurnResponse {
                interaction_id: Some("int-g-1".to_string()),
                status: "requires_action".to_string(),
                text: String::new(),
                thinking_summary: None,
                function_calls: vec![ToolCallInvocation {
                    call_id: "tc-gen-ins".to_string(),
                    name: "insert_at_cursor".to_string(),
                    arguments: json!({ "content": "const b = 2;" }),
                }],
                usage: ProviderUsage::default(),
            },
            ProviderTurnResponse {
                interaction_id: Some("int-g-2".to_string()),
                status: "completed".to_string(),
                text: "Here is the snippet instead.".to_string(),
                thinking_summary: None,
                function_calls: vec![],
                usage: ProviderUsage::default(),
            },
        ]));

        let mgr = Arc::new(AiAgentManagerState::with_ephemeral_provider(
            provider,
            Some("k-gen"),
        ));
        let (tx, rx) = std::sync::mpsc::channel::<AiTestEvent>();
        let mgr_h = Arc::clone(&mgr);

        let handle = std::thread::spawn(move || {
            let mut saw_approval = false;
            let mut saw_unapproved_op = false;
            while let Ok(ev) = rx.recv_timeout(Duration::from_secs(10)) {
                match ev {
                    AiTestEvent::EditorOp(_) => {
                        saw_unapproved_op = true;
                    }
                    AiTestEvent::Approval(apr) => {
                        saw_approval = true;
                        mgr_h
                            .resolve_approval(&apr.approval_id, ApprovalDecision::Reject)
                            .unwrap();
                    }
                    AiTestEvent::Run(r)
                        if matches!(
                            r.status,
                            TaskRunStatus::Completed
                                | TaskRunStatus::Failed
                                | TaskRunStatus::Cancelled
                        ) =>
                    {
                        break
                    }
                    _ => {}
                }
            }
            (saw_approval, saw_unapproved_op)
        });

        let (_c, task) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db,
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: Some(ws_dir.to_string_lossy().into_owned()),
                    prompt: "Write a validation helper function".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: Some(f.to_string_lossy().into_owned()),
                    selected_text: None,
                    active_notebook_cells: None,
                    active_editor_context: Some(crate::ai::types::ActiveEditorContext {
                        document_id: "doc-g".to_string(),
                        version: 1,
                        file_path: Some(f.to_string_lossy().into_owned()),
                        relative_path: Some("notes.ts".to_string()),
                        language: "typescript".to_string(),
                        is_dirty: false,
                        is_read_only: false,
                        is_notebook: false,
                        content: "const a = 1;".to_string(),
                        cursor_line: 1,
                        cursor_column: 1,
                        selection_start_offset: 0,
                        selection_end_offset: 0,
                        selected_text: String::new(),
                        has_selection: false,
                    }),
                },
                None,
            )
            .await
            .unwrap();

        let (saw_approval, saw_unapproved_op) = handle.join().unwrap();
        assert!(saw_approval);
        assert!(!saw_unapproved_op);
        assert_eq!(task.status, "completed");

        let _ = fs::remove_dir_all(&ws_dir);
    }

    #[tokio::test]
    async fn test_h_workspace_switch_rejects_stale_prompts_and_cancels_running_tasks() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let ws_a = std::env::temp_dir().join(format!("sutra-ai-ws-a-{nanos}"));
        let ws_b = std::env::temp_dir().join(format!("sutra-ai-ws-b-{nanos}"));
        fs::create_dir_all(&ws_a).unwrap();
        fs::create_dir_all(&ws_b).unwrap();
        let file_a = ws_a.join("a.txt");
        fs::write(&file_a, "alpha").unwrap();

        let db = DatabaseState::open_in_memory().unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![ProviderTurnResponse {
            interaction_id: Some("int-h-1".to_string()),
            status: "requires_action".to_string(),
            text: String::new(),
            thinking_summary: None,
            function_calls: vec![ToolCallInvocation {
                call_id: "tc-h-edit".to_string(),
                name: "edit_file".to_string(),
                arguments: json!({
                    "path": "a.txt",
                    "target": "alpha",
                    "replacement": "beta"
                }),
            }],
            usage: ProviderUsage::default(),
        }]));

        let mgr = Arc::new(AiAgentManagerState::with_ephemeral_provider(
            provider,
            Some("k-ws"),
        ));
        mgr.set_active_workspace(Some(&ws_a.to_string_lossy()));

        // Prompt bound to ws_b while ws_a is active must be rejected immediately
        let (tx_rej, _rx_rej) = std::sync::mpsc::channel::<AiTestEvent>();
        let stale_err = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx_rej),
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: Some(ws_b.to_string_lossy().into_owned()),
                    prompt: "Edit file in B".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    selected_text: None,
                    active_notebook_cells: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .unwrap_err();
        assert!(stale_err.contains("active workspace"));

        // Start task in ws_a; switch workspace to ws_b while it awaits approval -> task aborts cleanly
        let (tx, rx) = std::sync::mpsc::channel::<AiTestEvent>();
        let mgr_sw = Arc::clone(&mgr);
        let ws_b_str = ws_b.to_string_lossy().into_owned();
        let switch_thread = std::thread::spawn(move || {
            while let Ok(ev) = rx.recv_timeout(Duration::from_secs(10)) {
                if let AiTestEvent::Approval(_) = ev {
                    mgr_sw.set_active_workspace(Some(&ws_b_str));
                    break;
                }
            }
        });

        let (_c, task_a) = mgr
            .run_agent_turn_async(
                AiEventSink::TestChannel(tx),
                db,
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: Some(ws_a.to_string_lossy().into_owned()),
                    prompt: "Change alpha to beta".to_string(),
                    model: None,
                    thinking_level: None,
                    attachments: vec![],
                    active_file_path: None,
                    selected_text: None,
                    active_notebook_cells: None,
                    active_editor_context: None,
                },
                None,
            )
            .await
            .unwrap();

        switch_thread.join().unwrap();
        assert!(matches!(task_a.status.as_str(), "cancelled" | "failed"));
        assert_eq!(fs::read_to_string(&file_a).unwrap(), "alpha");

        let _ = fs::remove_dir_all(&ws_a);
        let _ = fs::remove_dir_all(&ws_b);
    }

    #[tokio::test]
    async fn prepare_returns_immediately_and_emits_trace_phases() {
        let db = DatabaseState::open_in_memory().unwrap();
        let provider = Arc::new(ScriptedMockProvider::new(vec![ProviderTurnResponse {
            interaction_id: Some("int-trace-1".to_string()),
            status: "completed".to_string(),
            text: "Hello!".to_string(),
            thinking_summary: None,
            function_calls: vec![],
            usage: ProviderUsage::default(),
        }]));
        let mgr = AiAgentManagerState::with_ephemeral_provider(provider, Some("key-trace"));
        let (tx, rx) = std::sync::mpsc::channel::<AiTestEvent>();
        let sink = AiEventSink::TestChannel(tx);

        let prepared = mgr
            .prepare_agent_turn(
                sink,
                db.clone(),
                None,
                None,
                None,
                SendAgentPromptRequest {
                    conversation_id: None,
                    workspace_root: None,
                    prompt: "hi".to_string(),
                    model: None,
                    thinking_level: Some(ThinkingLevel::Medium),
                    attachments: vec![],
                    active_file_path: None,
                    selected_text: None,
                    active_notebook_cells: None,
                    active_editor_context: None,
                },
                None,
            )
            .expect("prepare succeeds immediately");

        let msgs = db.list_ai_messages(&prepared.conversation.id).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].role, "user");
        assert_eq!(msgs[0].content, "hi");
        assert_eq!(prepared.task.status, "planning");

        let (_conv, task) = mgr.execute_prepared_agent_turn(prepared).await.unwrap();
        assert_eq!(task.status, "completed");

        let mut phases = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            if let AiTestEvent::Run(r) = ev {
                phases.push(r.phase_label);
            }
        }
        assert!(phases.iter().any(|p| p.contains("Accepted prompt")));
        assert!(phases
            .iter()
            .any(|p| p.contains("Scanning workspace context")));
        assert!(phases.iter().any(|p| p.contains("Thinking")));
        assert_eq!(phases.last().map(String::as_str), Some("Completed"));
    }
}

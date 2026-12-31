use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const DEFAULT_GEMINI_MODEL: &str = "gemini-4-neon";
pub const DEFAULT_GEMINI_INTERACTIONS_ENDPOINT: &str =
    "https://generativelanguage.googleapis.com/v1beta/interactions";

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    Low,
    Medium,
    High,
    Xhigh,
}

impl ThinkingLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            ThinkingLevel::Low => "low",
            ThinkingLevel::Medium => "medium",
            ThinkingLevel::High => "high",
            ThinkingLevel::Xhigh => "xhigh",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AutonomyPolicy {
    Balanced,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TaskRunStatus {
    Queued,
    Planning,
    AwaitingApproval,
    Executing,
    AwaitingModel,
    Verifying,
    Completed,
    Failed,
    Cancelled,
}

impl TaskRunStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            TaskRunStatus::Queued => "queued",
            TaskRunStatus::Planning => "planning",
            TaskRunStatus::AwaitingApproval => "awaiting_approval",
            TaskRunStatus::Executing => "executing",
            TaskRunStatus::AwaitingModel => "awaiting_model",
            TaskRunStatus::Verifying => "verifying",
            TaskRunStatus::Completed => "completed",
            TaskRunStatus::Failed => "failed",
            TaskRunStatus::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionCategory {
    ReadWorkspace,
    WriteFiles,
    ExecuteTerminal,
    GitMutate,
    NotebookExecute,
    ExternalRootAccess,
    SensitiveFileAccess,
}

impl PermissionCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            PermissionCategory::ReadWorkspace => "read_workspace",
            PermissionCategory::WriteFiles => "write_files",
            PermissionCategory::ExecuteTerminal => "execute_terminal",
            PermissionCategory::GitMutate => "git_mutate",
            PermissionCategory::NotebookExecute => "notebook_execute",
            PermissionCategory::ExternalRootAccess => "external_root_access",
            PermissionCategory::SensitiveFileAccess => "sensitive_file_access",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSettings {
    pub model: String,
    pub thinking_level: ThinkingLevel,
    pub autonomy_policy: AutonomyPolicy,
    pub context_budget_chars: usize,
    pub max_tool_calls: usize,
    pub max_duration_secs: u64,
    pub max_retries: usize,
    pub request_timeout_secs: u64,
    pub extra_sensitive_patterns: Vec<String>,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            model: DEFAULT_GEMINI_MODEL.to_string(),
            thinking_level: ThinkingLevel::Medium,
            autonomy_policy: AutonomyPolicy::Balanced,
            context_budget_chars: 120_000,
            max_tool_calls: 24,
            max_duration_secs: 600,
            max_retries: 2,
            request_timeout_secs: 120,
            extra_sensitive_patterns: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentApiKeyStatus {
    pub configured: bool,
    pub stored_in_os_keyring: bool,
    pub masked_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConnectionTestResult {
    pub ok: bool,
    pub status: String, // "connected" | "auth_failed" | "model_unavailable" | "network_error" | "request_failed"
    pub model: String,
    pub latency_ms: u64,
    pub interaction_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextAttachment {
    pub kind: String, // "file" | "directory" | "selection" | "diagnostics" | "git"
    pub path: Option<String>,
    pub label: String,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
    pub content_excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextPreviewItem {
    pub label: String,
    pub kind: String,
    pub path: Option<String>,
    pub char_count: usize,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextBuildPreview {
    pub items: Vec<ContextPreviewItem>,
    pub total_chars: usize,
    pub estimated_tokens: usize,
    pub budget_chars: usize,
    pub excluded_sensitive_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub parameters_schema: Value,
    pub permission_category: PermissionCategory,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolCallInvocation {
    pub call_id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanStepPayload {
    pub title: String,
    pub status: String, // "pending" | "in_progress" | "done" | "failed" | "skipped"
    pub details: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProposedDiffPreview {
    pub file_path: String,
    pub operation: String, // "create" | "edit" | "delete" | "rename"
    pub before_content: String,
    pub after_content: String,
    pub diff_text: String,
    pub added_lines: usize,
    pub removed_lines: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandPreviewPayload {
    pub command: String,
    pub cwd: String,
    pub modifies_files: bool,
    pub installs_dependencies: bool,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRequestPayload {
    pub approval_id: String,
    pub task_id: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub category: PermissionCategory,
    pub operation_kind: String,
    pub target_resource: String,
    pub reason: String,
    pub impact: String,
    pub reversible: bool,
    pub diff_preview: Option<ProposedDiffPreview>,
    pub command_preview: Option<CommandPreviewPayload>,
    pub can_remember: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    ApproveOnce,
    RememberScoped,
    Reject,
    CancelTask,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunEvent {
    pub conversation_id: String,
    pub task_id: String,
    pub status: TaskRunStatus,
    pub phase_label: String,
    pub error_message: Option<String>,
    pub tool_call_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentStreamEvent {
    pub conversation_id: String,
    pub task_id: String,
    pub message_id: String,
    pub kind: String, // "text_delta" | "thought_delta" | "message_done"
    pub delta: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentTerminalOutputEvent {
    pub task_id: String,
    pub tool_call_id: String,
    pub process_id: String,
    pub stream: String, // "stdout" | "stderr" | "status"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveEditorContext {
    pub document_id: String,
    pub version: u64,
    pub file_path: Option<String>,
    pub relative_path: Option<String>,
    pub language: String,
    pub is_dirty: bool,
    pub is_read_only: bool,
    pub is_notebook: bool,
    pub content: String,
    pub cursor_line: usize,
    pub cursor_column: usize,
    pub selection_start_offset: usize,
    pub selection_end_offset: usize,
    pub selected_text: String,
    pub has_selection: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorOpRequestEvent {
    pub request_id: String,
    pub task_id: String,
    pub workspace_root: String,
    pub operation: String, // "insert_at_cursor" | "replace_selection" | "edit_active_file" | "open_created_file"
    pub target_document_id: Option<String>,
    pub expected_version: Option<u64>,
    pub target_file_path: Option<String>,
    pub relative_path: Option<String>,
    pub content: Option<String>,
    pub target_text: Option<String>,
    pub replacement_text: Option<String>,
    pub start_line: Option<usize>,
    pub end_line: Option<usize>,
    pub language: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorOpResult {
    pub ok: bool,
    pub operation_id: String,
    pub document_id: Option<String>,
    pub relative_path: Option<String>,
    pub file_path: Option<String>,
    pub new_version: Option<u64>,
    pub lines_affected: usize,
    pub summary: String,
    pub before_content: Option<String>,
    pub after_content: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SendAgentPromptRequest {
    pub conversation_id: Option<String>,
    pub workspace_root: Option<String>,
    pub prompt: String,
    pub model: Option<String>,
    pub thinking_level: Option<ThinkingLevel>,
    pub attachments: Vec<ContextAttachment>,
    pub active_file_path: Option<String>,
    pub selected_text: Option<String>,
    pub active_notebook_cells: Option<Value>,
    #[serde(default)]
    pub active_editor_context: Option<ActiveEditorContext>,
}

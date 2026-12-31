use crate::ai::patches::PreparedFilePatch;
use crate::ai::permissions::{evaluate_tool_permission, PermissionCheckOutcome};
use crate::ai::terminal::AgentTerminalRunner;
use crate::ai::tools::{
    analysis_tools, editor_tools, file_tools, git_tools, notebook_tools, terminal_tools,
    workspace_tools,
};
use crate::ai::types::{
    ActiveEditorContext, AgentSettings, AgentTerminalOutputEvent, ApprovalRequestPayload,
    CommandPreviewPayload, EditorOpRequestEvent, PermissionCategory, PlanStepPayload,
    ToolDefinition,
};
use crate::language::manager::LspManagerState;
use crate::notebook::manager::NotebookManagerState;
use crate::storage::ai_db::{AiPermissionRuleRecord, AiWorkspaceRootRecord};
use crate::storage::db::DatabaseState;
use crate::workspace::watcher::WorkspaceWatcherState;
use serde_json::{json, Value};
use std::sync::atomic::AtomicBool;
use uuid::Uuid;

pub struct ToolExecContext<'a> {
    pub workspace_root: Option<&'a str>,
    pub task_id: &'a str,
    pub conversation_id: &'a str,
    pub tool_call_id: &'a str,
    pub settings: &'a AgentSettings,
    pub extra_roots: &'a [AiWorkspaceRootRecord],
    pub remembered_rules: &'a [AiPermissionRuleRecord],
    pub allow_sensitive_override: bool,
    pub diagnostics_summary: Option<&'a str>,
    pub active_editor_context: Option<&'a ActiveEditorContext>,
    pub explicit_editor_auth: Option<&'a editor_tools::ExplicitEditorAuth>,
    pub direct_editor_op_consumed: bool,
    pub db: Option<&'a DatabaseState>,
    pub watcher: Option<&'a WorkspaceWatcherState>,
    pub lsp: Option<&'a LspManagerState>,
    pub notebook: Option<&'a NotebookManagerState>,
    pub terminal_runner: Option<&'a AgentTerminalRunner>,
    pub cancel_flag: &'a AtomicBool,
}

pub enum PreparedToolAction {
    AutoExecute,
    ExecuteEditorOp {
        editor_op: Box<EditorOpRequestEvent>,
        one_time_explicit: bool,
    },
    RequiresApproval {
        approval: Box<ApprovalRequestPayload>,
        pending_patch: Option<Box<PreparedFilePatch>>,
        pending_command: Option<CommandPreviewPayload>,
        pending_editor_op: Option<Box<EditorOpRequestEvent>>,
    },
    UpdatePlan {
        plan_title: String,
        steps: Vec<PlanStepPayload>,
    },
}

pub fn list_tool_definitions(
    has_workspace: bool,
    has_notebook_kernels: bool,
) -> Vec<ToolDefinition> {
    let mut defs = vec![
        ToolDefinition {
            name: "update_task_plan".to_string(),
            description: "Publish or update an ordered step-by-step execution plan in the SUTRA Agent UI. Use ONLY for genuine multi-step coding, inspection, or debugging workflows — never for greetings, casual messages, or simple Q&A, and never repeat with identical steps.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "planTitle": {
                        "type": "string",
                        "description": "Concise title describing the overall multi-step task plan."
                    },
                    "steps": {
                        "type": "array",
                        "description": "Required non-empty ordered array of 1 to 12 execution steps.",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": {
                                    "type": "string",
                                    "description": "Optional stable step identifier such as step-1."
                                },
                                "title": {
                                    "type": "string",
                                    "description": "Concise imperative title of the step."
                                },
                                "status": {
                                    "type": "string",
                                    "enum": ["pending", "in_progress", "done", "failed", "skipped"],
                                    "description": "Execution status of this step."
                                },
                                "details": {
                                    "type": "string",
                                    "description": "Optional brief progress or verification note."
                                }
                            },
                            "required": ["title", "status"]
                        }
                    }
                },
                "required": ["planTitle", "steps"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 5,
        },
        ToolDefinition {
            name: "list_files".to_string(),
            description: "List workspace files optionally filtered by substring.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "list_directory".to_string(),
            description: "List immediate children of a directory inside an authorized workspace root.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } }
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "search_files".to_string(),
            description: "Search file paths in the active workspace matching query.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string" }, "limit": { "type": "integer" } },
                "required": ["query"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "search_code".to_string(),
            description: "Search source code lines inside the workspace matching query.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "fileFilter": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 20,
        },
        ToolDefinition {
            name: "read_file".to_string(),
            description: "Read a UTF-8 file inside authorized workspace roots (size-capped).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "read_file_range".to_string(),
            description: "Read specific 1-based line range from a file inside authorized roots.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "startLine": { "type": "integer" },
                    "endLine": { "type": "integer" }
                },
                "required": ["path", "startLine", "endLine"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "inspect_project".to_string(),
            description: "Inspect project languages, frameworks, manifests, entry points, and detected test/build/lint commands.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "inspect_file_metadata".to_string(),
            description: "Inspect file/folder metadata (size, line count, modified time, read-only state) strictly inside the active workspace.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "inspect_directory_tree".to_string(),
            description: "Inspect bounded workspace directory tree relative to active workspace root.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "maxDepth": { "type": "integer" },
                    "maxEntries": { "type": "integer" }
                }
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "inspect_workspace".to_string(),
            description: "Inspect active workspace summary, top-level entries, and project structure.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "find_empty_directories".to_string(),
            description: "List empty directories strictly inside the active workspace root.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "find_duplicate_filenames".to_string(),
            description: "Find files with duplicate basenames inside the active workspace root.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "insert_at_cursor".to_string(),
            description: "Insert code directly at the active CodeMirror cursor position. Auto-authorized once ONLY when the user explicitly requests inserting directly or at the cursor; otherwise requires approval.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "content": { "type": "string", "description": "Code or text to insert at cursor." },
                    "language": { "type": "string", "description": "Optional language identifier." },
                    "description": { "type": "string", "description": "Short explanation of the insertion." }
                },
                "required": ["content", "description"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 30,
        },
        ToolDefinition {
            name: "replace_selection".to_string(),
            description: "Replace currently selected text in the active CodeMirror editor. Fails cleanly if nothing is selected. Auto-authorized once ONLY when user explicitly requests replacing selected text.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "content": { "type": "string", "description": "Replacement text." },
                    "description": { "type": "string", "description": "Short explanation of the replacement." }
                },
                "required": ["content", "description"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 30,
        },
        ToolDefinition {
            name: "edit_active_file".to_string(),
            description: "Apply a validated snippet or line-range edit directly to the active editor buffer (preserving unsaved edits and Ctrl+Z undo).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string", "description": "Exact unique snippet to replace in active editor buffer." },
                    "replacement": { "type": "string", "description": "Replacement text." },
                    "startLine": { "type": "integer", "description": "Optional 1-based start line if target not specified." },
                    "endLine": { "type": "integer", "description": "Optional 1-based end line." },
                    "description": { "type": "string" }
                },
                "required": ["replacement", "description"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 30,
        },
        ToolDefinition {
            name: "create_editor_content".to_string(),
            description: "Propose creating a new file strictly inside the workspace and opening it in a SUTRA editor tab (requires approval, never overwrites existing files).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "description": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 30,
        },
        ToolDefinition {
            name: "get_diagnostics".to_string(),
            description: "Inspect active LSP diagnostics / errors across open workspace files.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } }
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "get_document_symbols".to_string(),
            description: "Query LSP document symbols for a workspace file.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "find_references".to_string(),
            description: "Query LSP references for a symbol at 0-based line and character.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "line": { "type": "integer" },
                    "character": { "type": "integer" }
                },
                "required": ["path", "line", "character"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "inspect_git_status".to_string(),
            description: "Inspect repository Git status, branch, and changed files.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "inspect_git_diff".to_string(),
            description: "Inspect Git diff hunks for a repository-relative file path.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "filePath": { "type": "string" },
                    "scope": { "type": "string", "enum": ["working", "staged", "head"] }
                },
                "required": ["filePath"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "inspect_git_history".to_string(),
            description: "Inspect recent Git commits cleanly.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer" },
                    "filePath": { "type": "string" }
                }
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "list_git_branches".to_string(),
            description: "List Git branches in the workspace repository.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "create_file".to_string(),
            description: "Propose creating a new file inside the active workspace (requires user diff approval; never overwrites existing files).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" }
                },
                "required": ["path", "content"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "create_directory".to_string(),
            description: "Propose creating a folder inside the active workspace (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "edit_file".to_string(),
            description: "Propose replacing an exact unique code snippet inside an existing workspace file (requires user diff approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "target": { "type": "string" },
                    "replacement": { "type": "string" }
                },
                "required": ["path", "target", "replacement"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "append_file".to_string(),
            description: "Propose appending content cleanly to the end of an existing workspace file (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "ensureNewline": { "type": "boolean" }
                },
                "required": ["path", "content"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "apply_patch".to_string(),
            description: "Propose updating an entire workspace file cleanly with diff preview & conflict protection (requires user approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "newContent": { "type": "string" },
                    "expectedSha256": { "type": "string" }
                },
                "required": ["path", "newContent"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "rename_file".to_string(),
            description: "Propose renaming a file or folder inside the active workspace (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "sourcePath": { "type": "string" },
                    "destinationPath": { "type": "string" }
                },
                "required": ["sourcePath", "destinationPath"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "move_file".to_string(),
            description: "Propose moving a file or folder strictly within the active workspace (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "sourcePath": { "type": "string" },
                    "destinationPath": { "type": "string" }
                },
                "required": ["sourcePath", "destinationPath"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "delete_file".to_string(),
            description: "Propose moving a file inside the active workspace to OS Recycle Bin / Trash (requires explicit destructive approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "delete_directory".to_string(),
            description: "Propose moving a folder and its contents inside the active workspace to OS Recycle Bin / Trash (lists affected entries and requires explicit destructive approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::WriteFiles,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "run_command".to_string(),
            description: "Request execution of a shell command via SUTRA's managed PTY runner (always requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "cwd": { "type": "string" },
                    "timeoutSecs": { "type": "integer" },
                    "background": { "type": "boolean" },
                    "reason": { "type": "string" }
                },
                "required": ["command"]
            }),
            permission_category: PermissionCategory::ExecuteTerminal,
            timeout_secs: 300,
        },
        ToolDefinition {
            name: "run_tests".to_string(),
            description: "Run detected project test suite via managed PTY (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }
            }),
            permission_category: PermissionCategory::ExecuteTerminal,
            timeout_secs: 300,
        },
        ToolDefinition {
            name: "run_build".to_string(),
            description: "Run detected project build command via managed PTY (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }
            }),
            permission_category: PermissionCategory::ExecuteTerminal,
            timeout_secs: 300,
        },
        ToolDefinition {
            name: "run_lint".to_string(),
            description: "Run detected project linter command via managed PTY (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }
            }),
            permission_category: PermissionCategory::ExecuteTerminal,
            timeout_secs: 300,
        },
        ToolDefinition {
            name: "run_typecheck".to_string(),
            description: "Run detected typecheck command via managed PTY (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "command": { "type": "string" }, "cwd": { "type": "string" } }
            }),
            permission_category: PermissionCategory::ExecuteTerminal,
            timeout_secs: 300,
        },
        ToolDefinition {
            name: "get_process_status".to_string(),
            description: "Check status and captured output of a managed background process.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "processId": { "type": "string" } },
                "required": ["processId"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 5,
        },
        ToolDefinition {
            name: "read_process_output".to_string(),
            description: "Read current stdout/stderr output from a managed process.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "processId": { "type": "string" } },
                "required": ["processId"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 5,
        },
        ToolDefinition {
            name: "terminate_process".to_string(),
            description: "Terminate a managed background process (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "processId": { "type": "string" } },
                "required": ["processId"]
            }),
            permission_category: PermissionCategory::ExecuteTerminal,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "stage_changes".to_string(),
            description: "Stage a modified file in Git (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "filePath": { "type": "string" } },
                "required": ["filePath"]
            }),
            permission_category: PermissionCategory::GitMutate,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "unstage_changes".to_string(),
            description: "Unstage a file from the Git index (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "filePath": { "type": "string" } },
                "required": ["filePath"]
            }),
            permission_category: PermissionCategory::GitMutate,
            timeout_secs: 15,
        },
        ToolDefinition {
            name: "commit_changes".to_string(),
            description: "Create a Git commit from currently staged changes (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "message": { "type": "string" } },
                "required": ["message"]
            }),
            permission_category: PermissionCategory::GitMutate,
            timeout_secs: 20,
        },
        ToolDefinition {
            name: "inspect_notebook".to_string(),
            description: "Inspect a Jupyter .ipynb notebook structure and kernelspec.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "read_notebook_cells".to_string(),
            description: "Read cells and outputs summary of a Jupyter .ipynb notebook.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 10,
        },
        ToolDefinition {
            name: "get_notebook_kernel_state".to_string(),
            description: "Check active Jupyter notebook kernel sessions in SUTRA.".to_string(),
            parameters_schema: json!({ "type": "object", "properties": {} }),
            permission_category: PermissionCategory::ReadWorkspace,
            timeout_secs: 5,
        },
    ];

    if has_notebook_kernels {
        defs.push(ToolDefinition {
            name: "execute_notebook_cell".to_string(),
            description: "Execute code in an active SUTRA Jupyter notebook kernel session (requires approval).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "sessionKey": { "type": "string" },
                    "cellId": { "type": "string" },
                    "code": { "type": "string" }
                },
                "required": ["sessionKey", "code"]
            }),
            permission_category: PermissionCategory::NotebookExecute,
            timeout_secs: 120,
        });
    }

    if !has_workspace {
        defs.retain(|d| {
            !matches!(
                d.name.as_str(),
                "inspect_project"
                    | "inspect_git_status"
                    | "inspect_git_diff"
                    | "inspect_git_history"
                    | "stage_changes"
                    | "commit_changes"
            )
        });
    }

    defs
}

pub fn prepare_tool_invocation(
    tool_name: &str,
    args: &Value,
    ctx: &ToolExecContext<'_>,
) -> Result<PreparedToolAction, String> {
    if !args.is_object() {
        return Err(format!(
            "Tool '{tool_name}' expects a JSON object argument payload."
        ));
    }

    if tool_name == "update_task_plan" {
        let plan_title = args
            .get("planTitle")
            .or_else(|| args.get("title"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Execution Plan")
            .to_string();
        let raw_steps = args
            .get("steps")
            .and_then(|v| v.as_array())
            .ok_or_else(|| {
                "Validation error for 'update_task_plan': parameter 'steps' array is required (each item needs non-empty 'title' and 'status' in pending|in_progress|done|failed|skipped)."
                    .to_string()
            })?;
        if raw_steps.is_empty() {
            return Err(
                "Validation error for 'update_task_plan': 'steps' array must contain at least 1 step with 'title' and 'status'."
                    .to_string(),
            );
        }
        let mut steps = Vec::new();
        for (idx, item) in raw_steps.iter().take(20).enumerate() {
            if !item.is_object() {
                return Err(format!(
                    "Validation error for 'update_task_plan': steps[{idx}] must be an object with 'title' and 'status'."
                ));
            }
            let title = item
                .get("title")
                .or_else(|| item.get("description"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    format!(
                        "Validation error for 'update_task_plan': steps[{idx}].title must be a non-empty string."
                    )
                })?
                .to_string();
            let raw_status = item
                .get("status")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("pending");
            let status = match raw_status {
                "pending" | "in_progress" | "done" | "failed" | "skipped" => raw_status.to_string(),
                "completed" => "done".to_string(),
                other => {
                    return Err(format!(
                        "Validation error for 'update_task_plan': steps[{idx}].status '{other}' must be one of pending|in_progress|done|failed|skipped."
                    ))
                }
            };
            let details = item
                .get("details")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string);
            steps.push(PlanStepPayload {
                title,
                status,
                details,
            });
        }
        return Ok(PreparedToolAction::UpdatePlan { plan_title, steps });
    }

    match tool_name {
        "list_files"
        | "list_directory"
        | "search_files"
        | "search_code"
        | "read_file"
        | "read_file_range"
        | "inspect_file_metadata"
        | "inspect_directory_tree"
        | "inspect_workspace"
        | "find_empty_directories"
        | "find_duplicate_filenames"
        | "inspect_project"
        | "get_diagnostics"
        | "get_document_symbols"
        | "find_references"
        | "inspect_git_status"
        | "inspect_git_diff"
        | "inspect_git_history"
        | "list_git_branches"
        | "get_process_status"
        | "read_process_output"
        | "inspect_notebook"
        | "read_notebook_cells"
        | "get_notebook_kernel_state" => Ok(PreparedToolAction::AutoExecute),

        "insert_at_cursor" | "replace_selection" | "edit_active_file" => {
            let ws_str = ctx.workspace_root.ok_or_else(|| {
                "Active workspace boundary required before running editor operations.".to_string()
            })?;
            let (req, rel_path, preview) = editor_tools::prepare_editor_op_request(
                tool_name,
                args,
                ctx.task_id,
                ws_str,
                ctx.active_editor_context,
            )?;

            let explicit_ok = if let Some(auth) = ctx.explicit_editor_auth {
                if ctx.direct_editor_op_consumed {
                    false
                } else {
                    match tool_name {
                        "insert_at_cursor" => auth.allow_insert_at_cursor,
                        "replace_selection" => auth.allow_replace_selection,
                        "edit_active_file" => auth.allow_edit_active_file,
                        _ => false,
                    }
                }
            } else {
                false
            };

            if explicit_ok {
                return Ok(PreparedToolAction::ExecuteEditorOp {
                    editor_op: Box::new(req),
                    one_time_explicit: true,
                });
            }

            Ok(PreparedToolAction::RequiresApproval {
                approval: Box::new(ApprovalRequestPayload {
                    approval_id: format!("apr-{}", Uuid::new_v4()),
                    task_id: ctx.task_id.to_string(),
                    tool_call_id: ctx.tool_call_id.to_string(),
                    tool_name: tool_name.to_string(),
                    category: PermissionCategory::WriteFiles,
                    operation_kind: req.operation.clone(),
                    target_resource: rel_path.clone(),
                    reason: req.description.clone().unwrap_or_else(|| {
                        format!("Apply editor action '{tool_name}' on `{rel_path}`")
                    }),
                    impact: format!(
                        "Modifies active editor buffer `{rel_path}` cleanly (Ctrl+Z undoable)."
                    ),
                    reversible: true,
                    diff_preview: preview,
                    command_preview: None,
                    can_remember: false,
                }),
                pending_patch: None,
                pending_command: None,
                pending_editor_op: Some(Box::new(req)),
            })
        }

        "create_file"
        | "create_directory"
        | "edit_file"
        | "append_file"
        | "apply_patch"
        | "rename_file"
        | "move_file"
        | "delete_file"
        | "delete_directory"
        | "create_editor_content" => {
            let (patch, preview) = if tool_name == "create_editor_content" {
                editor_tools::prepare_create_editor_content(args, ctx)?
            } else {
                file_tools::build_file_patch_preview(tool_name, args, ctx)?
            };
            let is_destructive = matches!(tool_name, "delete_file" | "delete_directory");
            let outcome = evaluate_tool_permission(
                PermissionCategory::WriteFiles,
                &patch.canonical_path,
                is_destructive,
                ctx.remembered_rules,
            );
            match outcome {
                PermissionCheckOutcome::AllowAuto => Ok(PreparedToolAction::AutoExecute),
                PermissionCheckOutcome::RequiresApproval { can_remember } => {
                    Ok(PreparedToolAction::RequiresApproval {
                        approval: Box::new(ApprovalRequestPayload {
                            approval_id: format!("apr-{}", Uuid::new_v4()),
                            task_id: ctx.task_id.to_string(),
                            tool_call_id: ctx.tool_call_id.to_string(),
                            tool_name: tool_name.to_string(),
                            category: PermissionCategory::WriteFiles,
                            operation_kind: patch.operation.clone(),
                            target_resource: patch.canonical_path.clone(),
                            reason: format!(
                                "Agent proposes to {} '{}'",
                                patch.operation, patch.canonical_path
                            ),
                            impact: if is_destructive {
                                "Moves item(s) inside workspace to OS Recycle Bin / Trash (recoverable from Trash)".to_string()
                            } else if tool_name == "create_directory" {
                                "Creates folder inside the active workspace root.".to_string()
                            } else {
                                format!(
                                    "+{} / -{} lines in workspace file",
                                    preview.added_lines, preview.removed_lines
                                )
                            },
                            reversible: !matches!(tool_name, "delete_directory"),
                            diff_preview: Some(preview),
                            command_preview: None,
                            can_remember,
                        }),
                        pending_patch: Some(Box::new(patch)),
                        pending_command: None,
                        pending_editor_op: None,
                    })
                }
            }
        }

        "run_command" | "run_tests" | "run_build" | "run_lint" | "run_typecheck" => {
            let cmd_preview = terminal_tools::resolve_command_spec(tool_name, args, ctx)?;
            let reason = args
                .get("reason")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("Execute '{tool_name}' inside '{}'", cmd_preview.cwd));
            let impact = if cmd_preview.installs_dependencies {
                "May download/install packages or modify lockfiles.".to_string()
            } else if cmd_preview.modifies_files {
                "Command may modify files or repository state.".to_string()
            } else {
                format!("Shell command with {}s timeout.", cmd_preview.timeout_secs)
            };
            Ok(PreparedToolAction::RequiresApproval {
                approval: Box::new(ApprovalRequestPayload {
                    approval_id: format!("apr-{}", Uuid::new_v4()),
                    task_id: ctx.task_id.to_string(),
                    tool_call_id: ctx.tool_call_id.to_string(),
                    tool_name: tool_name.to_string(),
                    category: PermissionCategory::ExecuteTerminal,
                    operation_kind: "terminal_command".to_string(),
                    target_resource: cmd_preview.command.clone(),
                    reason,
                    impact,
                    reversible: false,
                    diff_preview: None,
                    command_preview: Some(cmd_preview.clone()),
                    can_remember: false,
                }),
                pending_patch: None,
                pending_command: Some(cmd_preview),
                pending_editor_op: None,
            })
        }

        "terminate_process" => {
            let pid = args
                .get("processId")
                .and_then(|v| v.as_str())
                .unwrap_or("process")
                .to_string();
            Ok(PreparedToolAction::RequiresApproval {
                approval: Box::new(ApprovalRequestPayload {
                    approval_id: format!("apr-{}", Uuid::new_v4()),
                    task_id: ctx.task_id.to_string(),
                    tool_call_id: ctx.tool_call_id.to_string(),
                    tool_name: tool_name.to_string(),
                    category: PermissionCategory::ExecuteTerminal,
                    operation_kind: "terminate_process".to_string(),
                    target_resource: pid.clone(),
                    reason: format!("Terminate running managed process '{pid}'"),
                    impact: "Stops the background command immediately.".to_string(),
                    reversible: false,
                    diff_preview: None,
                    command_preview: None,
                    can_remember: false,
                }),
                pending_patch: None,
                pending_command: None,
                pending_editor_op: None,
            })
        }

        "stage_changes" | "unstage_changes" | "commit_changes" => {
            let target = args
                .get("filePath")
                .or_else(|| args.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("git")
                .to_string();
            Ok(PreparedToolAction::RequiresApproval {
                approval: Box::new(ApprovalRequestPayload {
                    approval_id: format!("apr-{}", Uuid::new_v4()),
                    task_id: ctx.task_id.to_string(),
                    tool_call_id: ctx.tool_call_id.to_string(),
                    tool_name: tool_name.to_string(),
                    category: PermissionCategory::GitMutate,
                    operation_kind: tool_name.to_string(),
                    target_resource: target.clone(),
                    reason: format!("Perform Git action '{tool_name}' on '{target}'"),
                    impact: if tool_name == "commit_changes" {
                        "Creates a local Git commit from staged changes."
                    } else {
                        "Updates the Git staging index."
                    }
                    .to_string(),
                    reversible: true,
                    diff_preview: None,
                    command_preview: None,
                    can_remember: false,
                }),
                pending_patch: None,
                pending_command: None,
                pending_editor_op: None,
            })
        }

        "execute_notebook_cell" => {
            let sk = args
                .get("sessionKey")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Ok(PreparedToolAction::RequiresApproval {
                approval: Box::new(ApprovalRequestPayload {
                    approval_id: format!("apr-{}", Uuid::new_v4()),
                    task_id: ctx.task_id.to_string(),
                    tool_call_id: ctx.tool_call_id.to_string(),
                    tool_name: tool_name.to_string(),
                    category: PermissionCategory::NotebookExecute,
                    operation_kind: "notebook_execute".to_string(),
                    target_resource: sk.clone(),
                    reason: format!("Execute Python code cell in Jupyter session '{sk}'"),
                    impact: "Runs code inside the active Jupyter kernel.".to_string(),
                    reversible: false,
                    diff_preview: None,
                    command_preview: None,
                    can_remember: false,
                }),
                pending_patch: None,
                pending_command: None,
                pending_editor_op: None,
            })
        }

        unknown => Err(format!("Unknown or unsupported tool '{unknown}'.")),
    }
}

pub fn execute_prepared_tool<F>(
    tool_name: &str,
    args: &Value,
    pending_patch: Option<&PreparedFilePatch>,
    pending_command: Option<&CommandPreviewPayload>,
    ctx: &ToolExecContext<'_>,
    on_terminal_output: F,
) -> Result<Value, String>
where
    F: Fn(AgentTerminalOutputEvent) + Send + Sync + 'static,
{
    match tool_name {
        "list_files" => workspace_tools::handle_list_files(args, ctx),
        "list_directory" => workspace_tools::handle_list_directory(args, ctx),
        "search_files" => workspace_tools::handle_search_files(args, ctx),
        "search_code" => workspace_tools::handle_search_code(args, ctx),
        "read_file" => workspace_tools::handle_read_file(args, ctx),
        "read_file_range" => workspace_tools::handle_read_file_range(args, ctx),
        "inspect_file_metadata" => workspace_tools::handle_inspect_file_metadata(args, ctx),
        "inspect_directory_tree" => workspace_tools::handle_inspect_directory_tree(args, ctx),
        "inspect_workspace" => workspace_tools::handle_inspect_workspace(args, ctx),
        "find_empty_directories" => workspace_tools::handle_find_empty_directories(args, ctx),
        "find_duplicate_filenames" => workspace_tools::handle_find_duplicate_filenames(args, ctx),
        "inspect_project" => workspace_tools::handle_inspect_project(args, ctx),
        "get_diagnostics" => analysis_tools::handle_get_diagnostics(args, ctx),
        "get_document_symbols" => analysis_tools::handle_get_document_symbols(args, ctx),
        "find_references" => analysis_tools::handle_find_references(args, ctx),
        "inspect_git_status" => analysis_tools::handle_inspect_git_status(args, ctx),
        "inspect_git_diff" => analysis_tools::handle_inspect_git_diff(args, ctx),
        "inspect_git_history" => analysis_tools::handle_inspect_git_history(args, ctx),
        "list_git_branches" => git_tools::handle_list_git_branches(args, ctx),
        "create_file"
        | "create_directory"
        | "edit_file"
        | "append_file"
        | "apply_patch"
        | "rename_file"
        | "move_file"
        | "delete_file"
        | "delete_directory"
        | "create_editor_content" => {
            if let Some(p) = pending_patch {
                file_tools::execute_prepared_file_tool(p, ctx)
            } else {
                let (fresh_patch, _) = if tool_name == "create_editor_content" {
                    editor_tools::prepare_create_editor_content(args, ctx)?
                } else {
                    file_tools::build_file_patch_preview(tool_name, args, ctx)?
                };
                file_tools::execute_prepared_file_tool(&fresh_patch, ctx)
            }
        }
        "run_command" | "run_tests" | "run_build" | "run_lint" | "run_typecheck" => {
            if let Some(cmd) = pending_command {
                terminal_tools::handle_execute_command_tool(cmd, args, ctx, on_terminal_output)
            } else {
                let cmd = terminal_tools::resolve_command_spec(tool_name, args, ctx)?;
                terminal_tools::handle_execute_command_tool(&cmd, args, ctx, on_terminal_output)
            }
        }
        "get_process_status" | "read_process_output" | "terminate_process" => {
            terminal_tools::handle_process_control(tool_name, args, ctx)
        }
        "stage_changes" | "unstage_changes" | "commit_changes" => {
            git_tools::handle_git_mutation_tool(tool_name, args, ctx)
        }
        "inspect_notebook" => notebook_tools::handle_inspect_notebook(args, ctx),
        "read_notebook_cells" => notebook_tools::handle_read_notebook_cells(args, ctx),
        "get_notebook_kernel_state" => notebook_tools::handle_get_notebook_kernel_state(args, ctx),
        "execute_notebook_cell" => notebook_tools::handle_execute_notebook_cell(args, ctx),
        unknown => Err(format!("Unknown or unsupported tool '{unknown}'.")),
    }
}

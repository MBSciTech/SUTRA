import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AgentApiKeyStatus,
  AgentConnectionTestResult,
  AgentJournalUpdatedEvent,
  AgentRunEvent,
  AgentSettings,
  AgentStreamEvent,
  AgentTaskPlanEvent,
  AgentTerminalOutputEvent,
  AgentUsageUpdatedEvent,
  AiConversationBundle,
  AiConversationRecord,
  AiPermissionRuleRecord,
  AiTaskRecord,
  AiToolCallRecord,
  AiUsageSummary,
  AiWorkspaceRootRecord,
  ApprovalDecision,
  ApprovalRequestPayload,
  ContextAttachment,
  ContextBuildPreview,
  EditorOpRequestEvent,
  EditorOpResult,
  SendAgentPromptRequest,
  ThinkingLevel,
} from "@/services/agent/agentTypes";

export function getAgentApiKeyStatus(): Promise<AgentApiKeyStatus> {
  return invoke<AgentApiKeyStatus>("ai_get_api_key_status");
}

export function saveAgentApiKey(apiKey: string): Promise<AgentApiKeyStatus> {
  return invoke<AgentApiKeyStatus>("ai_save_api_key", { apiKey });
}

export function deleteAgentApiKey(): Promise<AgentApiKeyStatus> {
  return invoke<AgentApiKeyStatus>("ai_delete_api_key");
}

export function testAgentConnection(
  model?: string | null,
): Promise<AgentConnectionTestResult> {
  return invoke<AgentConnectionTestResult>("ai_test_connection", {
    model: model ?? null,
  });
}

export function getAgentSettings(): Promise<AgentSettings> {
  return invoke<AgentSettings>("ai_get_settings");
}

export function saveAgentSettings(settings: AgentSettings): Promise<void> {
  return invoke<void>("ai_save_settings", { settings });
}

export function listAgentConversations(
  workspaceRoot: string | null,
  searchQuery?: string,
): Promise<AiConversationRecord[]> {
  return invoke<AiConversationRecord[]>("ai_list_conversations", {
    workspaceRoot,
    searchQuery: searchQuery?.trim() ? searchQuery.trim() : null,
  });
}

export function createAgentConversation(params: {
  workspaceRoot: string | null;
  title?: string;
  model?: string;
  thinkingLevel?: ThinkingLevel;
}): Promise<AiConversationRecord> {
  return invoke<AiConversationRecord>("ai_create_conversation", {
    workspaceRoot: params.workspaceRoot,
    title: params.title ?? null,
    model: params.model ?? null,
    thinkingLevel: params.thinkingLevel ?? null,
  });
}

export function renameAgentConversation(
  conversationId: string,
  newTitle: string,
): Promise<void> {
  return invoke<void>("ai_rename_conversation", {
    conversationId,
    newTitle,
  });
}

export function deleteAgentConversation(conversationId: string): Promise<void> {
  return invoke<void>("ai_delete_conversation", { conversationId });
}

export function loadAgentConversationBundle(
  conversationId: string,
): Promise<AiConversationBundle> {
  return invoke<AiConversationBundle>("ai_load_conversation_bundle", {
    conversationId,
  });
}

export function previewAgentContext(params: {
  workspaceRoot: string | null;
  attachments: ContextAttachment[];
  activeFilePath: string | null;
  selectedText: string | null;
  diagnosticsSummary: string | null;
}): Promise<ContextBuildPreview> {
  return invoke<ContextBuildPreview>("ai_preview_context", params);
}

export function sendAgentPrompt(
  request: SendAgentPromptRequest,
  diagnosticsSummary: string | null,
): Promise<[AiConversationRecord, AiTaskRecord]> {
  return invoke<[AiConversationRecord, AiTaskRecord]>("ai_send_prompt", {
    request,
    diagnosticsSummary,
  });
}

export function resolveAgentApproval(
  approvalId: string,
  decision: ApprovalDecision,
): Promise<void> {
  return invoke<void>("ai_resolve_approval", { approvalId, decision });
}

export function setAgentActiveWorkspace(
  workspaceRoot: string | null,
): Promise<string | null> {
  return invoke<string | null>("ai_set_active_workspace", { workspaceRoot });
}

export function resolveAgentEditorOp(
  requestId: string,
  result: EditorOpResult,
): Promise<void> {
  return invoke<void>("ai_resolve_editor_op", { requestId, result });
}

export function cancelAgentTask(taskId: string): Promise<boolean> {
  return invoke<boolean>("ai_cancel_task", { taskId });
}

export function revertAgentJournalEntry(entryId: string): Promise<void> {
  return invoke<void>("ai_revert_journal_entry", { entryId });
}

export function listAgentPermissionRules(
  workspaceRoot: string | null,
): Promise<AiPermissionRuleRecord[]> {
  return invoke<AiPermissionRuleRecord[]>("ai_list_permission_rules", {
    workspaceRoot,
  });
}

export function revokeAgentPermissionRule(ruleId: string): Promise<void> {
  return invoke<void>("ai_revoke_permission_rule", { ruleId });
}

export function listAgentWorkspaceRoots(
  workspaceRoot: string | null,
): Promise<AiWorkspaceRootRecord[]> {
  return invoke<AiWorkspaceRootRecord[]>("ai_list_workspace_roots", {
    workspaceRoot,
  });
}

export function addAgentWorkspaceRoot(params: {
  workspaceRoot: string | null;
  rootPath: string;
  canRead: boolean;
  canWrite: boolean;
}): Promise<AiWorkspaceRootRecord> {
  return invoke<AiWorkspaceRootRecord>("ai_add_workspace_root", params);
}

export function removeAgentWorkspaceRoot(rootId: string): Promise<void> {
  return invoke<void>("ai_remove_workspace_root", { rootId });
}

export function getAgentUsageSummary(
  conversationId?: string | null,
): Promise<AiUsageSummary> {
  return invoke<AiUsageSummary>("ai_get_usage_summary", {
    conversationId: conversationId ?? null,
  });
}

export function onAgentRunState(
  handler: (ev: AgentRunEvent) => void,
): Promise<UnlistenFn> {
  return listen<AgentRunEvent>("agent://run-state", (e) => handler(e.payload));
}

export function onAgentStreamDelta(
  handler: (ev: AgentStreamEvent) => void,
): Promise<UnlistenFn> {
  return listen<AgentStreamEvent>("agent://stream-delta", (e) =>
    handler(e.payload),
  );
}

export function onAgentTaskPlan(
  handler: (ev: AgentTaskPlanEvent) => void,
): Promise<UnlistenFn> {
  return listen<AgentTaskPlanEvent>("agent://task-plan", (e) =>
    handler(e.payload),
  );
}

export function onAgentToolCall(
  handler: (ev: AiToolCallRecord) => void,
): Promise<UnlistenFn> {
  return listen<AiToolCallRecord>("agent://tool-call", (e) =>
    handler(e.payload),
  );
}

export function onAgentApprovalRequest(
  handler: (ev: ApprovalRequestPayload) => void,
): Promise<UnlistenFn> {
  return listen<ApprovalRequestPayload>("agent://approval-request", (e) =>
    handler(e.payload),
  );
}

export function onAgentTerminalOutput(
  handler: (ev: AgentTerminalOutputEvent) => void,
): Promise<UnlistenFn> {
  return listen<AgentTerminalOutputEvent>("agent://terminal-output", (e) =>
    handler(e.payload),
  );
}

export function onAgentJournalUpdated(
  handler: (ev: AgentJournalUpdatedEvent) => void,
): Promise<UnlistenFn> {
  return listen<AgentJournalUpdatedEvent>("agent://journal-updated", (e) =>
    handler(e.payload),
  );
}

export function onAgentUsageUpdated(
  handler: (ev: AgentUsageUpdatedEvent) => void,
): Promise<UnlistenFn> {
  return listen<AgentUsageUpdatedEvent>("agent://usage-updated", (e) =>
    handler(e.payload),
  );
}

export function onAgentEditorOpRequest(
  handler: (ev: EditorOpRequestEvent) => void,
): Promise<UnlistenFn> {
  return listen<EditorOpRequestEvent>("agent://editor-op-request", (e) =>
    handler(e.payload),
  );
}

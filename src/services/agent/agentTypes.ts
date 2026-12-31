export type ThinkingLevel = "low" | "medium" | "high" | "xhigh";

export type AutonomyPolicy = "balanced";

export type TaskRunStatus =
  | "queued"
  | "planning"
  | "awaiting_approval"
  | "executing"
  | "awaiting_model"
  | "verifying"
  | "completed"
  | "failed"
  | "cancelled";

export type PermissionCategory =
  | "read_workspace"
  | "write_files"
  | "execute_terminal"
  | "git_mutate"
  | "notebook_execute"
  | "external_root_access"
  | "sensitive_file_access";

export type ApprovalDecision =
  | "approve_once"
  | "remember_scoped"
  | "reject"
  | "cancel_task";

export interface AgentSettings {
  model: string;
  thinkingLevel: ThinkingLevel;
  autonomyPolicy: AutonomyPolicy;
  contextBudgetChars: number;
  maxToolCalls: number;
  maxDurationSecs: number;
  maxRetries: number;
  requestTimeoutSecs: number;
  extraSensitivePatterns: string[];
}

export interface AgentApiKeyStatus {
  configured: boolean;
  storedInOsKeyring: boolean;
  maskedPreview: string | null;
}

export type AgentConnectionTestStatus =
  | "connected"
  | "auth_failed"
  | "model_unavailable"
  | "network_error"
  | "request_failed";

export interface AgentConnectionTestResult {
  ok: boolean;
  status: AgentConnectionTestStatus | string;
  model: string;
  latencyMs: number;
  interactionId: string | null;
  message: string;
}

export interface ContextAttachment {
  kind: "file" | "directory" | "selection" | "diagnostics" | "git" | string;
  path: string | null;
  label: string;
  startLine: number | null;
  endLine: number | null;
  contentExcerpt: string | null;
}

export interface ContextPreviewItem {
  label: string;
  kind: string;
  path: string | null;
  charCount: number;
  truncated: boolean;
}

export interface ContextBuildPreview {
  items: ContextPreviewItem[];
  totalChars: number;
  estimatedTokens: number;
  budgetChars: number;
  excludedSensitiveCount: number;
}

export interface PlanStepPayload {
  title: string;
  status: "pending" | "in_progress" | "done" | "failed" | "skipped" | string;
  details: string | null;
}

export interface ProposedDiffPreview {
  filePath: string;
  operation: "create" | "edit" | "delete" | "rename" | string;
  beforeContent: string;
  afterContent: string;
  diffText: string;
  addedLines: number;
  removedLines: number;
}

export interface CommandPreviewPayload {
  command: string;
  cwd: string;
  modifiesFiles: boolean;
  installsDependencies: boolean;
  timeoutSecs: number;
}

export interface ApprovalRequestPayload {
  approvalId: string;
  taskId: string;
  toolCallId: string;
  toolName: string;
  category: PermissionCategory;
  operationKind: string;
  targetResource: string;
  reason: string;
  impact: string;
  reversible: boolean;
  diffPreview: ProposedDiffPreview | null;
  commandPreview: CommandPreviewPayload | null;
  canRemember: boolean;
}

export interface AiConversationRecord {
  id: string;
  workspaceScope: string;
  title: string;
  model: string;
  thinkingLevel: string;
  lastInteractionId: string | null;
  createdAt: number;
  updatedAt: number;
}

export interface AiMessageRecord {
  id: string;
  conversationId: string;
  role: "user" | "assistant" | string;
  content: string;
  thinkingSummary: string | null;
  interactionId: string | null;
  attachmentsJson: string;
  status: string;
  createdAt: number;
}

export interface AiTaskRecord {
  id: string;
  conversationId: string;
  goal: string;
  status: TaskRunStatus | string;
  planTitle: string | null;
  errorMessage: string | null;
  toolCallCount: number;
  startedAt: number;
  completedAt: number | null;
  updatedAt: number;
}

export interface AiTaskStepRecord {
  taskId: string;
  stepIndex: number;
  title: string;
  status: string;
  details: string | null;
}

export interface AiToolCallRecord {
  id: string;
  taskId: string;
  conversationId: string;
  toolName: string;
  argumentsJson: string;
  permissionStatus: string;
  executionStatus: string;
  resultSummary: string | null;
  resultJson: string | null;
  errorMessage: string | null;
  durationMs: number;
  startedAt: number;
  completedAt: number | null;
}

export interface AiApprovalRecord {
  id: string;
  taskId: string;
  toolCallId: string;
  operationKind: string;
  targetResource: string;
  reason: string;
  impact: string;
  reversible: boolean;
  previewJson: string;
  decision: string;
  rememberScope: string | null;
  createdAt: number;
  decidedAt: number | null;
}

export interface AiPermissionRuleRecord {
  id: string;
  workspaceScope: string;
  category: string;
  targetPattern: string;
  decision: string;
  createdAt: number;
}

export interface AiWorkspaceRootRecord {
  id: string;
  workspaceScope: string;
  rootPath: string;
  canRead: boolean;
  canWrite: boolean;
  addedAt: number;
}

export interface AiChangeJournalRecord {
  id: string;
  taskId: string;
  conversationId: string;
  filePath: string;
  operation: string;
  beforeContent: string | null;
  afterContent: string | null;
  beforeSha256: string | null;
  afterSha256: string | null;
  diffText: string;
  addedLines: number;
  removedLines: number;
  reverted: boolean;
  createdAt: number;
}

export interface AiUsageSummary {
  totalRequests: number;
  totalInputTokens: number;
  totalOutputTokens: number;
  totalCachedTokens: number;
  totalThoughtTokens: number;
}

export interface AiConversationBundle {
  conversation: AiConversationRecord;
  messages: AiMessageRecord[];
  tasks: AiTaskRecord[];
  stepsByTask: Record<string, AiTaskStepRecord[]>;
  toolCallsByTask: Record<string, AiToolCallRecord[]>;
  approvalsByTask: Record<string, AiApprovalRecord[]>;
  changeJournal: AiChangeJournalRecord[];
  usageSummary: AiUsageSummary;
}

export interface ActiveEditorContext {
  documentId: string;
  version: number;
  filePath: string | null;
  relativePath: string | null;
  language: string;
  isDirty: boolean;
  isReadOnly: boolean;
  isNotebook: boolean;
  content: string;
  cursorLine: number;
  cursorColumn: number;
  selectionStartOffset: number;
  selectionEndOffset: number;
  selectedText: string;
  hasSelection: boolean;
}

export interface EditorOpRequestEvent {
  requestId: string;
  taskId: string;
  workspaceRoot: string;
  operation:
    | "insert_at_cursor"
    | "replace_selection"
    | "edit_active_file"
    | "open_created_file"
    | string;
  targetDocumentId: string | null;
  expectedVersion: number | null;
  targetFilePath: string | null;
  relativePath: string | null;
  content: string | null;
  targetText: string | null;
  replacementText: string | null;
  startLine: number | null;
  endLine: number | null;
  language: string | null;
  description: string | null;
}

export interface EditorOpResult {
  ok: boolean;
  operationId: string;
  filePath: string | null;
  relativePath: string | null;
  documentId: string | null;
  newVersion: number | null;
  beforeContent: string | null;
  afterContent: string | null;
  linesAffected: number;
  summary: string;
  error: string | null;
}

export interface SendAgentPromptRequest {
  conversationId: string | null;
  workspaceRoot: string | null;
  prompt: string;
  model: string | null;
  thinkingLevel: ThinkingLevel | null;
  attachments: ContextAttachment[];
  activeFilePath: string | null;
  selectedText: string | null;
  activeNotebookCells: unknown | null;
  activeEditorContext?: ActiveEditorContext | null;
}

export interface AgentRunEvent {
  conversationId: string;
  taskId: string;
  status: TaskRunStatus;
  phaseLabel: string;
  errorMessage: string | null;
  toolCallCount: number;
}

export interface AgentPhaseTraceEntry {
  status: TaskRunStatus | string;
  phaseLabel: string;
  timestampMs: number;
}

export interface AgentStreamEvent {
  conversationId: string;
  taskId: string;
  messageId: string;
  kind: "text_delta" | "thought_delta" | "message_done" | string;
  delta: string;
}

export interface AgentTaskPlanEvent {
  conversationId: string;
  taskId: string;
  planTitle: string;
  steps: PlanStepPayload[];
}

export interface AgentTerminalOutputEvent {
  taskId: string;
  toolCallId: string;
  processId: string;
  stream: string;
  text: string;
}

export interface AgentJournalUpdatedEvent {
  conversationId: string;
  taskId: string;
  entry: AiChangeJournalRecord;
}

export function formatAgentEngineLabel(model: string): string {
  const trimmed = model.trim();
  if (!trimmed || trimmed === "gemini-4-neon" || trimmed.toLowerCase().startsWith("gemini")) {
    return "SUTRA Engine";
  }
  return trimmed;
}

export interface AgentUsageUpdatedEvent {
  conversationId: string;
  summary: AiUsageSummary;
}

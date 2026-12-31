import {
  AlertTriangle,
  ArrowUp,
  Bot,
  Brain,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Edit3,
  FilePlus2,
  FolderOpen,
  History,
  MessageSquarePlus,
  Paperclip,
  Plus,
  RotateCcw,
  Scissors,
  Search,
  Settings,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { AgentExecutionTrace } from "@/components/agent/AgentExecutionTrace";
import { AgentMessageBody } from "@/components/agent/AgentMessageBody";
import type { AgentStreamingBuffer } from "@/features/agent/useAgentWorkspace";
import {
  formatAgentEngineLabel,
  type AgentApiKeyStatus,
  type AgentPhaseTraceEntry,
  type AgentRunEvent,
  type AgentSettings,
  type AgentTerminalOutputEvent,
  type AiConversationRecord,
  type AiMessageRecord,
  type AiTaskRecord,
  type AiTaskStepRecord,
  type AiToolCallRecord,
  type ApprovalRequestPayload,
  type ContextAttachment,
  type ContextBuildPreview,
  type ThinkingLevel,
} from "@/services/agent/agentTypes";

interface AgentConversationViewProps {
  workspaceRoot: string | null;
  activeFilePath: string | null;
  selectedText: string | null;
  apiKeyStatus: AgentApiKeyStatus;
  settings: AgentSettings;
  conversations: AiConversationRecord[];
  searchQuery: string;
  onChangeSearchQuery: (q: string) => void;
  activeConversationId: string | null;
  messages: AiMessageRecord[];
  tasks?: AiTaskRecord[];
  stepsByTask?: Record<string, AiTaskStepRecord[]>;
  toolCallsByTask?: Record<string, AiToolCallRecord[]>;
  phaseTraceByTask?: Record<string, AgentPhaseTraceEntry[]>;
  terminalEvents?: AgentTerminalOutputEvent[];
  pendingApproval?: ApprovalRequestPayload | null;
  compactTraceSummary?: boolean;
  streaming: AgentStreamingBuffer | null;
  runState: AgentRunEvent | null;
  isRunning: boolean;
  attachments: ContextAttachment[];
  contextPreview: ContextBuildPreview | null;
  onSelectConversation: (id: string) => void;
  onNewConversation: () => void;
  onRenameConversation: (id: string, nextTitle: string) => void;
  onDeleteConversation: (id: string) => void;
  onSendPrompt: (prompt: string, thinkingLevel: ThinkingLevel) => void;
  onRegenerate: () => void;
  onStop: () => void;
  onAddAttachment: (att: ContextAttachment) => void;
  onRemoveAttachment: (idx: number) => void;
  onOpenSettings: () => void;
  onOpenFile?: (filePath: string) => void;
  onOpenApprovals?: () => void;
  onOpenActivity?: () => void;
}

function formatTime(unixSecs: number): string {
  try {
    return new Date(unixSecs * 1000).toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
    });
  } catch {
    return "";
  }
}

export function AgentConversationView({
  workspaceRoot,
  activeFilePath,
  selectedText,
  apiKeyStatus,
  settings,
  conversations,
  searchQuery,
  onChangeSearchQuery,
  activeConversationId,
  messages,
  tasks = [],
  stepsByTask = {},
  toolCallsByTask = {},
  phaseTraceByTask = {},
  terminalEvents = [],
  pendingApproval = null,
  compactTraceSummary = false,
  streaming,
  runState,
  isRunning,
  attachments,
  contextPreview,
  onSelectConversation,
  onNewConversation,
  onRenameConversation,
  onDeleteConversation,
  onSendPrompt,
  onRegenerate,
  onStop,
  onAddAttachment,
  onRemoveAttachment,
  onOpenSettings,
  onOpenFile,
  onOpenApprovals,
  onOpenActivity,
}: AgentConversationViewProps) {
  const [draft, setDraft] = useState("");
  const [thinking, setThinking] = useState<ThinkingLevel>(
    settings.thinkingLevel,
  );
  const [historyOpen, setHistoryOpen] = useState(false);
  const [showContextModal, setShowContextModal] = useState(false);
  const [customPathDraft, setCustomPathDraft] = useState("");
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [expandedThoughtIds, setExpandedThoughtIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const scrollContainerRef = useRef<HTMLDivElement | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const stickToBottomRef = useRef(true);

  const activeFileLabel = activeFilePath
    ? (activeFilePath.replace(/\\/g, "/").split("/").pop() ?? activeFilePath)
    : null;
  const activeFileAttIdx = activeFilePath
    ? attachments.findIndex(
        (att) => att.kind === "file" && att.path === activeFilePath,
      )
    : -1;
  const selectionAttIdx = selectedText
    ? attachments.findIndex(
        (att) => att.kind === "selection" && att.contentExcerpt === selectedText,
      )
    : -1;
  const estimatedTokens = contextPreview?.estimatedTokens ?? 0;
  const budgetTokens = contextPreview?.budgetChars
    ? Math.max(1, Math.round(contextPreview.budgetChars / 4))
    : 30000;
  const budgetRatio = Math.min(1, estimatedTokens / budgetTokens);
  const budgetTone =
    budgetRatio >= 0.85 ? "is-high" : budgetRatio >= 0.55 ? "is-mid" : "is-ok";
  const canSend = Boolean(draft.trim()) && apiKeyStatus.configured && !isRunning;

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    if (!draft) {
      el.style.height = "44px";
      return;
    }
    el.style.height = "auto";
    const nextHeight = Math.min(Math.max(el.scrollHeight, 44), 200);
    el.style.height = `${nextHeight}px`;
  }, [draft]);

  const attachCustomPath = () => {
    const clean = customPathDraft.trim();
    if (!clean) return;
    onAddAttachment({
      kind: "file",
      path: clean,
      label: clean.replace(/\\/g, "/").split("/").pop() ?? clean,
      startLine: null,
      endLine: null,
      contentExcerpt: null,
    });
    setCustomPathDraft("");
  };

  const activeConv =
    conversations.find((c) => c.id === activeConversationId) ?? null;

  const activeTask =
    (runState ? tasks.find((t) => t.id === runState.taskId) : null) ??
    tasks[0] ??
    null;
  const activeTaskId = runState?.taskId ?? activeTask?.id ?? null;

  // Map chronological tasks (oldest first) to user messages in order
  const chronologicalTasks = [...tasks].sort(
    (a, b) => a.startedAt - b.startedAt,
  );
  const userMessageTaskMap = new Map<string, AiTaskRecord>();
  let userTurnIdx = 0;
  for (const msg of messages) {
    if (msg.role === "user") {
      const matched = chronologicalTasks[userTurnIdx] ?? null;
      if (matched) {
        userMessageTaskMap.set(msg.id, matched);
      }
      userTurnIdx += 1;
    }
  }
  const latestUserMsgId =
    [...messages].reverse().find((m) => m.role === "user")?.id ?? null;

  useEffect(() => {
    const el = scrollContainerRef.current;
    if (!el || !stickToBottomRef.current) return;
    el.scrollTop = el.scrollHeight;
  }, [
    messages.length,
    streaming?.text,
    streaming?.thinking,
    runState?.phaseLabel,
    runState?.status,
    activeTaskId ? (toolCallsByTask[activeTaskId]?.length ?? 0) : 0,
  ]);

  const handleScroll = () => {
    const el = scrollContainerRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    stickToBottomRef.current = distanceFromBottom < 80;
  };

  const submitDraft = () => {
    const trimmed = draft.trim();
    if (!trimmed || isRunning) return;
    stickToBottomRef.current = true;
    setDraft("");
    onSendPrompt(trimmed, thinking);
  };

  const toggleThought = (id: string) => {
    setExpandedThoughtIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleCopyMessage = (id: string, text: string) => {
    void navigator.clipboard?.writeText(text).catch(() => {});
    setCopiedId(id);
    window.setTimeout(() => setCopiedId(null), 1500);
  };

  return (
    <div className="sutra-agent-conv-pane">
      <div className="sutra-agent-pane-bar">
        <button
          type="button"
          className={`sutra-btn sutra-btn--ghost sutra-btn--xs ${
            historyOpen ? "is-active" : ""
          }`}
          onClick={() => setHistoryOpen((v) => !v)}
          aria-label="Toggle conversation history"
        >
          <History size={13} strokeWidth={1.8} />
          <span>History ({conversations.length})</span>
        </button>

        <span className="sutra-agent-conv-title" title={activeConv?.title ?? ""}>
          {activeConv?.title ?? "New Task"}
        </span>

        <button
          type="button"
          className="sutra-btn sutra-btn--secondary sutra-btn--xs"
          onClick={onNewConversation}
          disabled={isRunning}
          aria-label="Start new agent conversation"
        >
          <MessageSquarePlus size={12} strokeWidth={1.85} />
          <span>New</span>
        </button>
      </div>

      {historyOpen ? (
        <div
          className="sutra-agent-history-drawer"
          aria-label="Agent Conversation History"
        >
          <div className="sutra-agent-history-search">
            <Search size={12} strokeWidth={1.8} />
            <input
              type="text"
              placeholder="Search conversations..."
              aria-label="Search conversations"
              value={searchQuery}
              onChange={(e) => onChangeSearchQuery(e.target.value)}
            />
          </div>
          {conversations.length === 0 ? (
            <div className="sutra-agent-empty-sub">
              No saved conversations yet for this workspace.
            </div>
          ) : (
            <div className="sutra-agent-history-list">
              {conversations.map((conv) => (
                <div
                  key={conv.id}
                  className={`sutra-agent-history-row ${
                    conv.id === activeConversationId ? "is-active" : ""
                  }`}
                >
                  {renamingId === conv.id ? (
                    <input
                      type="text"
                      className="sutra-agent-rename-input"
                      value={renameDraft}
                      autoFocus
                      onChange={(e) => setRenameDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && renameDraft.trim()) {
                          onRenameConversation(conv.id, renameDraft.trim());
                          setRenamingId(null);
                        } else if (e.key === "Escape") {
                          setRenamingId(null);
                        }
                      }}
                      onBlur={() => setRenamingId(null)}
                    />
                  ) : (
                    <button
                      type="button"
                      className="sutra-agent-history-select"
                      onClick={() => {
                        onSelectConversation(conv.id);
                        setHistoryOpen(false);
                      }}
                    >
                      <span className="sutra-agent-history-name">
                        {conv.title}
                      </span>
                      <span className="sutra-agent-history-meta">
                        {formatAgentEngineLabel(conv.model)} · {conv.thinkingLevel}
                      </span>
                    </button>
                  )}

                  <div className="sutra-agent-history-actions">
                    <button
                      type="button"
                      className="sutra-icon-btn sutra-icon-btn--compact"
                      onClick={() => {
                        setRenamingId(conv.id);
                        setRenameDraft(conv.title);
                      }}
                      aria-label={`Rename ${conv.title}`}
                    >
                      <Edit3 size={11} strokeWidth={1.8} />
                    </button>
                    <button
                      type="button"
                      className="sutra-icon-btn sutra-icon-btn--compact"
                      onClick={() => onDeleteConversation(conv.id)}
                      aria-label={`Delete ${conv.title}`}
                    >
                      <Trash2 size={11} strokeWidth={1.8} />
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      ) : null}

      <div
        ref={scrollContainerRef}
        onScroll={handleScroll}
        className="sutra-agent-messages-scroll"
      >
        {!apiKeyStatus.configured ? (
          <div className="sutra-agent-empty-state" role="region" aria-label="Configure SUTRA AI">
            <Bot size={22} strokeWidth={1.65} />
            <h3>Configure SUTRA AI</h3>
            <p>
              Save your API key in OS credential storage to enable SUTRA Agent.
            </p>
            <button
              type="button"
              className="sutra-btn sutra-btn--primary sutra-btn--sm"
              onClick={onOpenSettings}
            >
              <Settings size={13} strokeWidth={1.8} />
              <span>Configure API Key</span>
            </button>
          </div>
        ) : messages.length === 0 && !streaming && !isRunning && !runState ? (
          <div className="sutra-agent-empty-state">
            <Bot size={22} strokeWidth={1.65} />
            <h3>SUTRA Agent</h3>
            <p>
              {workspaceRoot
                ? "Inspect project structure, plan multi-step edits with diff previews, and run approved commands with live feedback."
                : "Open a workspace folder for project-wide inspection, file edits, and command verification."}
            </p>
            {workspaceRoot ? (
              <div className="sutra-agent-starter-grid">
                <button
                  type="button"
                  className="sutra-agent-starter-chip"
                  onClick={() => {
                    setDraft(
                      "Inspect this project, explain its architecture, identify likely issues, and create a plan to fix them.",
                    );
                    textareaRef.current?.focus();
                  }}
                >
                  Inspect architecture &amp; create plan
                </button>
                <button
                  type="button"
                  className="sutra-agent-starter-chip"
                  onClick={() => {
                    setDraft(
                      "Inspect failing tests or diagnostics and propose verified fixes.",
                    );
                    textareaRef.current?.focus();
                  }}
                >
                  Investigate errors &amp; tests
                </button>
              </div>
            ) : (
              <div className="sutra-agent-warn-inline">
                <FolderOpen size={13} strokeWidth={1.8} />
                <span>No workspace open — file modification tools limited.</span>
              </div>
            )}
          </div>
        ) : (
          <div className="sutra-agent-thread">
            {messages.map((msg) => {
              const thoughtOpen = expandedThoughtIds.has(msg.id);
              const pairedTask =
                msg.role === "user"
                  ? (userMessageTaskMap.get(msg.id) ??
                    (msg.id === latestUserMsgId ? activeTask : null))
                  : null;
              const traceTaskId = pairedTask?.id ?? (msg.id === latestUserMsgId ? activeTaskId : null);
              const isTraceForActiveRun = Boolean(
                traceTaskId &&
                  runState &&
                  runState.taskId === traceTaskId &&
                  isRunning,
              );
              const showTraceForTurn =
                msg.role === "user" &&
                (traceTaskId !== null || (msg.id === latestUserMsgId && (isRunning || runState !== null)));

              return (
                <div key={msg.id} className="sutra-agent-turn-item">
                  <article className={`sutra-agent-msg is-${msg.role}`}>
                    <div className="sutra-agent-msg-head">
                      <span className="sutra-agent-msg-role">
                        {msg.role === "user" ? "You" : "SUTRA Agent"}
                      </span>
                      <span className="sutra-agent-msg-time">
                        {formatTime(msg.createdAt)}
                      </span>
                      {msg.role === "assistant" ? (
                        <button
                          type="button"
                          className="sutra-icon-btn sutra-icon-btn--compact"
                          onClick={() => handleCopyMessage(msg.id, msg.content)}
                          aria-label="Copy assistant response"
                          title="Copy response"
                        >
                          {copiedId === msg.id ? (
                            <Check size={11} strokeWidth={2} />
                          ) : (
                            <Copy size={11} strokeWidth={1.8} />
                          )}
                        </button>
                      ) : null}
                    </div>

                    {msg.thinkingSummary ? (
                      <div className="sutra-agent-thought-box">
                        <button
                          type="button"
                          className="sutra-agent-thought-toggle"
                          onClick={() => toggleThought(msg.id)}
                        >
                          {thoughtOpen ? (
                            <ChevronDown size={12} />
                          ) : (
                            <ChevronRight size={12} />
                          )}
                          <span>Thinking summary</span>
                        </button>
                        {thoughtOpen ? (
                          <div className="sutra-agent-thought-body">
                            {msg.thinkingSummary}
                          </div>
                        ) : null}
                      </div>
                    ) : null}

                    <AgentMessageBody content={msg.content} />
                  </article>

                  {showTraceForTurn ? (
                    <AgentExecutionTrace
                      workspaceRoot={workspaceRoot}
                      task={pairedTask}
                      runState={
                        msg.id === latestUserMsgId || (traceTaskId && runState?.taskId === traceTaskId)
                          ? runState
                          : null
                      }
                      steps={traceTaskId ? (stepsByTask[traceTaskId] ?? []) : []}
                      toolCalls={
                        traceTaskId ? (toolCallsByTask[traceTaskId] ?? []) : []
                      }
                      phaseTrace={
                        traceTaskId ? (phaseTraceByTask[traceTaskId] ?? []) : []
                      }
                      terminalEvents={isTraceForActiveRun ? terminalEvents : []}
                      pendingApproval={pendingApproval}
                      liveThinking={isTraceForActiveRun ? streaming?.thinking : undefined}
                      isActiveRun={isTraceForActiveRun}
                      compactSummaryOnly={compactTraceSummary}
                      onOpenFile={onOpenFile}
                      onOpenApprovals={onOpenApprovals}
                      onOpenActivity={onOpenActivity}
                    />
                  ) : null}
                </div>
              );
            })}

            {!latestUserMsgId && (isRunning || runState) ? (
              <AgentExecutionTrace
                workspaceRoot={workspaceRoot}
                task={activeTask}
                runState={runState}
                steps={activeTaskId ? (stepsByTask[activeTaskId] ?? []) : []}
                toolCalls={
                  activeTaskId ? (toolCallsByTask[activeTaskId] ?? []) : []
                }
                phaseTrace={
                  activeTaskId ? (phaseTraceByTask[activeTaskId] ?? []) : []
                }
                terminalEvents={terminalEvents}
                pendingApproval={pendingApproval}
                liveThinking={streaming?.thinking}
                isActiveRun={isRunning}
                compactSummaryOnly={compactTraceSummary}
                onOpenFile={onOpenFile}
                onOpenApprovals={onOpenApprovals}
                onOpenActivity={onOpenActivity}
              />
            ) : null}

            {streaming ? (
              <article className="sutra-agent-msg is-assistant is-streaming">
                <div className="sutra-agent-msg-head">
                  <span className="sutra-agent-msg-role">SUTRA Agent</span>
                  <span className="sutra-agent-streaming-dot" />
                </div>
                {streaming.thinking ? (
                  <div className="sutra-agent-thought-box">
                    <div className="sutra-agent-thought-body">
                      {streaming.thinking}
                    </div>
                  </div>
                ) : null}
                <AgentMessageBody
                  content={streaming.text || "Generating response..."}
                />
              </article>
            ) : null}

            {runState?.status === "failed" && runState.errorMessage ? (
              <div className="sutra-nb-setup-banner is-error" role="alert">
                <AlertTriangle size={14} strokeWidth={1.85} />
                <span>{runState.errorMessage}</span>
              </div>
            ) : null}
          </div>
        )}
      </div>

      {/* Context attachments & unified composer card */}
      <div className="sutra-agent-composer-wrap">
        {showContextModal ? (
          <div
            className="sutra-agent-context-drawer"
            role="region"
            aria-label="Context Budget Inspector"
          >
            <div className="sutra-agent-context-drawer-head">
              <span className="sutra-agent-context-drawer-title">
                <Paperclip size={11} strokeWidth={1.9} />
                <span>Context Inspector</span>
              </span>
              <div className="sutra-agent-context-drawer-meta">
                <span className={`sutra-agent-budget-meter ${budgetTone}`}>
                  <span
                    className="sutra-agent-budget-fill"
                    style={{ width: `${Math.max(4, Math.round(budgetRatio * 100))}%` }}
                  />
                </span>
                <span className="sutra-agent-budget">
                  ~{estimatedTokens.toLocaleString()} tok
                </span>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => setShowContextModal(false)}
                  aria-label="Close context inspector"
                >
                  <X size={11} strokeWidth={2} />
                </button>
              </div>
            </div>

            <div className="sutra-agent-context-add-row">
              <input
                type="text"
                className="sutra-agent-context-input"
                placeholder="Attach workspace file or folder path..."
                value={customPathDraft}
                onChange={(e) => setCustomPathDraft(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    attachCustomPath();
                  }
                }}
              />
              <button
                type="button"
                className="sutra-agent-drawer-attach-btn"
                onClick={attachCustomPath}
                disabled={!customPathDraft.trim()}
              >
                <Plus size={12} strokeWidth={2} />
                <span>Attach</span>
              </button>
            </div>

            {contextPreview ? (
              <div className="sutra-agent-context-list">
                {contextPreview.items.map((it, idx) => (
                  <div key={idx} className="sutra-agent-context-item">
                    <span className="sutra-agent-context-item-label" title={it.label}>
                      {it.label}
                    </span>
                    <span className="sutra-agent-context-item-size">
                      {it.charCount.toLocaleString()} chars
                      {it.truncated ? " · truncated" : ""}
                    </span>
                  </div>
                ))}
                {contextPreview.excludedSensitiveCount > 0 ? (
                  <div className="sutra-agent-warn-inline">
                    <AlertTriangle size={11} />
                    <span>
                      Excluded {contextPreview.excludedSensitiveCount} sensitive
                      file(s) automatically.
                    </span>
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>
        ) : null}

        <div
          className={`sutra-agent-composer-card ${isRunning ? "is-running" : ""} ${
            !apiKeyStatus.configured ? "is-unconfigured" : ""
          }`}
        >
          <div className="sutra-agent-context-bar">
            <div className="sutra-agent-context-chips">
              {activeFilePath ? (
                <button
                  type="button"
                  className={`sutra-agent-quick-chip ${
                    activeFileAttIdx >= 0 ? "is-attached" : ""
                  }`}
                  onClick={() => {
                    if (activeFileAttIdx >= 0) {
                      onRemoveAttachment(activeFileAttIdx);
                    } else {
                      onAddAttachment({
                        kind: "file",
                        path: activeFilePath,
                        label: activeFileLabel ?? activeFilePath,
                        startLine: null,
                        endLine: null,
                        contentExcerpt: null,
                      });
                    }
                  }}
                  title={
                    activeFileAttIdx >= 0
                      ? `Remove ${activeFilePath} from context`
                      : `Include ${activeFilePath}`
                  }
                >
                  {activeFileAttIdx >= 0 ? (
                    <Check size={11} strokeWidth={2.2} />
                  ) : (
                    <FilePlus2 size={11} strokeWidth={1.85} />
                  )}
                  <span className="sutra-agent-quick-chip-text">
                    {activeFileLabel ?? "Current file"}
                  </span>
                </button>
              ) : null}
              {selectedText ? (
                <button
                  type="button"
                  className={`sutra-agent-quick-chip ${
                    selectionAttIdx >= 0 ? "is-attached" : ""
                  }`}
                  onClick={() => {
                    if (selectionAttIdx >= 0) {
                      onRemoveAttachment(selectionAttIdx);
                    } else {
                      onAddAttachment({
                        kind: "selection",
                        path: activeFilePath,
                        label: "Selection",
                        startLine: null,
                        endLine: null,
                        contentExcerpt: selectedText,
                      });
                    }
                  }}
                  title={
                    selectionAttIdx >= 0
                      ? "Remove selected snippet from context"
                      : `Include ${selectedText.length} selected characters`
                  }
                >
                  {selectionAttIdx >= 0 ? (
                    <Check size={11} strokeWidth={2.2} />
                  ) : (
                    <Scissors size={11} strokeWidth={1.85} />
                  )}
                  <span>Selection</span>
                </button>
              ) : null}

              {attachments.map((att, idx) => {
                if (
                  (activeFilePath && idx === activeFileAttIdx) ||
                  (selectedText && idx === selectionAttIdx)
                ) {
                  return null;
                }
                return (
                  <span
                    key={`${att.kind}-${att.label}-${idx}`}
                    className="sutra-agent-att-chip"
                    title={att.path ?? att.label}
                  >
                    <Paperclip size={10} strokeWidth={1.9} />
                    <span className="sutra-agent-att-chip-label">{att.label}</span>
                    <button
                      type="button"
                      className="sutra-agent-att-chip-remove"
                      onClick={() => onRemoveAttachment(idx)}
                      aria-label={`Remove ${att.label}`}
                    >
                      <X size={10} strokeWidth={2.2} />
                    </button>
                  </span>
                );
              })}
            </div>

            <button
              type="button"
              className={`sutra-agent-budget-pill ${budgetTone} ${
                showContextModal ? "is-open" : ""
              }`}
              onClick={() => setShowContextModal((v) => !v)}
              title="Inspect budgeted workspace context"
            >
              <span className="sutra-agent-budget-dot" aria-hidden="true" />
              <span>~{estimatedTokens} tok</span>
            </button>
          </div>

          <textarea
            ref={textareaRef}
            className="sutra-agent-composer"
            rows={2}
            placeholder={
              apiKeyStatus.configured
                ? "Ask SUTRA Agent to inspect, plan, edit, or run tests..."
                : "Configure SUTRA AI API key in Settings to start..."
            }
            aria-label="Agent prompt input"
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                submitDraft();
              }
            }}
          />

          <div className="sutra-agent-composer-foot">
            <div className="sutra-agent-composer-controls">
              <button
                type="button"
                className={`sutra-agent-tool-icon-btn ${
                  showContextModal ? "is-active" : ""
                }`}
                onClick={() => setShowContextModal((v) => !v)}
                aria-label="Attach context"
                title="Attach file path or inspect context"
              >
                <Paperclip size={13} strokeWidth={1.85} />
              </button>

              <label
                className={`sutra-agent-think-pill is-${thinking}`}
                title="Reasoning depth"
              >
                <Brain size={12} strokeWidth={1.9} className="sutra-agent-think-icon" />
                <select
                  className="sutra-agent-think-select"
                  aria-label="Thinking level"
                  value={thinking}
                  onChange={(e) => setThinking(e.target.value as ThinkingLevel)}
                >
                  <option value="low">Low</option>
                  <option value="medium">Medium</option>
                  <option value="high">High</option>
                  <option value="xhigh">X-High</option>
                </select>
                <ChevronDown
                  size={11}
                  strokeWidth={2}
                  className="sutra-agent-think-caret"
                  aria-hidden="true"
                />
              </label>

              {messages.some((m) => m.role === "user") && !isRunning ? (
                <button
                  type="button"
                  className="sutra-agent-regen-btn"
                  onClick={onRegenerate}
                  title="Regenerate response from last prompt"
                >
                  <RotateCcw size={12} strokeWidth={1.85} />
                  <span>Regenerate</span>
                </button>
              ) : null}
            </div>

            <div className="sutra-agent-composer-actions">
              <span className="sutra-agent-kbd-hint" aria-hidden="true">
                <kbd>Enter</kbd> send · <kbd>⇧↵</kbd> line
              </span>

              {isRunning ? (
                <button
                  type="button"
                  className="sutra-agent-stop-btn"
                  onClick={onStop}
                >
                  <Square size={10} fill="currentColor" strokeWidth={0} />
                  <span>Stop</span>
                </button>
              ) : (
                <button
                  type="button"
                  className={`sutra-agent-send-btn ${canSend ? "is-ready" : ""}`}
                  disabled={!draft.trim() || !apiKeyStatus.configured}
                  onClick={submitDraft}
                >
                  <span>Send</span>
                  <ArrowUp size={13} strokeWidth={2.3} />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}

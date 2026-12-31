import {
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  FileDiff,
  FolderOpen,
  Loader2,
  RotateCcw,
  Terminal,
  Wrench,
  XCircle,
} from "lucide-react";
import { useState } from "react";
import type {
  AgentRunEvent,
  AgentTerminalOutputEvent,
  AiChangeJournalRecord,
  AiTaskRecord,
  AiTaskStepRecord,
  AiToolCallRecord,
} from "@/services/agent/agentTypes";

interface AgentActivityViewProps {
  workspaceRoot?: string | null;
  runState: AgentRunEvent | null;
  tasks: AiTaskRecord[];
  stepsByTask: Record<string, AiTaskStepRecord[]>;
  toolCallsByTask: Record<string, AiToolCallRecord[]>;
  terminalEvents: AgentTerminalOutputEvent[];
  changeJournal?: AiChangeJournalRecord[];
  onOpenFile?: (filePath: string) => void;
  onRevertJournal?: (entryId: string) => void;
  onUndoEditor?: () => void;
}

function toDisplayPath(raw: string, workspaceRoot?: string | null): string {
  if (!workspaceRoot) return raw;
  const normRaw = raw.replace(/\\/g, "/");
  const normWs = workspaceRoot.replace(/\\/g, "/").replace(/\/+$/, "");
  if (normRaw.toLowerCase().startsWith(`${normWs.toLowerCase()}/`)) {
    return normRaw.slice(normWs.length + 1);
  }
  return raw;
}

function StepIcon({ status }: { status: string }) {
  switch (status) {
    case "done":
      return <CheckCircle2 size={13} strokeWidth={2} className="is-ok" />;
    case "in_progress":
      return <Loader2 size={13} strokeWidth={2} className="is-spinning" />;
    case "failed":
      return <XCircle size={13} strokeWidth={2} className="is-err" />;
    case "skipped":
      return <AlertCircle size={13} strokeWidth={2} className="is-muted" />;
    default:
      return <Circle size={12} strokeWidth={1.8} className="is-muted" />;
  }
}

export function AgentActivityView({
  workspaceRoot,
  runState,
  tasks,
  stepsByTask,
  toolCallsByTask,
  terminalEvents,
  changeJournal = [],
  onOpenFile,
  onRevertJournal,
  onUndoEditor,
}: AgentActivityViewProps) {
  const [expandedToolIds, setExpandedToolIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [expandedDiffIds, setExpandedDiffIds] = useState<Set<string>>(
    () => new Set(),
  );

  const toggleDiff = (id: string) => {
    setExpandedDiffIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const activeTask =
    (runState ? tasks.find((t) => t.id === runState.taskId) : null) ??
    tasks[0] ??
    null;
  const activeTaskId = activeTask?.id ?? runState?.taskId ?? null;
  const steps = activeTaskId ? (stepsByTask[activeTaskId] ?? []) : [];
  const toolCalls = activeTaskId ? (toolCallsByTask[activeTaskId] ?? []) : [];

  const toggleExpand = (id: string) => {
    setExpandedToolIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  if (!activeTaskId && !runState && terminalEvents.length === 0) {
    return (
      <div className="sutra-agent-empty-sub">
        <Wrench size={16} strokeWidth={1.7} />
        <p>
          Task plan steps, workspace inspections, and tool activity appear here
          in real time when the agent runs.
        </p>
      </div>
    );
  }

  const effectiveStatus = runState?.status ?? activeTask?.status ?? "completed";
  const effectiveLabel =
    runState?.phaseLabel ??
    (effectiveStatus === "completed" ? "Completed" : effectiveStatus);

  return (
    <div className="sutra-agent-activity-pane">
      <div className="sutra-agent-state-banner">
        <span className={`sutra-agent-status-badge is-${effectiveStatus}`}>
          {effectiveLabel}
        </span>
        {activeTask ? (
          <span className="sutra-agent-task-goal" title={activeTask.goal}>
            {activeTask.goal}
          </span>
        ) : null}
      </div>

      {steps.length > 0 ? (
        <div
          className="sutra-agent-plan-card"
          role="region"
          aria-label="Task Plan"
        >
          <div className="sutra-agent-section-head">
            <span>{activeTask?.planTitle ?? "Execution Plan"}</span>
            <span className="sutra-text-muted">
              {steps.filter((s) => s.status === "done").length}/{steps.length}
            </span>
          </div>
          <ol className="sutra-agent-plan-list">
            {steps.map((st) => (
              <li
                key={st.stepIndex}
                className={`sutra-agent-plan-step is-${st.status}`}
              >
                <StepIcon status={st.status} />
                <div className="sutra-agent-step-body">
                  <span>{st.title}</span>
                  {st.details ? (
                    <span className="sutra-agent-step-detail">
                      {st.details}
                    </span>
                  ) : null}
                </div>
              </li>
            ))}
          </ol>
        </div>
      ) : null}

      {changeJournal.length > 0 ? (
        <div
          className="sutra-agent-timeline-card"
          role="region"
          aria-label="Recent Changes"
        >
          <div className="sutra-agent-section-head">
            <span>Recent Changes</span>
            <span className="sutra-text-muted">{changeJournal.length} item(s)</span>
          </div>
          <div className="sutra-agent-timeline-list">
            {changeJournal.slice(0, 5).map((entry) => {
              const rel = toDisplayPath(entry.filePath, workspaceRoot);
              const diffOpen = expandedDiffIds.has(entry.id);
              const isEditorOp = entry.operation.startsWith("editor_");
              const isDeletedOrDir =
                entry.operation === "delete" ||
                entry.operation === "delete_dir" ||
                entry.operation === "create_dir";
              return (
                <div key={entry.id} className="sutra-agent-tool-row">
                  <div className="sutra-agent-change-confirm-row">
                    <div className="sutra-agent-journal-info">
                      <span className="sutra-agent-journal-op">
                        {entry.operation}
                      </span>
                      <span className="sutra-agent-journal-path is-mono" title={rel}>
                        {rel}
                      </span>
                    </div>
                    <div className="sutra-agent-change-actions">
                      {!isDeletedOrDir && onOpenFile ? (
                        <button
                          type="button"
                          className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                          onClick={() => onOpenFile(entry.filePath)}
                          title="Open file in editor"
                        >
                          <FolderOpen size={11} />
                          <span>Open file</span>
                        </button>
                      ) : null}
                      <button
                        type="button"
                        className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                        onClick={() => toggleDiff(entry.id)}
                      >
                        <FileDiff size={11} />
                        <span>{diffOpen ? "Hide diff" : "View diff"}</span>
                      </button>
                      {!entry.reverted && (isEditorOp ? onUndoEditor : onRevertJournal) ? (
                        <button
                          type="button"
                          className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                          onClick={() =>
                            isEditorOp
                              ? onUndoEditor?.()
                              : onRevertJournal?.(entry.id)
                          }
                        >
                          <RotateCcw size={11} />
                          <span>Undo</span>
                        </button>
                      ) : null}
                    </div>
                  </div>
                  {diffOpen ? (
                    <pre className="sutra-agent-diff-unified">
                      {entry.diffText || "(No diff details)"}
                    </pre>
                  ) : null}
                </div>
              );
            })}
          </div>
        </div>
      ) : null}

      <div
        className="sutra-agent-timeline-card"
        role="region"
        aria-label="Tool Execution Timeline"
      >
        <div className="sutra-agent-section-head">
          <span>Activity Timeline</span>
          <span className="sutra-text-muted">{toolCalls.length} action(s)</span>
        </div>

        {toolCalls.length === 0 ? (
          <div className="sutra-agent-empty-sub">
            {["completed", "failed", "cancelled"].includes(effectiveStatus)
              ? "No tool actions were needed for this turn."
              : `${effectiveLabel} — awaiting next action...`}
          </div>
        ) : (
          <div className="sutra-agent-timeline-list">
            {toolCalls.map((tc) => {
              const isOpen = expandedToolIds.has(tc.id);
              return (
                <div key={tc.id} className="sutra-agent-tool-row">
                  <button
                    type="button"
                    className="sutra-agent-tool-head"
                    onClick={() => toggleExpand(tc.id)}
                  >
                    {isOpen ? (
                      <ChevronDown size={12} />
                    ) : (
                      <ChevronRight size={12} />
                    )}
                    <span className="sutra-agent-tool-name is-mono">
                      {tc.toolName}
                    </span>
                    <span className="sutra-agent-tool-summary">
                      {tc.resultSummary ?? tc.executionStatus}
                    </span>
                    <span className="sutra-agent-tool-dur">
                      {tc.durationMs > 0 ? `${tc.durationMs}ms` : ""}
                    </span>
                  </button>

                  {isOpen ? (
                    <div className="sutra-agent-tool-details">
                      <div className="sutra-agent-tool-meta">
                        Permission: <code>{tc.permissionStatus}</code> · Status:{" "}
                        <code>{tc.executionStatus}</code>
                      </div>
                      <pre className="sutra-agent-tool-pre">
                        {tc.argumentsJson}
                      </pre>
                      {tc.errorMessage ? (
                        <div className="sutra-nb-setup-banner is-error">
                          <span>{tc.errorMessage}</span>
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {terminalEvents.length > 0 ? (
        <div
          className="sutra-agent-term-card"
          role="region"
          aria-label="Command Output"
        >
          <div className="sutra-agent-section-head">
            <span>
              <Terminal size={12} strokeWidth={1.85} /> Command Output
            </span>
          </div>
          <pre className="sutra-agent-term-pre">
            {terminalEvents.map((e) => e.text).join("")}
          </pre>
        </div>
      ) : null}
    </div>
  );
}

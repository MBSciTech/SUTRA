import {
  AlertCircle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Circle,
  Clock,
  FolderOpen,
  Loader2,
  ShieldAlert,
  Terminal,
  Wrench,
  XCircle,
} from "lucide-react";
import { useEffect, useState } from "react";
import type {
  AgentPhaseTraceEntry,
  AgentRunEvent,
  AgentTerminalOutputEvent,
  AiTaskRecord,
  AiTaskStepRecord,
  AiToolCallRecord,
  ApprovalRequestPayload,
} from "@/services/agent/agentTypes";

interface AgentExecutionTraceProps {
  workspaceRoot?: string | null;
  task: AiTaskRecord | null;
  runState: AgentRunEvent | null;
  steps: AiTaskStepRecord[];
  toolCalls: AiToolCallRecord[];
  phaseTrace?: AgentPhaseTraceEntry[];
  terminalEvents?: AgentTerminalOutputEvent[];
  pendingApproval?: ApprovalRequestPayload | null;
  liveThinking?: string;
  isActiveRun: boolean;
  compactSummaryOnly?: boolean;
  onOpenFile?: (filePath: string) => void;
  onOpenApprovals?: () => void;
  onOpenActivity?: () => void;
}

function extractToolTarget(argsJson: string): {
  display: string | null;
  filePath: string | null;
} {
  try {
    const parsed = JSON.parse(argsJson) as Record<string, unknown>;
    const pathVal =
      (typeof parsed.path === "string" && parsed.path.trim()) ||
      (typeof parsed.filePath === "string" && parsed.filePath.trim()) ||
      (typeof parsed.file_path === "string" && parsed.file_path.trim()) ||
      (typeof parsed.sourcePath === "string" && parsed.sourcePath.trim()) ||
      null;
    if (pathVal) {
      return { display: pathVal, filePath: pathVal };
    }
    const target =
      (typeof parsed.command === "string" && parsed.command.trim()) ||
      (typeof parsed.pattern === "string" && parsed.pattern.trim()) ||
      (typeof parsed.query === "string" && parsed.query.trim()) ||
      (typeof parsed.planTitle === "string" && parsed.planTitle.trim()) ||
      (typeof parsed.title === "string" && parsed.title.trim()) ||
      null;
    return { display: target, filePath: null };
  } catch {
    return { display: null, filePath: null };
  }
}

function formatDurationMs(ms: number): string {
  if (ms < 1000) return `${ms}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function ToolStatusIcon({ status }: { status: string }) {
  switch (status) {
    case "completed":
    case "success":
    case "done":
      return <CheckCircle2 size={12} strokeWidth={2} className="is-ok" />;
    case "running":
    case "checking":
    case "in_progress":
      return <Loader2 size={12} strokeWidth={2} className="is-spinning" />;
    case "awaiting_approval":
    case "waiting_approval":
      return <ShieldAlert size={12} strokeWidth={2} className="is-warn" />;
    case "error":
    case "failed":
    case "rejected":
    case "cancelled":
      return <XCircle size={12} strokeWidth={2} className="is-err" />;
    default:
      return <Circle size={11} strokeWidth={1.8} className="is-muted" />;
  }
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

export function AgentExecutionTrace({
  workspaceRoot,
  task,
  runState,
  steps,
  toolCalls,
  phaseTrace = [],
  terminalEvents = [],
  pendingApproval,
  liveThinking,
  isActiveRun,
  compactSummaryOnly = false,
  onOpenFile,
  onOpenApprovals,
  onOpenActivity,
}: AgentExecutionTraceProps) {
  const effectiveStatus = isActiveRun
    ? (runState?.status ?? task?.status ?? "planning")
    : (task?.status ?? runState?.status ?? "completed");
  const isError = effectiveStatus === "failed";

  const [expanded, setExpanded] = useState<boolean>(isActiveRun || isError);
  const [expandedToolIds, setExpandedToolIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [elapsedMs, setElapsedMs] = useState<number>(0);

  useEffect(() => {
    if (isActiveRun || isError) {
      setExpanded(true);
    }
  }, [isActiveRun, isError]);

  useEffect(() => {
    if (!isActiveRun) {
      if (task?.startedAt && task?.completedAt) {
        setElapsedMs(Math.max(0, (task.completedAt - task.startedAt) * 1000));
      }
      return;
    }
    const baseMs = task?.startedAt ? task.startedAt * 1000 : Date.now();
    const tick = () => setElapsedMs(Math.max(0, Date.now() - baseMs));
    tick();
    const id = window.setInterval(tick, 250);
    return () => window.clearInterval(id);
  }, [isActiveRun, task?.startedAt, task?.completedAt]);

  const phaseLabel = isActiveRun
    ? (runState?.phaseLabel ?? "Working...")
    : effectiveStatus === "completed"
      ? "Completed"
      : effectiveStatus === "cancelled"
        ? "Cancelled"
        : effectiveStatus === "failed"
          ? "Failed"
          : effectiveStatus;

  const doneSteps = steps.filter(
    (s) => s.status === "done" || s.status === "completed",
  ).length;
  const countParts: string[] = [];
  if (steps.length > 0) {
    countParts.push(`${doneSteps}/${steps.length} steps`);
  }
  const effectiveToolCount = Math.max(
    toolCalls.length,
    isActiveRun ? (runState?.toolCallCount ?? 0) : (task?.toolCallCount ?? 0),
  );
  if (effectiveToolCount > 0) {
    countParts.push(
      `${effectiveToolCount} tool${effectiveToolCount === 1 ? "" : "s"}`,
    );
  }
  if (elapsedMs > 0) {
    countParts.push(formatDurationMs(elapsedMs));
  }

  const toggleTool = (id: string) => {
    setExpandedToolIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const taskPendingApproval =
    pendingApproval && (!task || pendingApproval.taskId === task.id)
      ? pendingApproval
      : null;

  return (
    <div
      className={`sutra-agent-trace-card is-${effectiveStatus} ${
        isActiveRun ? "is-live" : ""
      }`}
      data-testid={isActiveRun ? "sutra-agent-live-trace" : "sutra-agent-trace"}
      role="region"
      aria-label="Execution Trace"
    >
      <div className="sutra-agent-trace-head">
        <button
          type="button"
          className="sutra-agent-trace-toggle"
          onClick={() => setExpanded((v) => !v)}
          aria-expanded={expanded}
        >
          {expanded ? <ChevronDown size={12} /> : <ChevronRight size={12} />}
          {isActiveRun ? (
            <Loader2 size={12} strokeWidth={2} className="is-spinning" />
          ) : effectiveStatus === "completed" ? (
            <CheckCircle2 size={12} strokeWidth={2} className="is-ok" />
          ) : effectiveStatus === "failed" ? (
            <XCircle size={12} strokeWidth={2} className="is-err" />
          ) : (
            <AlertCircle size={12} strokeWidth={2} className="is-muted" />
          )}
          <span className="sutra-agent-trace-label">{phaseLabel}</span>
        </button>

        <div className="sutra-agent-trace-meta">
          {countParts.length > 0 ? (
            <span className="sutra-agent-trace-counts">
              <Clock size={10} strokeWidth={1.8} />
              <span>{countParts.join(" · ")}</span>
            </span>
          ) : null}
          {onOpenActivity && !compactSummaryOnly && toolCalls.length > 0 ? (
            <button
              type="button"
              className="sutra-btn sutra-btn--ghost sutra-btn--xs"
              onClick={onOpenActivity}
              title="Open full Activity view"
            >
              <Wrench size={10} strokeWidth={1.8} />
              <span>Details</span>
            </button>
          ) : null}
        </div>
      </div>

      {taskPendingApproval ? (
        <div className="sutra-agent-trace-approval-cta" role="alert">
          <ShieldAlert size={13} strokeWidth={1.9} />
          <span>
            Waiting for approval:{" "}
            <strong>{taskPendingApproval.operationKind}</strong>{" "}
            <code>{taskPendingApproval.targetResource}</code>
          </span>
          {onOpenApprovals ? (
            <button
              type="button"
              className="sutra-agent-review-link"
              onClick={onOpenApprovals}
            >
              Review →
            </button>
          ) : null}
        </div>
      ) : null}

      {expanded ? (
        <div className="sutra-agent-trace-body">
          {phaseTrace.length > 0 ? (
            <div className="sutra-agent-trace-phases" aria-label="Trace phases">
              {phaseTrace.slice(-5).map((entry, idx) => {
                const isLast = idx === Math.min(phaseTrace.length, 5) - 1;
                const isCurrent = isActiveRun && isLast;
                return (
                  <div
                    key={`${entry.timestampMs}-${idx}`}
                    className={`sutra-agent-trace-phase-row ${
                      isCurrent ? "is-current" : ""
                    }`}
                  >
                    {isCurrent ? (
                      <Loader2 size={10} strokeWidth={2} className="is-spinning" />
                    ) : entry.status === "failed" ? (
                      <XCircle size={10} strokeWidth={2} className="is-err" />
                    ) : (
                      <CheckCircle2 size={10} strokeWidth={2} className="is-ok" />
                    )}
                    <span>{entry.phaseLabel}</span>
                  </div>
                );
              })}
            </div>
          ) : null}

          {liveThinking ? (
            <div className="sutra-agent-thought-box">
              <div className="sutra-agent-thought-toggle">
                <span>Reasoning stream</span>
              </div>
              <div className="sutra-agent-thought-body">{liveThinking}</div>
            </div>
          ) : null}

          {!compactSummaryOnly && steps.length > 0 ? (
            <ol className="sutra-agent-plan-list">
              {steps.map((st) => (
                <li
                  key={st.stepIndex}
                  className={`sutra-agent-plan-step is-${st.status}`}
                >
                  <ToolStatusIcon status={st.status} />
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
          ) : null}

          {!compactSummaryOnly && toolCalls.length > 0 ? (
            <div className="sutra-agent-trace-tools">
              {toolCalls.map((tc) => {
                const isOpen = expandedToolIds.has(tc.id);
                const parsedTarget = extractToolTarget(tc.argumentsJson);
                const targetDisplay = parsedTarget.display
                  ? toDisplayPath(parsedTarget.display, workspaceRoot)
                  : null;
                return (
                  <div key={tc.id} className="sutra-agent-trace-tool-item">
                    <div className="sutra-agent-trace-tool-row">
                      <button
                        type="button"
                        className="sutra-agent-trace-tool-btn"
                        onClick={() => toggleTool(tc.id)}
                      >
                        {isOpen ? (
                          <ChevronDown size={11} />
                        ) : (
                          <ChevronRight size={11} />
                        )}
                        <ToolStatusIcon status={tc.executionStatus} />
                        <span className="sutra-agent-tool-name is-mono">
                          {tc.toolName}
                        </span>
                        {targetDisplay ? (
                          <span
                            className="sutra-agent-trace-target is-mono"
                            title={targetDisplay}
                          >
                            {targetDisplay}
                          </span>
                        ) : null}
                      </button>

                      <div className="sutra-agent-trace-tool-right">
                        {tc.resultSummary ? (
                          <span className="sutra-agent-tool-summary">
                            {tc.resultSummary}
                          </span>
                        ) : null}
                        {tc.durationMs > 0 ? (
                          <span className="sutra-agent-tool-dur">
                            {formatDurationMs(tc.durationMs)}
                          </span>
                        ) : null}
                        {parsedTarget.filePath && onOpenFile ? (
                          <button
                            type="button"
                            className="sutra-icon-btn sutra-icon-btn--compact"
                            onClick={() => onOpenFile(parsedTarget.filePath!)}
                            title={`Open ${targetDisplay ?? parsedTarget.filePath}`}
                            aria-label={`Open ${targetDisplay ?? parsedTarget.filePath}`}
                          >
                            <FolderOpen size={11} strokeWidth={1.8} />
                          </button>
                        ) : null}
                      </div>
                    </div>

                    {isOpen ? (
                      <div className="sutra-agent-tool-details">
                        <div className="sutra-agent-tool-meta">
                          Permission: <code>{tc.permissionStatus}</code> ·
                          Status: <code>{tc.executionStatus}</code>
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
          ) : null}

          {!compactSummaryOnly && isActiveRun && terminalEvents.length > 0 ? (
            <div className="sutra-agent-trace-term">
              <div className="sutra-agent-section-head">
                <Terminal size={11} strokeWidth={1.85} />
                <span>Command output</span>
              </div>
              <pre className="sutra-agent-term-pre">
                {terminalEvents
                  .slice(-20)
                  .map((e) => e.text)
                  .join("")}
              </pre>
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

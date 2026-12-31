import {
  Check,
  FileDiff,
  FolderOpen,
  History,
  RotateCcw,
  ShieldAlert,
  Terminal,
  X,
} from "lucide-react";
import { useState } from "react";
import { CodeMirrorPane } from "@/components/editor/CodeMirrorPane";
import type {
  AiApprovalRecord,
  AiChangeJournalRecord,
  ApprovalDecision,
  ApprovalRequestPayload,
} from "@/services/agent/agentTypes";
import type { SutraTheme } from "@/services/settings/themeService";

interface AgentApprovalPanelProps {
  theme: SutraTheme;
  workspaceRoot?: string | null;
  pendingApproval: ApprovalRequestPayload | null;
  approvalsHistory: AiApprovalRecord[];
  changeJournal: AiChangeJournalRecord[];
  onDecide: (approvalId: string, decision: ApprovalDecision) => void;
  onRevertJournal: (entryId: string) => void;
  onOpenFile?: (filePath: string) => void;
  onUndoEditor?: () => void;
}

function formatRelTarget(raw: string, workspaceRoot?: string | null): string {
  if (!workspaceRoot) return raw;
  const normRaw = raw.replace(/\\/g, "/");
  const normWs = workspaceRoot.replace(/\\/g, "/").replace(/\/+$/, "");
  if (normRaw.toLowerCase().startsWith(`${normWs.toLowerCase()}/`)) {
    return normRaw.slice(normWs.length + 1);
  }
  return raw;
}

export function AgentApprovalPanel({
  theme,
  workspaceRoot,
  pendingApproval,
  approvalsHistory,
  changeJournal,
  onDecide,
  onRevertJournal,
  onOpenFile,
  onUndoEditor,
}: AgentApprovalPanelProps) {
  const [diffMode, setDiffMode] = useState<"inline" | "side-by-side">(
    "inline",
  );
  const [showDetails, setShowDetails] = useState(true);
  const [expandedJournalDiffs, setExpandedJournalDiffs] = useState<Set<string>>(
    () => new Set(),
  );

  const toggleJournalDiff = (id: string) => {
    setExpandedJournalDiffs((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  return (
    <div className="sutra-agent-approval-pane">
      {pendingApproval ? (
        <div
          className="sutra-agent-approval-card"
          role="region"
          aria-label="Pending Agent Approval Request"
        >
          <div className="sutra-agent-approval-head">
            <div className="sutra-agent-approval-title">
              <ShieldAlert size={14} strokeWidth={1.9} />
              <span>Approval Required: {pendingApproval.operationKind}</span>
            </div>
            <button
              type="button"
              className="sutra-btn sutra-btn--ghost sutra-btn--xs"
              onClick={() => setShowDetails((v) => !v)}
            >
              {showDetails ? "Hide Details" : "View Details"}
            </button>
          </div>

          <div className="sutra-agent-approval-target is-mono">
            {formatRelTarget(pendingApproval.targetResource, workspaceRoot)}
          </div>

          {showDetails ? (
            <div className="sutra-agent-approval-meta">
              <div>
                <strong>Reason:</strong> {pendingApproval.reason}
              </div>
              <div>
                <strong>Impact:</strong> {pendingApproval.impact}
              </div>
              <div>
                <strong>Reversible:</strong>{" "}
                {pendingApproval.reversible ? "Yes" : "No (explicit confirmation)"}
              </div>
            </div>
          ) : null}

          {pendingApproval.commandPreview ? (
            <div className="sutra-agent-cmd-preview">
              <div className="sutra-agent-section-head">
                <span>
                  <Terminal size={12} strokeWidth={1.85} /> Exact Command Preview
                </span>
                <span className="sutra-text-muted">
                  Timeout {pendingApproval.commandPreview.timeoutSecs}s
                </span>
              </div>
              <pre className="sutra-agent-cmd-code">
                {pendingApproval.commandPreview.command}
              </pre>
              <div className="sutra-agent-cmd-cwd is-mono">
                CWD: {pendingApproval.commandPreview.cwd}
              </div>
            </div>
          ) : null}

          {pendingApproval.diffPreview ? (
            <div className="sutra-agent-diff-preview">
              <div className="sutra-agent-section-head">
                <span>
                  <FileDiff size={12} strokeWidth={1.85} /> +
                  {pendingApproval.diffPreview.addedLines} / -
                  {pendingApproval.diffPreview.removedLines} lines
                </span>
                <div className="sutra-agent-diff-toggle">
                  <button
                    type="button"
                    className={`sutra-btn sutra-btn--ghost sutra-btn--xs ${
                      diffMode === "inline" ? "is-active" : ""
                    }`}
                    onClick={() => setDiffMode("inline")}
                  >
                    Inline Diff
                  </button>
                  <button
                    type="button"
                    className={`sutra-btn sutra-btn--ghost sutra-btn--xs ${
                      diffMode === "side-by-side" ? "is-active" : ""
                    }`}
                    onClick={() => setDiffMode("side-by-side")}
                  >
                    Side-by-Side
                  </button>
                </div>
              </div>

              {diffMode === "inline" ? (
                <pre className="sutra-agent-diff-unified">
                  {pendingApproval.diffPreview.diffText || "(No textual diff)"}
                </pre>
              ) : (
                <div className="sutra-agent-diff-sbs">
                  <div className="sutra-agent-diff-col">
                    <div className="sutra-agent-diff-col-label">Original</div>
                    <CodeMirrorPane
                      value={pendingApproval.diffPreview.beforeContent}
                      languageId="plaintext"
                      theme={theme}
                      readOnly
                      ariaLabel="Original file content"
                    />
                  </div>
                  <div className="sutra-agent-diff-col">
                    <div className="sutra-agent-diff-col-label">Proposed</div>
                    <CodeMirrorPane
                      value={pendingApproval.diffPreview.afterContent}
                      languageId="plaintext"
                      theme={theme}
                      readOnly
                      ariaLabel="Proposed file content"
                    />
                  </div>
                </div>
              )}
            </div>
          ) : null}

          <div className="sutra-agent-approval-actions">
            <button
              type="button"
              className="sutra-btn sutra-btn--primary sutra-btn--sm"
              onClick={() =>
                onDecide(pendingApproval.approvalId, "approve_once")
              }
            >
              <Check size={12} strokeWidth={2} />
              <span>
                {pendingApproval.diffPreview ? "Apply Change" : "Approve Once"}
              </span>
            </button>

            {pendingApproval.canRemember ? (
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                onClick={() =>
                  onDecide(pendingApproval.approvalId, "remember_scoped")
                }
              >
                <span>Allow for File Scope</span>
              </button>
            ) : null}

            <button
              type="button"
              className="sutra-btn sutra-btn--secondary sutra-btn--sm"
              onClick={() => onDecide(pendingApproval.approvalId, "reject")}
            >
              <X size={12} strokeWidth={2} />
              <span>Reject</span>
            </button>

            <button
              type="button"
              className="sutra-btn sutra-btn--ghost sutra-btn--sm"
              onClick={() =>
                onDecide(pendingApproval.approvalId, "cancel_task")
              }
            >
              <span>Cancel Task</span>
            </button>
          </div>
        </div>
      ) : (
        <div className="sutra-agent-empty-sub">
          No pending approvals. Mutating operations and shell commands pause
          here for review under Balanced Autonomy.
        </div>
      )}

      <div
        className="sutra-agent-journal-card"
        role="region"
        aria-label="Agent Change Journal"
      >
        <div className="sutra-agent-section-head">
          <span>Applied File Changes ({changeJournal.length})</span>
        </div>
        {changeJournal.length === 0 ? (
          <div className="sutra-agent-empty-sub">
            No workspace files modified in this conversation yet.
          </div>
        ) : (
          <div className="sutra-agent-journal-list">
            {changeJournal.map((item) => {
              const relPath = formatRelTarget(item.filePath, workspaceRoot);
              const diffOpen = expandedJournalDiffs.has(item.id);
              const isEditorOp = item.operation.startsWith("editor_");
              const isDeletedOrDir =
                item.operation === "delete" ||
                item.operation === "delete_dir" ||
                item.operation === "create_dir";
              return (
                <div key={item.id} className="sutra-agent-journal-entry">
                  <div className="sutra-agent-journal-row">
                    <div className="sutra-agent-journal-info">
                      <span className="sutra-agent-journal-op">{item.operation}</span>
                      <span className="sutra-agent-journal-path is-mono" title={relPath}>
                        {relPath}
                      </span>
                      <span className="sutra-text-muted">
                        +{item.addedLines} / -{item.removedLines}
                      </span>
                    </div>
                    <div className="sutra-agent-change-actions">
                      {!isDeletedOrDir && onOpenFile ? (
                        <button
                          type="button"
                          className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                          onClick={() => onOpenFile(item.filePath)}
                          aria-label={`Open ${relPath}`}
                        >
                          <FolderOpen size={11} strokeWidth={1.85} />
                          <span>Open</span>
                        </button>
                      ) : null}
                      <button
                        type="button"
                        className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                        onClick={() => toggleJournalDiff(item.id)}
                      >
                        <FileDiff size={11} strokeWidth={1.85} />
                        <span>{diffOpen ? "Hide" : "Diff"}</span>
                      </button>
                      {item.reverted ? (
                        <span className="sutra-remote-ro-tag">Reverted</span>
                      ) : (
                        <button
                          type="button"
                          className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                          onClick={() =>
                            isEditorOp
                              ? onUndoEditor?.()
                              : onRevertJournal(item.id)
                          }
                          aria-label={`Undo change to ${relPath}`}
                        >
                          <RotateCcw size={11} strokeWidth={1.85} />
                          <span>Undo</span>
                        </button>
                      )}
                    </div>
                  </div>
                  {diffOpen ? (
                    <pre className="sutra-agent-diff-unified">
                      {item.diffText || "(No textual diff)"}
                    </pre>
                  ) : null}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {approvalsHistory.length > 0 ? (
        <div className="sutra-agent-journal-card">
          <div className="sutra-agent-section-head">
            <span>
              <History size={12} strokeWidth={1.85} /> Approval History (
              {approvalsHistory.length})
            </span>
          </div>
          <div className="sutra-agent-journal-list">
            {approvalsHistory.slice(0, 10).map((apr) => (
              <div key={apr.id} className="sutra-agent-journal-row">
                <span className="is-mono">{apr.operationKind}</span>
                <span className="sutra-agent-journal-path is-mono">
                  {apr.targetResource}
                </span>
                <span className="sutra-remote-ro-tag">{apr.decision}</span>
              </div>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

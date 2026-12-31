import {
  AlertTriangle,
  FolderCheck,
  HardDriveUpload,
  ShieldAlert,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import type { PreparedExecutionResult } from "@/features/notebook/runtime/remoteConnectionTypes";

export interface ApprovalDecision {
  persistRoots: string[];
  sessionRoots: string[];
  approvedSensitivePaths: string[];
  approvedLargePaths: string[];
}

interface RemoteApprovalDialogProps {
  pendingResult: PreparedExecutionResult | null;
  onApprove: (decision: ApprovalDecision) => void;
  onCancel: () => void;
}

function formatSize(bytes: number): string {
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  if (bytes < 1024 * 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
}

export function RemoteApprovalDialog({
  pendingResult,
  onApprove,
  onCancel,
}: RemoteApprovalDialogProps) {
  const [rootDrafts, setRootDrafts] = useState<string[]>([]);
  const [selectedSensitive, setSelectedSensitive] = useState<Set<string>>(
    () => new Set(),
  );
  const [selectedLarge, setSelectedLarge] = useState<Set<string>>(
    () => new Set(),
  );

  useEffect(() => {
    if (!pendingResult) return;
    setRootDrafts(pendingResult.needsTrustRoots.map((t) => t.suggestedRoot));
    setSelectedSensitive(new Set());
    setSelectedLarge(
      new Set(pendingResult.needsLargeConfirm.map((l) => l.localPath)),
    );
  }, [pendingResult]);

  useEffect(() => {
    if (!pendingResult) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pendingResult, onCancel]);

  if (!pendingResult) return null;

  const hasTrust = pendingResult.needsTrustRoots.length > 0;
  const hasSensitive = pendingResult.needsSensitivePaths.length > 0;
  const hasLarge = pendingResult.needsLargeConfirm.length > 0;

  return (
    <div
      className="sutra-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Approve Remote File Synchronization"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className="sutra-modal sutra-modal--wide sutra-remote-modal">
        <div className="sutra-lsp-modal-head">
          <div className="sutra-lsp-modal-title">
            <ShieldAlert size={15} strokeWidth={1.85} />
            <span>Confirm Local File Access for Remote Execution</span>
          </div>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onCancel}
            aria-label="Cancel file access approval"
          >
            <X size={14} strokeWidth={1.8} />
          </button>
        </div>

        <div className="sutra-remote-modal-body">
          {hasTrust ? (
            <div className="sutra-remote-section-card">
              <div className="sutra-remote-section-label">
                External Folder Outside Active Workspace
              </div>
              {pendingResult.needsTrustRoots.map((prompt, idx) => (
                <div key={prompt.suggestedRoot} className="sutra-approval-block">
                  <p className="sutra-remote-hint">{prompt.reason}</p>
                  <label
                    className="sutra-remote-field-label"
                    htmlFor={`sutra-trust-root-${idx}`}
                  >
                    Containing Directory to Approve
                  </label>
                  <input
                    id={`sutra-trust-root-${idx}`}
                    type="text"
                    className="sutra-remote-input is-mono"
                    value={rootDrafts[idx] ?? prompt.suggestedRoot}
                    onChange={(e) =>
                      setRootDrafts((prev) => {
                        const copy = [...prev];
                        copy[idx] = e.target.value;
                        return copy;
                      })
                    }
                  />
                  <div className="sutra-approval-paths-list">
                    {prompt.referencedPaths.map((rp) => (
                      <div key={rp} className="sutra-approval-path-item is-mono">
                        {rp}
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          ) : null}

          {hasSensitive ? (
            <div className="sutra-remote-warn-box">
              <div className="sutra-remote-section-label">
                <AlertTriangle size={13} strokeWidth={1.85} /> Sensitive Files
                Require Explicit Approval
              </div>
              <p className="sutra-remote-hint">
                Sensitive files (such as credentials, tokens, or private keys)
                are never uploaded automatically even inside trusted folders.
              </p>
              {pendingResult.needsSensitivePaths.map((item) => (
                <label
                  key={item.localPath}
                  className="sutra-remote-check-row"
                >
                  <input
                    type="checkbox"
                    checked={selectedSensitive.has(item.localPath)}
                    onChange={(e) =>
                      setSelectedSensitive((prev) => {
                        const next = new Set(prev);
                        if (e.target.checked) next.add(item.localPath);
                        else next.delete(item.localPath);
                        return next;
                      })
                    }
                  />
                  <span className="is-mono">{item.localPath}</span>
                </label>
              ))}
            </div>
          ) : null}

          {hasLarge ? (
            <div className="sutra-remote-section-card">
              <div className="sutra-remote-section-label">
                <HardDriveUpload size={13} strokeWidth={1.85} /> Large Upload
                Confirmation
              </div>
              {pendingResult.needsLargeConfirm.map((item) => (
                <label
                  key={item.localPath}
                  className="sutra-remote-check-row"
                >
                  <input
                    type="checkbox"
                    checked={selectedLarge.has(item.localPath)}
                    onChange={(e) =>
                      setSelectedLarge((prev) => {
                        const next = new Set(prev);
                        if (e.target.checked) next.add(item.localPath);
                        else next.delete(item.localPath);
                        return next;
                      })
                    }
                  />
                  <span>
                    <strong className="is-mono">{item.localPath}</strong> —{" "}
                    {formatSize(item.sizeBytes)} ({item.fileCount} file(s))
                  </span>
                </label>
              ))}
            </div>
          ) : null}

          <div className="sutra-remote-btn-row">
            <button
              type="button"
              className="sutra-btn sutra-btn--ghost"
              onClick={onCancel}
            >
              Cancel
            </button>

            {hasTrust ? (
              <>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--secondary"
                  onClick={() =>
                    onApprove({
                      persistRoots: [],
                      sessionRoots: rootDrafts
                        .map((r) => r.trim())
                        .filter(Boolean),
                      approvedSensitivePaths: Array.from(selectedSensitive),
                      approvedLargePaths: Array.from(selectedLarge),
                    })
                  }
                >
                  Approve Once
                </button>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--primary"
                  onClick={() =>
                    onApprove({
                      persistRoots: rootDrafts
                        .map((r) => r.trim())
                        .filter(Boolean),
                      sessionRoots: [],
                      approvedSensitivePaths: Array.from(selectedSensitive),
                      approvedLargePaths: Array.from(selectedLarge),
                    })
                  }
                >
                  <FolderCheck size={13} strokeWidth={1.85} />
                  <span>Approve &amp; Trust Folder</span>
                </button>
              </>
            ) : (
              <button
                type="button"
                className="sutra-btn sutra-btn--primary"
                disabled={hasSensitive && selectedSensitive.size === 0}
                onClick={() =>
                  onApprove({
                    persistRoots: [],
                    sessionRoots: [],
                    approvedSensitivePaths: Array.from(selectedSensitive),
                    approvedLargePaths: Array.from(selectedLarge),
                  })
                }
              >
                Approve &amp; Continue
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

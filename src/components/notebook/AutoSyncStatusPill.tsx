import {
  AlertTriangle,
  CheckCircle2,
  Download,
  FolderSync,
  Loader2,
  X,
} from "lucide-react";
import { useState } from "react";
import type {
  DetectedPathReference,
  DownloadedArtifactItem,
} from "@/features/notebook/runtime/remoteConnectionTypes";

export interface AutoSyncUiState {
  phase:
    | "idle"
    | "resolving"
    | "uploading"
    | "ready"
    | "executing"
    | "retrieving"
    | "error";
  label: string;
  references: DetectedPathReference[];
  retrievedArtifacts: DownloadedArtifactItem[];
  lastError: string | null;
}

interface AutoSyncStatusPillProps {
  state: AutoSyncUiState;
  onOpenSyncPanel: () => void;
}

function formatSize(bytes: number): string {
  if (!bytes || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

function formatTimestamp(ts: number | null): string {
  if (!ts) return "Not yet synced";
  try {
    return new Date(ts * 1000).toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return String(ts);
  }
}

export function AutoSyncStatusPill({
  state,
  onOpenSyncPanel,
}: AutoSyncStatusPillProps) {
  const [open, setOpen] = useState(false);

  const isSpinning =
    state.phase === "resolving" ||
    state.phase === "uploading" ||
    state.phase === "retrieving";

  return (
    <div className="sutra-autosync-wrap">
      <button
        type="button"
        className={`sutra-nb-autosync-pill is-${state.phase}`}
        onClick={() => setOpen((prev) => !prev)}
        aria-expanded={open}
        aria-label={`Transparent file sync: ${state.label}`}
        title={state.lastError ?? "Inspect resolved local-to-remote file mappings"}
      >
        {isSpinning ? (
          <Loader2 size={12} strokeWidth={2} className="is-spinning" />
        ) : state.phase === "error" ? (
          <AlertTriangle size={12} strokeWidth={2} />
        ) : (
          <CheckCircle2 size={12} strokeWidth={2} />
        )}
        <span>{state.label}</span>
      </button>

      {open ? (
        <div
          className="sutra-autosync-popover"
          role="dialog"
          aria-label="Synchronized Path Details"
        >
          <div className="sutra-autosync-popover-head">
            <span>Transparent Path Resolution &amp; Sync</span>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={() => setOpen(false)}
              aria-label="Close sync details"
            >
              <X size={12} strokeWidth={1.85} />
            </button>
          </div>

          {state.lastError ? (
            <div className="sutra-nb-setup-banner is-error">
              <AlertTriangle size={13} strokeWidth={1.85} />
              <span className="sutra-pre-wrap">{state.lastError}</span>
            </div>
          ) : null}

          {state.references.length === 0 ? (
            <div className="sutra-autosync-empty">
              No local file references detected in the active execution.
            </div>
          ) : (
            <div className="sutra-autosync-ref-list">
              {state.references.map((refItem, idx) => (
                <div
                  key={`${refItem.localPath}-${idx}`}
                  className="sutra-autosync-ref-card"
                >
                  <div className="sutra-autosync-ref-top">
                    <span className={`sutra-remote-status-pill is-${refItem.status}`}>
                      {refItem.status}
                    </span>
                    <span className="sutra-autosync-change-badge">
                      {refItem.changeState} · {formatSize(refItem.sizeBytes)}
                    </span>
                    {refItem.sha256 ? (
                      <span className="sutra-autosync-hash is-mono">
                        #{refItem.sha256.slice(0, 8)}
                      </span>
                    ) : null}
                  </div>
                  <div className="sutra-autosync-path-row">
                    <span className="sutra-autosync-path-label">Local:</span>
                    <span className="is-mono">{refItem.localPath}</span>
                  </div>
                  {refItem.remotePath ? (
                    <div className="sutra-autosync-path-row">
                      <span className="sutra-autosync-path-label">Remote:</span>
                      <span className="is-mono">{refItem.remotePath}</span>
                    </div>
                  ) : null}
                  <div className="sutra-autosync-meta-foot">
                    Line {refItem.lineNumber} · {formatTimestamp(refItem.lastSyncedAt)}
                  </div>
                </div>
              ))}
            </div>
          )}

          {state.retrievedArtifacts.length > 0 ? (
            <div className="sutra-autosync-artifacts">
              <div className="sutra-remote-section-label">
                <Download size={12} strokeWidth={1.85} /> Retrieved Outputs (
                {state.retrievedArtifacts.length})
              </div>
              {state.retrievedArtifacts.map((art) => (
                <div key={art.localPath} className="sutra-autosync-path-row">
                  <span className="is-mono">{art.localPath}</span>
                  <span>({art.resolution})</span>
                </div>
              ))}
            </div>
          ) : null}

          <div className="sutra-autosync-popover-foot">
            <button
              type="button"
              className="sutra-btn sutra-btn--secondary sutra-btn--xs"
              onClick={() => {
                setOpen(false);
                onOpenSyncPanel();
              }}
            >
              <FolderSync size={12} strokeWidth={1.8} />
              <span>Open Sync &amp; Artifacts Panel</span>
            </button>
          </div>
        </div>
      ) : null}
    </div>
  );
}

import { AlertTriangle, FileWarning, GitCompare, RefreshCw, Save, X } from "lucide-react";
import { useState } from "react";
import type { EditorDocument } from "@/features/editor/types/editor";
import { readFileFromPath } from "@/services/files/fileService";

interface ExternalChangeBannerProps {
  document: EditorDocument;
  onReloadFromDisk: (docId: string) => void;
  onKeepMyChanges: (docId: string) => void;
  onSaveAs: () => void;
}

export function ExternalChangeBanner({
  document,
  onReloadFromDisk,
  onKeepMyChanges,
  onSaveAs,
}: ExternalChangeBannerProps) {
  const [diskPreview, setDiskPreview] = useState<string | null>(null);
  const [compareOpen, setCompareOpen] = useState(false);
  const [compareError, setCompareError] = useState<string | null>(null);

  if (document.externalStatus === "ok") {
    return null;
  }

  const handleCompare = async () => {
    if (!document.path) return;
    try {
      setCompareError(null);
      const latest = await readFileFromPath(document.path);
      setDiskPreview(latest.content);
      setCompareOpen(true);
    } catch (err) {
      setCompareError(
        err instanceof Error ? err.message : "Unable to read disk version.",
      );
    }
  };

  if (document.externalStatus === "deleted") {
    return (
      <div className="sutra-conflict-banner is-deleted" role="alert">
        <div className="sutra-conflict-msg">
          <FileWarning size={15} strokeWidth={1.8} />
          <span>
            <strong>{document.name}</strong> was deleted on disk. Your in-memory
            buffer is preserved.
          </span>
        </div>
        <div className="sutra-conflict-actions">
          <button
            type="button"
            className="sutra-btn sutra-btn--primary sutra-btn--sm"
            onClick={onSaveAs}
          >
            <Save size={13} strokeWidth={1.8} />
            <span>Save As...</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => onKeepMyChanges(document.id)}
          >
            <X size={13} strokeWidth={1.8} />
            <span>Dismiss</span>
          </button>
        </div>
      </div>
    );
  }

  return (
    <>
      <div
        className={`sutra-conflict-banner ${document.isDirty ? "is-conflict" : "is-modified"}`}
        role="alert"
      >
        <div className="sutra-conflict-msg">
          <AlertTriangle size={15} strokeWidth={1.8} />
          <span>
            {document.isDirty
              ? `"${document.name}" changed on disk and you have unsaved changes.`
              : `"${document.name}" was modified on disk.`}
          </span>
          {compareError ? (
            <span className="sutra-conflict-err">{compareError}</span>
          ) : null}
        </div>
        <div className="sutra-conflict-actions">
          <button
            type="button"
            className="sutra-btn sutra-btn--primary sutra-btn--sm"
            onClick={() => onReloadFromDisk(document.id)}
          >
            <RefreshCw size={13} strokeWidth={1.8} />
            <span>Reload from Disk</span>
          </button>
          {document.isDirty ? (
            <>
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                onClick={() => {
                  void handleCompare();
                }}
              >
                <GitCompare size={13} strokeWidth={1.8} />
                <span>Compare Changes</span>
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                onClick={() => onKeepMyChanges(document.id)}
              >
                <span>Keep My Changes</span>
              </button>
            </>
          ) : (
            <button
              type="button"
              className="sutra-btn sutra-btn--secondary sutra-btn--sm"
              onClick={() => onKeepMyChanges(document.id)}
            >
              <span>Dismiss</span>
            </button>
          )}
        </div>
      </div>

      {compareOpen && diskPreview !== null ? (
        <div
          className="sutra-modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label="Compare disk changes"
        >
          <div className="sutra-modal sutra-modal--wide">
            <div className="sutra-modal-header">
              <GitCompare size={17} strokeWidth={1.8} />
              <h2 className="sutra-modal-title">
                Compare Changes — {document.name}
              </h2>
            </div>
            <div className="sutra-compare-grid">
              <div className="sutra-compare-pane">
                <div className="sutra-compare-label">On Disk (External)</div>
                <pre className="sutra-compare-pre">{diskPreview}</pre>
              </div>
              <div className="sutra-compare-pane">
                <div className="sutra-compare-label">Your Unsaved Buffer</div>
                <pre className="sutra-compare-pre">{document.content}</pre>
              </div>
            </div>
            <div className="sutra-modal-actions">
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary"
                onClick={() => setCompareOpen(false)}
              >
                Close
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary"
                onClick={() => {
                  setCompareOpen(false);
                  onKeepMyChanges(document.id);
                }}
              >
                Keep My Changes
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--primary"
                onClick={() => {
                  setCompareOpen(false);
                  onReloadFromDisk(document.id);
                }}
              >
                Reload from Disk
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </>
  );
}

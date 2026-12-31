import { Trash2 } from "lucide-react";
import type { WorkspaceEntry } from "@/services/workspace/workspaceTypes";

interface DeleteConfirmDialogProps {
  entry: WorkspaceEntry | null;
  onConfirm: (entry: WorkspaceEntry) => void;
  onCancel: () => void;
}

export function DeleteConfirmDialog({
  entry,
  onConfirm,
  onCancel,
}: DeleteConfirmDialogProps) {
  if (!entry) return null;

  return (
    <div
      className="sutra-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="sutra-delete-title"
    >
      <div className="sutra-modal">
        <div className="sutra-modal-header">
          <Trash2 size={18} strokeWidth={1.8} className="sutra-modal-icon" />
          <h2 id="sutra-delete-title" className="sutra-modal-title">
            Move "{entry.name}" to Trash?
          </h2>
        </div>

        <p className="sutra-modal-body">
          {entry.isDir
            ? "This folder and its contents will be moved to your operating system's Recycle Bin / Trash."
            : "This file will be moved to your operating system's Recycle Bin / Trash."}
        </p>

        <div className="sutra-modal-actions">
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary"
            onClick={onCancel}
          >
            Cancel
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--danger"
            onClick={() => onConfirm(entry)}
          >
            Move to Trash
          </button>
        </div>
      </div>
    </div>
  );
}

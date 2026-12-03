import { AlertTriangle } from "lucide-react";
import type { PendingClosePrompt } from "@/features/editor/hooks/useEditorWorkspace";

interface UnsavedChangesDialogProps {
  prompt: PendingClosePrompt | null;
  onResolve: (choice: "save" | "discard" | "cancel") => void;
}

export function UnsavedChangesDialog({
  prompt,
  onResolve,
}: UnsavedChangesDialogProps) {
  if (!prompt || prompt.dirtyDocuments.length === 0) {
    return null;
  }

  const count = prompt.dirtyDocuments.length;
  const firstName = prompt.dirtyDocuments[0]?.name ?? "document";
  const headline =
    count === 1
      ? `Save changes to "${firstName}"?`
      : `Save changes to ${count} unsaved files?`;

  return (
    <div
      className="sutra-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-labelledby="sutra-unsaved-title"
    >
      <div className="sutra-modal">
        <div className="sutra-modal-header">
          <AlertTriangle
            size={18}
            strokeWidth={1.8}
            className="sutra-modal-icon"
          />
          <h2 id="sutra-unsaved-title" className="sutra-modal-title">
            {headline}
          </h2>
        </div>

        <p className="sutra-modal-body">
          Your changes will be lost if you close without saving.
        </p>

        {count > 1 ? (
          <ul className="sutra-modal-list">
            {prompt.dirtyDocuments.map((doc) => (
              <li key={doc.id}>{doc.name}</li>
            ))}
          </ul>
        ) : null}

        <div className="sutra-modal-actions">
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary"
            onClick={() => onResolve("cancel")}
          >
            Cancel
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--danger"
            onClick={() => onResolve("discard")}
          >
            {count > 1 ? "Don't Save All" : "Don't Save"}
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--primary"
            onClick={() => onResolve("save")}
          >
            {count > 1 ? "Save All" : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}

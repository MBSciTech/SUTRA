import { Code2, FileCode, Search, Sparkles, X } from "lucide-react";
import { useEffect, useState } from "react";
import type { LspPickerState } from "@/features/language/useLspWorkspace";
import type { LspCodeActionItem } from "@/services/language/languageTypes";

interface LspPickerModalProps {
  state: LspPickerState | null;
  onDismiss: () => void;
  onJumpToLocation: (path: string, line: number, column: number) => void;
  onQueryWorkspaceSymbols: (query: string) => void;
  onPerformRename: (
    docRef: string,
    pos: { line: number; character: number },
    newName: string,
  ) => void;
  onApplyCodeAction: (docRef: string, action: LspCodeActionItem) => void;
}

export function LspPickerModal({
  state,
  onDismiss,
  onJumpToLocation,
  onQueryWorkspaceSymbols,
  onPerformRename,
  onApplyCodeAction,
}: LspPickerModalProps) {
  const [renameValue, setRenameValue] = useState("");
  const [symbolQuery, setSymbolQuery] = useState("");

  useEffect(() => {
    if (!state) return;
    if (state.kind === "rename") {
      setRenameValue(state.initialName);
    } else if (state.kind === "symbols") {
      setSymbolQuery("");
    }

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onDismiss();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [state, onDismiss]);

  if (!state) return null;

  return (
    <div
      className="sutra-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={
        state.kind === "rename" ? "Rename Symbol" : state.title
      }
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onDismiss();
      }}
    >
      <div className="sutra-modal sutra-lsp-modal">
        <div className="sutra-lsp-modal-head">
          <div className="sutra-lsp-modal-title">
            {state.kind === "code-actions" ? (
              <Sparkles size={14} strokeWidth={1.85} />
            ) : state.kind === "symbols" ? (
              <Code2 size={14} strokeWidth={1.85} />
            ) : (
              <FileCode size={14} strokeWidth={1.85} />
            )}
            <span>
              {state.kind === "rename" ? "Rename Symbol" : state.title}
            </span>
          </div>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onDismiss}
            aria-label="Close modal"
          >
            <X size={14} strokeWidth={1.8} />
          </button>
        </div>

        {state.kind === "rename" ? (
          <form
            className="sutra-lsp-rename-form"
            onSubmit={(e) => {
              e.preventDefault();
              const trimmed = renameValue.trim();
              if (trimmed) {
                onPerformRename(state.docRef, state.position, trimmed);
              }
            }}
          >
            <label className="sutra-lsp-rename-label">
              New symbol name:
              <input
                type="text"
                className="sutra-sc-commit-input"
                value={renameValue}
                onChange={(e) => setRenameValue(e.target.value)}
                autoFocus
              />
            </label>
            <div className="sutra-modal-actions">
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary"
                onClick={onDismiss}
              >
                Cancel
              </button>
              <button
                type="submit"
                className="sutra-btn sutra-btn--primary"
                disabled={!renameValue.trim()}
              >
                Rename
              </button>
            </div>
          </form>
        ) : state.kind === "symbols" ? (
          <div className="sutra-lsp-picker-body">
            {state.allowWorkspaceQuery ? (
              <form
                className="sutra-lsp-symbol-search"
                onSubmit={(e) => {
                  e.preventDefault();
                  onQueryWorkspaceSymbols(symbolQuery);
                }}
              >
                <Search size={13} />
                <input
                  type="text"
                  value={symbolQuery}
                  onChange={(e) => setSymbolQuery(e.target.value)}
                  placeholder="Search workspace symbols (Enter)..."
                  aria-label="Workspace symbol query"
                />
              </form>
            ) : null}
            <div className="sutra-lsp-picker-list">
              {state.items.length === 0 ? (
                <div className="sutra-problems-empty">No symbols found.</div>
              ) : (
                state.items.map((sym, idx) => (
                  <button
                    key={`${sym.name}:${idx}`}
                    type="button"
                    className="sutra-lsp-picker-row"
                    onClick={() => {
                      if (sym.path) {
                        onJumpToLocation(
                          sym.path,
                          sym.range.start.line + 1,
                          sym.range.start.character + 1,
                        );
                        onDismiss();
                      }
                    }}
                  >
                    <span className="sutra-lsp-picker-primary">{sym.name}</span>
                    <span className="sutra-lsp-picker-meta">
                      {sym.containerName ? `${sym.containerName} · ` : ""}
                      Ln {sym.range.start.line + 1}
                    </span>
                  </button>
                ))
              )}
            </div>
          </div>
        ) : state.kind === "locations" ? (
          <div className="sutra-lsp-picker-list">
            {state.items.map((loc, idx) => {
              const target = loc.path ?? loc.uri;
              return (
                <button
                  key={`${loc.uri}:${idx}`}
                  type="button"
                  className="sutra-lsp-picker-row"
                  onClick={() => {
                    if (loc.path) {
                      onJumpToLocation(
                        loc.path,
                        loc.range.start.line + 1,
                        loc.range.start.character + 1,
                      );
                      onDismiss();
                    }
                  }}
                >
                  <span className="sutra-lsp-picker-primary">{target}</span>
                  <span className="sutra-lsp-picker-meta">
                    Ln {loc.range.start.line + 1}, Col{" "}
                    {loc.range.start.character + 1}
                  </span>
                </button>
              );
            })}
          </div>
        ) : (
          <div className="sutra-lsp-picker-list">
            {state.items.map((action, idx) => (
              <button
                key={`${action.title}:${idx}`}
                type="button"
                className="sutra-lsp-picker-row"
                onClick={() => onApplyCodeAction(state.docRef, action)}
              >
                <span className="sutra-lsp-picker-primary">
                  {action.title}
                </span>
                {action.kind ? (
                  <span className="sutra-lsp-picker-meta">{action.kind}</span>
                ) : null}
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

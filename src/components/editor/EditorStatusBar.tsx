import { CheckCircle2, CircleDot, Lock } from "lucide-react";
import { getAllLanguages } from "@/features/editor/languages/languageRegistry";
import type { EditorDocument, EditorOptions } from "@/features/editor/types/editor";
import type { LineEnding } from "@/services/files/fileTypes";
import type { AppInfo } from "@/types/app";

interface EditorStatusBarProps {
  activeDocument: EditorDocument | null;
  options: EditorOptions;
  appInfo: AppInfo | null;
  onChangeLanguage: (id: string, languageId: string) => void;
  onToggleLineEnding: (id: string, next: LineEnding) => void;
  onCycleIndentation: () => void;
}

export function EditorStatusBar({
  activeDocument,
  options,
  appInfo,
  onChangeLanguage,
  onToggleLineEnding,
  onCycleIndentation,
}: EditorStatusBarProps) {
  const languages = getAllLanguages();

  return (
    <footer className="sutra-statusbar" aria-label="Editor status bar">
      <div className="sutra-statusbar-group">
        {activeDocument ? (
          <>
            <span
              className={`sutra-status-pill ${
                activeDocument.isDirty ? "is-dirty" : "is-saved"
              }`}
            >
              {activeDocument.isDirty ? (
                <>
                  <CircleDot size={12} strokeWidth={2} />
                  <span>Unsaved</span>
                </>
              ) : (
                <>
                  <CheckCircle2 size={12} strokeWidth={2} />
                  <span>Saved</span>
                </>
              )}
            </span>

            {activeDocument.isReadOnly ? (
              <span className="sutra-status-pill is-readonly">
                <Lock size={11} strokeWidth={2} />
                <span>Read-Only</span>
              </span>
            ) : null}

            <span className="sutra-status-item" data-testid="status-cursor">
              Ln {activeDocument.cursorPosition.line}, Col{" "}
              {activeDocument.cursorPosition.column}
              {activeDocument.selectionCount > 1
                ? ` (${activeDocument.selectionCount} cursors)`
                : ""}
            </span>
          </>
        ) : (
          <span className="sutra-status-item is-muted">No file open</span>
        )}
      </div>

      <div className="sutra-statusbar-group">
        {activeDocument ? (
          <>
            <button
              type="button"
              className="sutra-status-btn"
              onClick={onCycleIndentation}
              title="Cycle indentation (Spaces: 2 / Spaces: 4 / Tabs: 2 / Tabs: 4)"
            >
              {options.insertSpaces ? "Spaces" : "Tabs"}: {options.tabSize}
            </button>

            <span className="sutra-status-item">{activeDocument.encoding}</span>

            <button
              type="button"
              className="sutra-status-btn"
              onClick={() =>
                onToggleLineEnding(
                  activeDocument.id,
                  activeDocument.lineEnding === "LF" ? "CRLF" : "LF",
                )
              }
              title="Toggle line ending format"
            >
              {activeDocument.lineEnding}
            </button>

            <select
              className="sutra-status-select"
              aria-label="Document language"
              value={activeDocument.language}
              onChange={(e) =>
                onChangeLanguage(activeDocument.id, e.target.value)
              }
            >
              {languages.map((lang) => (
                <option key={lang.id} value={lang.id}>
                  {lang.label}
                </option>
              ))}
            </select>
          </>
        ) : null}

        {appInfo ? (
          <span
            className="sutra-status-runtime"
            title={`Backend connected: ${appInfo.name} v${appInfo.version} on ${appInfo.platform}`}
          >
            {appInfo.name} v{appInfo.version} · {appInfo.platform}
          </span>
        ) : null}
      </div>
    </footer>
  );
}

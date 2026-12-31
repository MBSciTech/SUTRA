import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  CheckCircle2,
  CircleDot,
  Cpu,
  GitBranch,
  Loader2,
  Lock,
  X,
} from "lucide-react";
import { getAllLanguages } from "@/features/editor/languages/languageRegistry";
import type { EditorDocument, EditorOptions } from "@/features/editor/types/editor";
import type { LineEnding } from "@/services/files/fileTypes";
import type { GitOperationEvent } from "@/services/git/gitTypes";
import type { LspStatusEvent } from "@/services/language/languageTypes";
import type { AppInfo } from "@/types/app";

interface EditorStatusBarProps {
  activeDocument: EditorDocument | null;
  options: EditorOptions;
  appInfo: AppInfo | null;
  gitBranch?: string | null;
  gitAhead?: number;
  gitBehind?: number;
  gitOperation?: GitOperationEvent | null;
  lspStatus?: LspStatusEvent | null;
  problemsCount?: number;
  onOpenSourceControl?: () => void;
  onCancelGitOperation?: () => void;
  onInspectOutput?: () => void;
  onOpenProblems?: () => void;
  onInspectLsp?: () => void;
  onToggleAutoSave?: () => void;
  onChangeLanguage: (id: string, languageId: string) => void;
  onToggleLineEnding: (id: string, next: LineEnding) => void;
  onCycleIndentation: () => void;
}

export function EditorStatusBar({
  activeDocument,
  options,
  appInfo,
  gitBranch = null,
  gitAhead = 0,
  gitBehind = 0,
  gitOperation = null,
  lspStatus = null,
  problemsCount = 0,
  onOpenSourceControl,
  onCancelGitOperation,
  onInspectOutput,
  onOpenProblems,
  onInspectLsp,
  onToggleAutoSave,
  onChangeLanguage,
  onToggleLineEnding,
  onCycleIndentation,
}: EditorStatusBarProps) {
  const languages = getAllLanguages();

  return (
    <footer className="sutra-statusbar" aria-label="Editor status bar">
      <div className="sutra-statusbar-group">
        {gitBranch ? (
          <button
            type="button"
            className="sutra-status-btn sutra-status-git"
            onClick={onOpenSourceControl}
            title={`Current Git branch: ${gitBranch}`}
            aria-label={`Git branch ${gitBranch}`}
          >
            <GitBranch size={12} strokeWidth={1.85} />
            <span>{gitBranch}</span>
            {gitAhead > 0 ? (
              <span className="sutra-status-ab">
                <ArrowUp size={10} />
                {gitAhead}
              </span>
            ) : null}
            {gitBehind > 0 ? (
              <span className="sutra-status-ab">
                <ArrowDown size={10} />
                {gitBehind}
              </span>
            ) : null}
          </button>
        ) : null}

        {gitOperation ? (
          <span className="sutra-status-op" role="status">
            <Loader2 size={12} strokeWidth={2} className="is-spinning" />
            <button
              type="button"
              className="sutra-status-btn"
              onClick={onInspectOutput}
              title="Inspect Git output log"
            >
              {gitOperation.label}...
            </button>
            {onCancelGitOperation ? (
              <button
                type="button"
                className="sutra-status-op-cancel"
                onClick={onCancelGitOperation}
                title={`Cancel ${gitOperation.label}`}
                aria-label={`Cancel ${gitOperation.label}`}
              >
                <X size={11} strokeWidth={2} />
              </button>
            ) : null}
          </span>
        ) : null}

        {onOpenProblems ? (
          <button
            type="button"
            className="sutra-status-btn"
            onClick={onOpenProblems}
            title="Open Problems panel"
            aria-label={`Problems ${problemsCount}`}
          >
            <AlertTriangle size={12} strokeWidth={1.85} />
            <span>{problemsCount}</span>
          </button>
        ) : null}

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

            {activeDocument.documentKind === "notebook" ? (
              <span className="sutra-status-item" data-testid="status-cursor">
                Jupyter Notebook
              </span>
            ) : (
              <span className="sutra-status-item" data-testid="status-cursor">
                Ln {activeDocument.cursorPosition.line}, Col{" "}
                {activeDocument.cursorPosition.column}
                {activeDocument.selectionCount > 1
                  ? ` (${activeDocument.selectionCount} cursors)`
                  : ""}
              </span>
            )}
          </>
        ) : (
          <span className="sutra-status-item is-muted">No file open</span>
        )}
      </div>

      <div className="sutra-statusbar-group">
        {onToggleAutoSave ? (
          <button
            type="button"
            className="sutra-status-btn"
            onClick={onToggleAutoSave}
            title={
              options.autoSave
                ? "Auto Save is enabled (click to disable)"
                : "Auto Save is disabled (click to enable)"
            }
            aria-label={`Auto Save ${options.autoSave ? "On" : "Off"}`}
          >
            Auto Save: {options.autoSave ? "On" : "Off"}
          </button>
        ) : null}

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

            {activeDocument.documentKind === "notebook" ? (
              <span className="sutra-status-item">Notebook (.ipynb)</span>
            ) : (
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
            )}
          </>
        ) : null}

        {lspStatus ? (
          <button
            type="button"
            className={`sutra-status-btn sutra-status-lsp is-${lspStatus.status}`}
            onClick={onInspectLsp}
            title={
              lspStatus.message ??
              `LSP (${lspStatus.serverId}): ${lspStatus.status}`
            }
            aria-label={`LSP ${lspStatus.serverId} ${lspStatus.status}`}
          >
            <Cpu size={12} strokeWidth={1.85} />
            <span>
              LSP: {lspStatus.serverId} ({lspStatus.status})
            </span>
          </button>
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

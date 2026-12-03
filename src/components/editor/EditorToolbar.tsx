import {
  FilePlus,
  FolderOpen,
  Lock,
  Moon,
  Redo2,
  Replace,
  Save,
  SaveAll,
  Search,
  Sun,
  Undo2,
  Unlock,
  WrapText,
} from "lucide-react";
import type { EditorDocument, EditorOptions } from "@/features/editor/types/editor";
import type { SutraTheme } from "@/services/settings/themeService";

interface EditorToolbarProps {
  activeDocument: EditorDocument | null;
  options: EditorOptions;
  theme: SutraTheme;
  onNewFile: () => void;
  onOpenFile: () => void;
  onSave: () => void;
  onSaveAs: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onFind: () => void;
  onReplace: () => void;
  onToggleWordWrap: () => void;
  onToggleReadOnly: () => void;
  onToggleTheme: () => void;
}

function SutraThreadMark() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
    >
      <path
        d="M4 17C8.5 17 8.5 7 13 7C16.5 7 16.5 14 20 14"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
      />
      <circle cx="4" cy="17" r="2" fill="currentColor" />
      <circle cx="13" cy="7" r="2" fill="currentColor" />
      <circle cx="20" cy="14" r="2" fill="currentColor" />
    </svg>
  );
}

export function EditorToolbar({
  activeDocument,
  options,
  theme,
  onNewFile,
  onOpenFile,
  onSave,
  onSaveAs,
  onUndo,
  onRedo,
  onFind,
  onReplace,
  onToggleWordWrap,
  onToggleReadOnly,
  onToggleTheme,
}: EditorToolbarProps) {
  const hasDoc = activeDocument !== null;
  const canSave = hasDoc && (activeDocument.isDirty || activeDocument.isUntitled);

  return (
    <header className="sutra-toolbar" aria-label="Editor toolbar">
      <div className="sutra-toolbar-group">
        <div className="sutra-toolbar-brand" title="SUTRA (सूत्र)">
          <span className="sutra-toolbar-mark">
            <SutraThreadMark />
          </span>
          <span className="sutra-toolbar-name">SUTRA</span>
        </div>

        <span className="sutra-toolbar-sep" aria-hidden="true" />

        <button
          type="button"
          className="sutra-icon-btn"
          onClick={onNewFile}
          title="New File (Ctrl+N)"
          aria-label="New File"
        >
          <FilePlus size={15} strokeWidth={1.75} />
          <span className="sutra-btn-label">New</span>
        </button>

        <button
          type="button"
          className="sutra-icon-btn"
          onClick={onOpenFile}
          title="Open File (Ctrl+O)"
          aria-label="Open File"
        >
          <FolderOpen size={15} strokeWidth={1.75} />
          <span className="sutra-btn-label">Open</span>
        </button>

        <button
          type="button"
          className="sutra-icon-btn"
          disabled={!canSave}
          onClick={onSave}
          title="Save (Ctrl+S)"
          aria-label="Save"
        >
          <Save size={15} strokeWidth={1.75} />
          <span className="sutra-btn-label">Save</span>
        </button>

        <button
          type="button"
          className="sutra-icon-btn"
          disabled={!hasDoc}
          onClick={onSaveAs}
          title="Save As (Ctrl+Shift+S)"
          aria-label="Save As"
        >
          <SaveAll size={15} strokeWidth={1.75} />
        </button>
      </div>

      <div className="sutra-toolbar-group">
        {hasDoc ? (
          <>
            <button
              type="button"
              className="sutra-icon-btn"
              onClick={onUndo}
              title="Undo (Ctrl+Z)"
              aria-label="Undo"
            >
              <Undo2 size={15} strokeWidth={1.75} />
            </button>

            <button
              type="button"
              className="sutra-icon-btn"
              onClick={onRedo}
              title="Redo (Ctrl+Y)"
              aria-label="Redo"
            >
              <Redo2 size={15} strokeWidth={1.75} />
            </button>

            <span className="sutra-toolbar-sep" aria-hidden="true" />

            <button
              type="button"
              className="sutra-icon-btn"
              onClick={onFind}
              title="Find (Ctrl+F)"
              aria-label="Find"
            >
              <Search size={15} strokeWidth={1.75} />
            </button>

            <button
              type="button"
              className="sutra-icon-btn"
              onClick={onReplace}
              title="Replace (Ctrl+H)"
              aria-label="Replace"
            >
              <Replace size={15} strokeWidth={1.75} />
            </button>

            <button
              type="button"
              className={`sutra-icon-btn ${options.wordWrap ? "is-active" : ""}`}
              onClick={onToggleWordWrap}
              title="Toggle Word Wrap"
              aria-label="Toggle Word Wrap"
              aria-pressed={options.wordWrap}
            >
              <WrapText size={15} strokeWidth={1.75} />
            </button>

            <button
              type="button"
              className={`sutra-icon-btn ${activeDocument.isReadOnly ? "is-active" : ""}`}
              onClick={onToggleReadOnly}
              title={
                activeDocument.isReadOnly
                  ? "Read-Only Enabled (Click to Edit)"
                  : "Enable Read-Only Mode"
              }
              aria-label="Toggle Read-Only Mode"
              aria-pressed={activeDocument.isReadOnly}
            >
              {activeDocument.isReadOnly ? (
                <Lock size={15} strokeWidth={1.75} />
              ) : (
                <Unlock size={15} strokeWidth={1.75} />
              )}
            </button>

            <span className="sutra-toolbar-sep" aria-hidden="true" />
          </>
        ) : null}

        <button
          type="button"
          className="sutra-icon-btn"
          onClick={onToggleTheme}
          title={
            theme === "dark"
              ? "Switch to SUTRA Light"
              : "Switch to SUTRA Dark"
          }
          aria-label="Toggle Theme"
        >
          {theme === "dark" ? (
            <Sun size={15} strokeWidth={1.75} />
          ) : (
            <Moon size={15} strokeWidth={1.75} />
          )}
          <span className="sutra-btn-label">
            {theme === "dark" ? "Dark" : "Light"}
          </span>
        </button>
      </div>
    </header>
  );
}

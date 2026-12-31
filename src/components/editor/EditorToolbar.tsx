import {
  FilePlus,
  FolderInput,
  FolderOpen,
  Lock,
  Moon,
  PanelLeft,
  Redo2,
  Replace,
  Save,
  SaveAll,
  Search,
  Sun,
  Terminal as TerminalIcon,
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
  sidebarVisible: boolean;
  onToggleSidebar: () => void;
  panelVisible?: boolean;
  onTogglePanel?: () => void;
  onNewFile: () => void;
  onOpenFile: () => void;
  onOpenFolder: () => void;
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
      width="17"
      height="17"
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className="sutra-thread-svg"
    >
      <path
        d="M12 2.5L21.5 12L12 21.5L2.5 12Z"
        stroke="currentColor"
        strokeWidth="1.25"
        strokeOpacity="0.4"
      />
      <path
        className="sutra-thread-wave"
        d="M4.5 16.5C8.5 16.5 8.5 7.5 12.5 7.5C16.2 7.5 16.2 14 19.5 14"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
      <circle cx="4.5" cy="16.5" r="1.85" fill="currentColor" />
      <circle cx="12.5" cy="7.5" r="1.85" fill="currentColor" />
      <circle cx="19.5" cy="14" r="1.85" fill="currentColor" />
    </svg>
  );
}

export function EditorToolbar({
  activeDocument,
  options,
  theme,
  sidebarVisible,
  onToggleSidebar,
  panelVisible = false,
  onTogglePanel,
  onNewFile,
  onOpenFile,
  onOpenFolder,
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
  const canSave =
    hasDoc &&
    (activeDocument.isDirty ||
      activeDocument.isUntitled ||
      activeDocument.externalStatus === "deleted");

  return (
    <header className="sutra-toolbar" aria-label="Editor toolbar">
      <div className="sutra-toolbar-group">
        <div className="sutra-toolbar-brand" title="SUTRA (सूत्र)">
          <span className="sutra-toolbar-mark">
            <SutraThreadMark />
          </span>
          <span className="sutra-toolbar-name">SUTRA</span>
          <span className="sutra-toolbar-devanagari" aria-hidden="true">
            सूत्र
          </span>
        </div>

        <span className="sutra-toolbar-sep" aria-hidden="true" />

        <button
          type="button"
          className={`sutra-icon-btn ${sidebarVisible ? "is-active" : ""}`}
          onClick={onToggleSidebar}
          title="Toggle Sidebar (Ctrl+B)"
          aria-label="Toggle Sidebar"
          aria-pressed={sidebarVisible}
        >
          <PanelLeft size={15} strokeWidth={1.75} />
        </button>

        {onTogglePanel ? (
          <button
            type="button"
            className={`sutra-icon-btn ${panelVisible ? "is-active" : ""}`}
            onClick={onTogglePanel}
            title="Toggle Terminal Panel (Ctrl+`)"
            aria-label="Toggle Terminal Panel"
            aria-pressed={panelVisible}
          >
            <TerminalIcon size={15} strokeWidth={1.75} />
          </button>
        ) : null}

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
          onClick={onOpenFolder}
          title="Open Folder"
          aria-label="Open Folder"
        >
          <FolderInput size={15} strokeWidth={1.75} />
          <span className="sutra-btn-label">Folder</span>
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

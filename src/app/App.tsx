import { X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Editor, type EditorHandle } from "@/components/editor/Editor";
import { EditorEmptyState } from "@/components/editor/EditorEmptyState";
import { EditorStatusBar } from "@/components/editor/EditorStatusBar";
import { EditorTabs } from "@/components/editor/EditorTabs";
import { EditorToolbar } from "@/components/editor/EditorToolbar";
import { UnsavedChangesDialog } from "@/components/editor/UnsavedChangesDialog";
import { useEditorShortcuts } from "@/features/editor/hooks/useEditorShortcuts";
import { useEditorWorkspace } from "@/features/editor/hooks/useEditorWorkspace";
import { useAppInfo } from "@/hooks/useAppInfo";
import { ShellLayout } from "@/layouts/ShellLayout";
import {
  applyDocumentTheme,
  loadSavedTheme,
  saveThemePreference,
  type SutraTheme,
} from "@/services/settings/themeService";

const INDENTATION_PRESETS = [
  { insertSpaces: true, tabSize: 2 },
  { insertSpaces: true, tabSize: 4 },
  { insertSpaces: false, tabSize: 2 },
  { insertSpaces: false, tabSize: 4 },
] as const;

export function App() {
  const { appInfo, error: backendError } = useAppInfo();
  const [theme, setTheme] = useState<SutraTheme>(() => loadSavedTheme());
  const editorRef = useRef<EditorHandle | null>(null);

  const {
    state,
    activeDocument,
    pendingClose,
    notice,
    clearNotice,
    showInfo,
    createUntitled,
    openFromDialog,
    saveActiveDocument,
    saveActiveDocumentAs,
    activateDocument,
    cycleActiveDocument,
    requestCloseDocument,
    requestCloseOthers,
    requestCloseAll,
    closeSavedDocuments,
    resolvePendingClose,
    updateContent,
    updateCursor,
    updateScroll,
    setLanguage,
    setLineEnding,
    toggleReadOnly,
    updateOptions,
  } = useEditorWorkspace();

  useEffect(() => {
    applyDocumentTheme(theme);
    saveThemePreference(theme);
  }, [theme]);

  const toggleTheme = useCallback(() => {
    setTheme((prev) => (prev === "dark" ? "light" : "dark"));
  }, []);

  const cycleIndentation = useCallback(() => {
    const currentIndex = INDENTATION_PRESETS.findIndex(
      (preset) =>
        preset.insertSpaces === state.options.insertSpaces &&
        preset.tabSize === state.options.tabSize,
    );
    const next =
      INDENTATION_PRESETS[(currentIndex + 1) % INDENTATION_PRESETS.length]!;
    updateOptions({
      insertSpaces: next.insertSpaces,
      tabSize: next.tabSize,
    });
  }, [state.options.insertSpaces, state.options.tabSize, updateOptions]);

  const shortcutHandlers = useMemo(
    () => ({
      onNewFile: () => createUntitled(),
      onOpenFile: () => {
        void openFromDialog();
      },
      onSave: () => {
        void saveActiveDocument();
      },
      onSaveAs: () => {
        void saveActiveDocumentAs();
      },
      onCloseTab: () => {
        if (activeDocument) {
          requestCloseDocument(activeDocument.id);
        }
      },
      onFind: () => {
        editorRef.current?.openFind();
      },
      onReplace: () => {
        editorRef.current?.openReplace();
      },
      onCycleTab: (direction: 1 | -1) => {
        cycleActiveDocument(direction);
      },
      onReservedCommandPalette: () => {
        showInfo("Command Palette (Ctrl+Shift+P) is reserved for a future milestone.");
      },
    }),
    [
      activeDocument,
      createUntitled,
      cycleActiveDocument,
      openFromDialog,
      requestCloseDocument,
      saveActiveDocument,
      saveActiveDocumentAs,
      showInfo,
    ],
  );

  useEditorShortcuts(shortcutHandlers);

  const openDocumentIds = useMemo(
    () => state.documents.map((doc) => doc.id),
    [state.documents],
  );

  return (
    <ShellLayout
      header={
        <EditorToolbar
          activeDocument={activeDocument}
          options={state.options}
          theme={theme}
          onNewFile={() => createUntitled()}
          onOpenFile={() => {
            void openFromDialog();
          }}
          onSave={() => {
            void saveActiveDocument();
          }}
          onSaveAs={() => {
            void saveActiveDocumentAs();
          }}
          onUndo={() => editorRef.current?.undo()}
          onRedo={() => editorRef.current?.redo()}
          onFind={() => editorRef.current?.openFind()}
          onReplace={() => editorRef.current?.openReplace()}
          onToggleWordWrap={() =>
            updateOptions({ wordWrap: !state.options.wordWrap })
          }
          onToggleReadOnly={() => {
            if (activeDocument) {
              toggleReadOnly(activeDocument.id);
            }
          }}
          onToggleTheme={toggleTheme}
        />
      }
      footer={
        <EditorStatusBar
          activeDocument={activeDocument}
          options={state.options}
          appInfo={appInfo}
          onChangeLanguage={setLanguage}
          onToggleLineEnding={setLineEnding}
          onCycleIndentation={cycleIndentation}
        />
      }
    >
      {notice ? (
        <div
          className={`sutra-notice sutra-notice--${notice.tone}`}
          role={notice.tone === "error" ? "alert" : "status"}
        >
          <span>{notice.message}</span>
          <button
            type="button"
            className="sutra-notice-dismiss"
            onClick={clearNotice}
            aria-label="Dismiss notification"
          >
            <X size={14} strokeWidth={1.8} />
          </button>
        </div>
      ) : null}

      {state.documents.length > 0 && activeDocument ? (
        <>
          <EditorTabs
            documents={state.documents}
            activeDocumentId={state.activeDocumentId}
            onSelectTab={activateDocument}
            onCloseTab={requestCloseDocument}
            onCloseOthers={requestCloseOthers}
            onCloseSaved={closeSavedDocuments}
            onCloseAll={requestCloseAll}
            onNewFile={() => createUntitled()}
          />
          <Editor
            ref={editorRef}
            document={activeDocument}
            openDocumentIds={openDocumentIds}
            theme={theme}
            options={state.options}
            onContentChange={updateContent}
            onCursorChange={updateCursor}
            onScrollChange={updateScroll}
          />
        </>
      ) : (
        <EditorEmptyState
          appInfo={appInfo}
          backendError={backendError}
          onNewFile={() => createUntitled()}
          onOpenFile={() => {
            void openFromDialog();
          }}
        />
      )}

      <UnsavedChangesDialog
        prompt={pendingClose}
        onResolve={(choice) => {
          void resolvePendingClose(choice);
        }}
      />
    </ShellLayout>
  );
}

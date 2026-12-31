import { getCurrentWindow } from "@tauri-apps/api/window";
import { X } from "lucide-react";
import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";

const LazyNotebookEditor = lazy(
  () => import("@/components/notebook/NotebookEditor"),
);
import { Editor, type EditorHandle } from "@/components/editor/Editor";
import { EditorEmptyState } from "@/components/editor/EditorEmptyState";
import { EditorStatusBar } from "@/components/editor/EditorStatusBar";
import { EditorTabs } from "@/components/editor/EditorTabs";
import { EditorToolbar } from "@/components/editor/EditorToolbar";
import { ExternalChangeBanner } from "@/components/editor/ExternalChangeBanner";
import { UnsavedChangesDialog } from "@/components/editor/UnsavedChangesDialog";
import { ActivityBar } from "@/components/layout/ActivityBar";
import { AgentWorkspace } from "@/components/agent/AgentWorkspace";
import {
  QuickPaletteModal,
  type QuickPaletteCommand,
  type QuickPaletteMode,
} from "@/components/command/QuickPaletteModal";
import { DebugSidebar } from "@/components/debugging/DebugSidebar";
import { ExtensionsSidebar } from "@/components/extensions/ExtensionsSidebar";
import { WorkspaceSearchSidebar } from "@/components/workspace/WorkspaceSearchSidebar";
import { GitDiffView } from "@/components/git/GitDiffView";
import { GitHistoryView } from "@/components/git/GitHistoryView";
import { GitMergeView } from "@/components/git/GitMergeView";
import { SourceControlSidebar } from "@/components/git/SourceControlSidebar";
import { LspPickerModal } from "@/components/language/LspPickerModal";
import { DebugConsolePanel } from "@/components/panels/DebugConsolePanel";
import { DockPanel } from "@/components/panels/DockPanel";
import { OutputPanel } from "@/components/panels/OutputPanel";
import { ProblemsPanel } from "@/components/panels/ProblemsPanel";
import { TerminalPanel } from "@/components/terminal/TerminalPanel";
import { ExplorerSidebar } from "@/components/workspace/ExplorerSidebar";
import { useEditorShortcuts } from "@/features/editor/hooks/useEditorShortcuts";
import { useEditorWorkspace } from "@/features/editor/hooks/useEditorWorkspace";
import { normalizePathKey } from "@/features/editor/state/editorReducer";
import { useAgentWorkspace } from "@/features/agent/useAgentWorkspace";
import {
  onAgentEditorOpRequest,
  resolveAgentEditorOp,
} from "@/services/agent/agentService";
import type { ActiveEditorContext } from "@/services/agent/agentTypes";
import { useGitWorkspace } from "@/features/git/useGitWorkspace";
import type { DebugEditorBridge } from "@/features/debugging/codemirrorDebugExtension";
import { useDebugWorkspace } from "@/features/debugging/useDebugWorkspace";
import { useExtensions } from "@/features/extensions/useExtensions";
import type { LspEditorBridge } from "@/features/language/codemirrorLspExtension";
import { useLspWorkspace } from "@/features/language/useLspWorkspace";
import { usePanelState } from "@/features/panels/usePanelState";
import { useTerminalSessions } from "@/features/terminal/useTerminalSessions";
import {
  loadRestorableSessionDocuments,
  useWorkspace,
} from "@/features/workspace/hooks/useWorkspace";
import { useAppInfo } from "@/hooks/useAppInfo";
import { ShellLayout } from "@/layouts/ShellLayout";
import {
  applyDocumentTheme,
  loadSavedTheme,
  saveThemePreference,
  type SutraTheme,
} from "@/services/settings/themeService";
import {
  getAppPreference,
  setAppPreference,
} from "@/services/workspace/workspaceService";

const AUTO_SAVE_STORAGE_KEY = "sutra.settings.autoSave";

const INDENTATION_PRESETS = [
  { insertSpaces: true, tabSize: 2 },
  { insertSpaces: true, tabSize: 4 },
  { insertSpaces: false, tabSize: 2 },
  { insertSpaces: false, tabSize: 4 },
] as const;

type PendingAppTransition =
  | { kind: "exit-app" }
  | { kind: "close-workspace" }
  | { kind: "open-folder-dialog" }
  | { kind: "open-workspace-path"; path: string };

export function App() {
  const { appInfo, error: backendError } = useAppInfo();
  const [theme, setTheme] = useState<SutraTheme>(() => loadSavedTheme());
  const [agentOpen, setAgentOpen] = useState(false);
  const [agentExpanded, setAgentExpanded] = useState(false);
  const [paletteMode, setPaletteMode] = useState<QuickPaletteMode | null>(null);
  const [pendingTransition, setPendingTransition] =
    useState<PendingAppTransition | null>(null);
  const editorRef = useRef<EditorHandle | null>(null);

  const {
    state,
    activeDocument,
    hasDirtyDocuments,
    pendingClose,
    notice,
    clearNotice,
    showError,
    showInfo,
    createUntitled,
    openFromDialog,
    openFromPath,
    promotePreviewDocument,
    saveActiveDocument,
    saveActiveDocumentAs,
    saveAllDirtyDocuments,
    flushAutoSave,
    activateDocument,
    cycleActiveDocument,
    requestCloseDocument,
    requestCloseOthers,
    requestCloseAll,
    closeSavedDocuments,
    closeAllDocumentsForce,
    resolvePendingClose,
    updateContent,
    updateCursor,
    updateScroll,
    setLanguage,
    setLineEnding,
    toggleReadOnly,
    updateOptions,
    markExternalModified,
    dismissExternalStatus,
    reloadDocumentFromDisk,
    markExternalDeleted,
    reconcileExternalRename,
    reopenLastClosedDocument,
    activateDocumentByIndex,
    zoomFont,
    restoreSessionDocuments,
  } = useEditorWorkspace();

  const handleNotebookNotify = useCallback(
    (tone: "error" | "info", msg: string) => {
      if (tone === "error") showError(msg, msg);
      else showInfo(msg);
    },
    [showError, showInfo],
  );

  const workspaceBridge = useMemo(
    () => ({
      onOpenFileFromExplorer: async (path: string, isPreview: boolean) => {
        await openFromPath(path, { isPreview });
      },
      onRestoreSession: async (
        session: Parameters<typeof loadRestorableSessionDocuments>[0] | null,
      ) => {
        if (!session) {
          restoreSessionDocuments([], null);
          return;
        }
        const docs = await loadRestorableSessionDocuments(session);
        restoreSessionDocuments(docs, session.activeDocumentPath);
      },
      onRestoreTheme: (savedTheme: SutraTheme) => {
        setTheme(savedTheme);
      },
      onExternalFilesModified: (paths: string[]) => {
        for (const p of paths) {
          markExternalModified(p);
        }
      },
      onExternalFilesRemoved: (paths: string[]) => {
        for (const p of paths) {
          markExternalDeleted(p);
        }
      },
      onExternalPathsRenamed: (
        pairs: Array<{ fromPath: string; toPath: string }>,
      ) => {
        for (const pair of pairs) {
          reconcileExternalRename(pair.fromPath, pair.toPath);
        }
      },
      onWorkspaceNotice: (tone: "error" | "info", message: string) => {
        if (tone === "error") {
          showError(message, message);
        } else {
          showInfo(message);
        }
      },
    }),
    [
      markExternalDeleted,
      markExternalModified,
      openFromPath,
      reconcileExternalRename,
      restoreSessionDocuments,
      showError,
      showInfo,
    ],
  );

  const {
    workspace,
    entriesByDir,
    expandedFolders,
    pinnedFolders,
    activeExplorerView,
    loadingFolders,
    showHiddenFiles,
    sidebarVisible,
    sidebarWidth,
    activePanel,
    recentWorkspaces,
    missingWorkspacePath,
    isRestoring,
    selectedPath,
    setSelectedPath,
    openFolderFromDialog,
    openWorkspacePath,
    closeWorkspace,
    removeRecentWorkspace,
    toggleFolder,
    expandFolder,
    collapseAllFolders,
    pinFolder,
    unpinFolder,
    selectExplorerView,
    refreshExplorer,
    toggleShowHiddenFiles,
    toggleSidebar,
    selectActivityPanel,
    updateSidebarWidth,
    createFile,
    createFolder,
    renameEntry,
    deleteEntryToTrash,
    revealEntry,
    persistSession,
  } = useWorkspace(workspaceBridge);

  const {
    layout: panelLayout,
    outputEntries,
    openPanelTab,
    togglePanelTab,
    closePanel,
    setPlacement: setPanelPlacement,
    setSizePx: setPanelSizePx,
    appendOutput,
    clearOutput,
  } = usePanelState();

  const terminal = useTerminalSessions({
    workspaceRoot: workspace?.rootPath ?? null,
    panelIsOpen: panelLayout.isOpen,
    activePanelTab: panelLayout.activeTab,
    onLog: appendOutput,
    onNotice: (tone, message) => {
      if (tone === "error") showError(message, message);
      else showInfo(message);
    },
  });

  const git = useGitWorkspace({
    workspaceRoot: workspace?.rootPath ?? null,
    onLog: appendOutput,
    onNotify: (tone, message) => {
      if (tone === "error") showError(message, message);
      else showInfo(message);
    },
  });

  const jumpToFileLocation = useCallback(
    async (path: string, line: number, column: number = 1) => {
      git.setActiveSurface(null);
      await openFromPath(path, { isPreview: false });
      window.setTimeout(() => {
        editorRef.current?.jumpToPosition(line, column);
      }, 40);
    },
    [git, openFromPath],
  );

  const debug = useDebugWorkspace({
    workspaceRoot: workspace?.rootPath ?? null,
    activeFilePath: activeDocument?.path ?? null,
    onJumpToLocation: jumpToFileLocation,
    onOpenDebugConsole: () => openPanelTab("debug-console"),
    onNotify: (tone, message) => {
      if (tone === "error") showError(message, message);
      else showInfo(message);
    },
  });

  const activeExtDocSnapshot = useMemo(
    () =>
      activeDocument
        ? {
            path: activeDocument.path,
            name: activeDocument.name,
            language: activeDocument.language,
            lineCount: activeDocument.content.split("\n").length,
            isDirty: activeDocument.isDirty,
          }
        : null,
    [
      activeDocument?.content,
      activeDocument?.isDirty,
      activeDocument?.language,
      activeDocument?.name,
      activeDocument?.path,
    ],
  );

  const extensions = useExtensions({
    workspaceRoot: workspace?.rootPath ?? null,
    activeDocument: activeExtDocSnapshot,
    onLog: (_source, level, message) => appendOutput("SUTRA", level, message),
    onNotify: (tone, message) => {
      if (tone === "error") showError(message, message);
      else showInfo(message);
    },
  });

  const debugEditorBridge = useMemo<DebugEditorBridge>(
    () => ({
      onToggleBreakpoint: (lineNumber: number) => {
        if (!activeDocument?.path) {
          showInfo("Save the file first to set a debugger breakpoint.");
          return;
        }
        debug.toggleBreakpoint(activeDocument.path, lineNumber);
      },
    }),
    [activeDocument?.path, debug, showInfo],
  );

  const activeDocBreakpoints = useMemo(
    () => debug.getBreakpointsForPath(activeDocument?.path ?? null),
    [activeDocument?.path, debug],
  );

  const activeDocDebugLine = useMemo(() => {
    if (!debug.activeExecutionLocation || !activeDocument?.path) return null;
    return normalizePathKey(debug.activeExecutionLocation.path) ===
      normalizePathKey(activeDocument.path)
      ? debug.activeExecutionLocation.line
      : null;
  }, [activeDocument?.path, debug.activeExecutionLocation]);

  const lsp = useLspWorkspace({
    workspaceRoot: workspace?.rootPath ?? null,
    documents: state.documents,
    activeDocument,
    tabSize: state.options.tabSize,
    insertSpaces: state.options.insertSpaces,
    onApplyDocumentContent: updateContent,
    onJumpToLocation: jumpToFileLocation,
    onLog: (_source, message, level = "info") =>
      appendOutput("LSP", level, message),
    onNotify: (tone, message) => {
      if (tone === "error") showError(message, message);
      else showInfo(message);
    },
  });

  const activeDocRefStr = activeDocument
    ? (activeDocument.path ??
      `untitled:///${activeDocument.id}/${encodeURIComponent(activeDocument.name)}`)
    : "";

  const lspEditorBridge = useMemo<LspEditorBridge>(
    () => ({
      getDocumentRef: () => activeDocRefStr,
      isLspReady: () => lsp.activeServerStatus?.status === "ready",
      requestCompletion: lsp.requestCompletionForEditor,
      requestHover: lsp.requestHoverForEditor,
      cancelRequests: lsp.cancelDocRequestsForEditor,
      getDiagnosticsForDoc: lsp.getDiagnosticsForDoc,
      onTriggerGoto: (kind, pos) => {
        void lsp.triggerGoto(kind, pos);
      },
      onTriggerReferences: (pos) => {
        void lsp.triggerReferences(pos);
      },
      onTriggerRename: (pos) => {
        lsp.openRenamePrompt(pos);
      },
      onTriggerCodeActions: (range) => {
        void lsp.triggerCodeActions(range);
      },
      onTriggerFormat: (range) => {
        void lsp.triggerFormat(range);
      },
      onTriggerDocumentSymbols: () => {
        void lsp.triggerDocumentSymbols();
      },
    }),
    [activeDocRefStr, lsp],
  );

  const gitConflictedCount = useMemo(
    () => (git.status?.changes ?? []).filter((c) => c.conflicted).length,
    [git.status],
  );

  const agentDiagnosticsSummary = useMemo(() => {
    if (lsp.allProblems.length === 0) return null;
    const lines = lsp.allProblems.slice(0, 40).map((item) => {
      const sev =
        item.diagnostic.severity === 1
          ? "ERROR"
          : item.diagnostic.severity === 2
            ? "WARN"
            : "INFO";
      const line = item.diagnostic.range.start.line + 1;
      return `[${sev}] ${item.path}:${line}: ${item.diagnostic.message}`;
    });
    if (lsp.allProblems.length > 40) {
      lines.push(`...and ${lsp.allProblems.length - 40} more diagnostics`);
    }
    return lines.join("\n");
  }, [lsp.allProblems]);

  const workspaceRootRef = useRef<string | null>(workspace?.rootPath ?? null);
  workspaceRootRef.current = workspace?.rootPath ?? null;
  const activeDocKindRef = useRef<string | null>(
    activeDocument?.documentKind ?? null,
  );
  activeDocKindRef.current = activeDocument?.documentKind ?? null;
  const activeDocumentRef = useRef(activeDocument);
  activeDocumentRef.current = activeDocument;

  const getActiveEditorContext = useCallback((): ActiveEditorContext | null => {
    const doc = activeDocumentRef.current;
    if (!doc) return null;
    const wsRoot = workspaceRootRef.current;
    let relativePath: string | null = null;
    if (wsRoot && doc.path) {
      const normWs = `${normalizePathKey(wsRoot).replace(/\/+$/, "")}/`;
      const normFile = normalizePathKey(doc.path);
      if (normFile.startsWith(normWs)) {
        relativePath = doc.path.replace(/\\/g, "/").slice(normWs.length);
      }
    }
    if (doc.documentKind === "notebook") {
      return {
        documentId: doc.id,
        version: doc.editVersion ?? 0,
        filePath: doc.path,
        relativePath,
        language: "json",
        isDirty: doc.isDirty,
        isReadOnly: doc.isReadOnly,
        isNotebook: true,
        content: "",
        cursorLine: 1,
        cursorColumn: 1,
        selectionStartOffset: 0,
        selectionEndOffset: 0,
        selectedText: "",
        hasSelection: false,
      };
    }
    const snap = editorRef.current?.getEditorSnapshot();
    if (!snap) return null;
    return {
      documentId: snap.documentId,
      version: snap.version,
      filePath: snap.filePath,
      relativePath,
      language: snap.language,
      isDirty: snap.isDirty,
      isReadOnly: snap.isReadOnly,
      isNotebook: false,
      content: snap.content,
      cursorLine: snap.cursorLine,
      cursorColumn: snap.cursorColumn,
      selectionStartOffset: snap.selectionStartOffset,
      selectionEndOffset: snap.selectionEndOffset,
      selectedText: snap.selectedText,
      hasSelection: snap.hasSelection,
    };
  }, []);

  const agent = useAgentWorkspace({
    workspaceRoot: workspace?.rootPath ?? null,
    activeFilePath: activeDocument?.path ?? null,
    selectedText: null,
    diagnosticsSummary: agentDiagnosticsSummary,
    getActiveEditorContext,
    onWorkspaceMutated: () => {
      void refreshExplorer();
    },
    onNotify: (tone, message) => {
      if (tone === "error") showError(message, message);
      else showInfo(message);
    },
  });

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | null = null;

    void onAgentEditorOpRequest(async (req) => {
      if (disposed) return;
      const currentWs = workspaceRootRef.current;
      if (
        !currentWs ||
        normalizePathKey(currentWs).replace(/\/+$/, "") !==
          normalizePathKey(req.workspaceRoot).replace(/\/+$/, "")
      ) {
        if (req.operation !== "open_created_file") {
          await resolveAgentEditorOp(req.requestId, {
            ok: false,
            operationId: req.requestId,
            filePath: req.targetFilePath,
            relativePath: req.relativePath,
            documentId: req.targetDocumentId,
            newVersion: null,
            beforeContent: null,
            afterContent: null,
            linesAffected: 0,
            summary: "Workspace switched",
            error: "Active workspace changed or closed; editor operation aborted.",
          }).catch(() => {});
        }
        return;
      }

      if (req.operation === "open_created_file") {
        if (req.targetFilePath) {
          await openFromPath(req.targetFilePath, { isPreview: false });
          await refreshExplorer();
        }
        return;
      }

      if (activeDocKindRef.current === "notebook" || !editorRef.current) {
        await resolveAgentEditorOp(req.requestId, {
          ok: false,
          operationId: req.requestId,
          filePath: req.targetFilePath,
          relativePath: req.relativePath,
          documentId: req.targetDocumentId,
          newVersion: null,
          beforeContent: null,
          afterContent: null,
          linesAffected: 0,
          summary: "Editor unavailable",
          error: "No active CodeMirror text editor instance is open.",
        }).catch(() => {});
        return;
      }

      const result = editorRef.current.applyAgentEditorOp(req);
      await resolveAgentEditorOp(req.requestId, result).catch(() => {});
    }).then((u) => {
      if (disposed) u();
      else unlisten = u;
    });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [openFromPath, refreshExplorer]);

  useEffect(() => {
    if (agent.pendingApproval) {
      setAgentOpen(true);
    }
  }, [agent.pendingApproval]);

  const toggleAgentWorkspace = useCallback(() => {
    setAgentOpen((prev) => {
      const next = !prev;
      if (!next) setAgentExpanded(false);
      return next;
    });
  }, []);

  useEffect(() => {
    applyDocumentTheme(theme);
    saveThemePreference(theme);
    void setAppPreference("theme", theme).catch(() => {});
  }, [theme]);

  const toggleTheme = useCallback(() => {
    setTheme((prev) => (prev === "dark" ? "light" : "dark"));
  }, []);

  // Hydrate & persist Auto Save setting (localStorage fast boot + SQLite app_preferences).
  const autoSaveHydratedRef = useRef(false);
  useEffect(() => {
    try {
      const localVal = window.localStorage.getItem(AUTO_SAVE_STORAGE_KEY);
      if (localVal === "false") {
        updateOptions({ autoSave: false });
      }
    } catch {
      // Ignore storage read errors
    }

    let active = true;
    getAppPreference("auto_save")
      .then((saved) => {
        if (!active) return;
        if (saved === "false" || saved === "true") {
          updateOptions({ autoSave: saved === "true" });
        }
      })
      .catch(() => {})
      .finally(() => {
        if (active) {
          autoSaveHydratedRef.current = true;
        }
      });
    return () => {
      active = false;
    };
  }, [updateOptions]);

  useEffect(() => {
    try {
      window.localStorage.setItem(
        AUTO_SAVE_STORAGE_KEY,
        String(state.options.autoSave),
      );
    } catch {
      // Ignore storage write errors
    }
    if (!autoSaveHydratedRef.current) return;
    void setAppPreference("auto_save", String(state.options.autoSave)).catch(
      () => {},
    );
  }, [state.options.autoSave]);

  // Debounced SQLite session persistence whenever workspace or editor session metadata updates.
  useEffect(() => {
    if (!workspace || isRestoring) return;
    const timer = window.setTimeout(() => {
      void persistSession(state.documents, activeDocument);
    }, 350);
    return () => {
      window.clearTimeout(timer);
    };
  }, [
    workspace,
    isRestoring,
    state.documents,
    activeDocument,
    expandedFolders,
    pinnedFolders,
    activeExplorerView,
    sidebarVisible,
    sidebarWidth,
    showHiddenFiles,
    persistSession,
  ]);

  // Warn before exiting the desktop window when unsaved documents exist.
  const dirtyRef = useRef(hasDirtyDocuments);
  dirtyRef.current = hasDirtyDocuments;
  const sessionSnapshotRef = useRef({
    documents: state.documents,
    activeDocument,
    persistSession,
    flushAutoSave,
    autoSave: state.options.autoSave,
  });
  sessionSnapshotRef.current = {
    documents: state.documents,
    activeDocument,
    persistSession,
    flushAutoSave,
    autoSave: state.options.autoSave,
  };

  useEffect(() => {
    let unlisten: (() => void) | null = null;

    try {
      const appWindow = getCurrentWindow();
      appWindow
        .onCloseRequested(async (event) => {
          await sessionSnapshotRef.current.persistSession(
            sessionSnapshotRef.current.documents,
            sessionSnapshotRef.current.activeDocument,
          );
          if (sessionSnapshotRef.current.autoSave) {
            const allClean = await sessionSnapshotRef.current.flushAutoSave();
            if (!allClean) {
              event.preventDefault();
              setPendingTransition({ kind: "exit-app" });
            }
            return;
          }
          if (dirtyRef.current) {
            event.preventDefault();
            setPendingTransition({ kind: "exit-app" });
          }
        })
        .then((fn) => {
          unlisten = fn;
        })
        .catch(() => {
          // Non-Tauri test environment
        });
    } catch {
      // Non-Tauri environment
    }

    return () => {
      unlisten?.();
    };
  }, []);

  const executeWorkspaceTransition = useCallback(
    async (transition: PendingAppTransition) => {
      if (transition.kind === "exit-app") {
        try {
          await getCurrentWindow().destroy();
        } catch {
          // Non-Tauri environment
        }
        return;
      }

      await persistSession(state.documents, activeDocument);

      if (transition.kind === "close-workspace") {
        closeAllDocumentsForce();
        await closeWorkspace();
      } else if (transition.kind === "open-folder-dialog") {
        await openFolderFromDialog();
      } else if (transition.kind === "open-workspace-path") {
        await openWorkspacePath(transition.path);
      }
    },
    [
      activeDocument,
      closeAllDocumentsForce,
      closeWorkspace,
      openFolderFromDialog,
      openWorkspacePath,
      persistSession,
      state.documents,
    ],
  );

  const requestWorkspaceTransition = useCallback(
    (transition: PendingAppTransition) => {
      if (!hasDirtyDocuments) {
        void executeWorkspaceTransition(transition);
        return;
      }

      if (state.options.autoSave) {
        void flushAutoSave().then((allClean) => {
          if (allClean) {
            void executeWorkspaceTransition(transition);
          } else {
            setPendingTransition(transition);
          }
        });
        return;
      }

      setPendingTransition(transition);
    },
    [
      executeWorkspaceTransition,
      flushAutoSave,
      hasDirtyDocuments,
      state.options.autoSave,
    ],
  );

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

  const paletteCommands = useMemo<QuickPaletteCommand[]>(() => {
    const base: QuickPaletteCommand[] = [
      {
        id: "file.new",
        category: "File",
        label: "New Untitled File",
        shortcut: "Ctrl+N",
        run: () => createUntitled(),
      },
      {
        id: "file.open",
        category: "File",
        label: "Open File...",
        shortcut: "Ctrl+O",
        run: () => {
          void openFromDialog();
        },
      },
      {
        id: "file.openFolder",
        category: "File",
        label: "Open Workspace Folder...",
        run: () => requestWorkspaceTransition({ kind: "open-folder-dialog" }),
      },
      {
        id: "file.save",
        category: "File",
        label: "Save",
        shortcut: "Ctrl+S",
        run: () => {
          void saveActiveDocument();
        },
      },
      {
        id: "file.saveAll",
        category: "File",
        label: "Save All",
        run: () => {
          void saveAllDirtyDocuments();
        },
      },
      {
        id: "file.reopenClosed",
        category: "File",
        label: "Reopen Closed Editor",
        shortcut: "Ctrl+Shift+T",
        run: () => {
          void reopenLastClosedDocument();
        },
      },
      {
        id: "view.explorer",
        category: "View",
        label: "Show Explorer",
        shortcut: "Ctrl+Shift+E",
        run: () => selectActivityPanel("explorer"),
      },
      {
        id: "view.search",
        category: "View",
        label: "Show Workspace Search",
        shortcut: "Ctrl+Shift+F",
        run: () => selectActivityPanel("search"),
      },
      {
        id: "view.git",
        category: "View",
        label: "Show Source Control",
        shortcut: "Ctrl+Shift+G",
        run: () => selectActivityPanel("git"),
      },
      {
        id: "view.debug",
        category: "View",
        label: "Show Run & Debug",
        shortcut: "Ctrl+Shift+D",
        run: () => selectActivityPanel("debug"),
      },
      {
        id: "view.extensions",
        category: "View",
        label: "Show Extensions",
        shortcut: "Ctrl+Shift+X",
        run: () => selectActivityPanel("extensions"),
      },
      {
        id: "view.settings",
        category: "View",
        label: "Open Settings",
        shortcut: "Ctrl+,",
        run: () => selectActivityPanel("settings"),
      },
      {
        id: "view.terminal",
        category: "View",
        label: "Toggle Terminal",
        shortcut: "Ctrl+`",
        run: () => togglePanelTab("terminal"),
      },
      {
        id: "view.newTerminal",
        category: "Terminal",
        label: "Create New Terminal",
        shortcut: "Ctrl+Shift+`",
        run: () => {
          openPanelTab("terminal");
          void terminal.createSession();
        },
      },
      {
        id: "view.problems",
        category: "View",
        label: "Show Problems",
        shortcut: "Ctrl+Shift+M",
        run: () => openPanelTab("problems"),
      },
      {
        id: "view.debugConsole",
        category: "View",
        label: "Show Debug Console",
        run: () => openPanelTab("debug-console"),
      },
      {
        id: "view.output",
        category: "View",
        label: "Show Output",
        run: () => openPanelTab("output"),
      },
      {
        id: "view.agent",
        category: "SUTRA Agent",
        label: "Toggle SUTRA Agent",
        shortcut: "Ctrl+Shift+A",
        run: toggleAgentWorkspace,
      },
      {
        id: "view.toggleSidebar",
        category: "View",
        label: "Toggle Primary Side Bar",
        shortcut: "Ctrl+B",
        run: toggleSidebar,
      },
      {
        id: "view.toggleTheme",
        category: "Preferences",
        label: "Toggle Light / Dark Theme",
        run: toggleTheme,
      },
      {
        id: "view.wordWrap",
        category: "View",
        label: "Toggle Word Wrap",
        shortcut: "Alt+Z",
        run: () => updateOptions({ wordWrap: !state.options.wordWrap }),
      },
      {
        id: "view.zoomIn",
        category: "View",
        label: "Zoom In Editor",
        shortcut: "Ctrl+=",
        run: () => zoomFont("in"),
      },
      {
        id: "view.zoomOut",
        category: "View",
        label: "Zoom Out Editor",
        shortcut: "Ctrl+-",
        run: () => zoomFont("out"),
      },
      {
        id: "view.zoomReset",
        category: "View",
        label: "Reset Editor Zoom",
        shortcut: "Ctrl+0",
        run: () => zoomFont("reset"),
      },
      {
        id: "editor.gotoLine",
        category: "Go",
        label: "Go to Line/Column...",
        shortcut: "Ctrl+G",
        run: () => setPaletteMode("line"),
      },
      {
        id: "editor.quickOpen",
        category: "Go",
        label: "Go to File...",
        shortcut: "Ctrl+P",
        run: () => setPaletteMode("files"),
      },
      {
        id: "editor.toggleComment",
        category: "Edit",
        label: "Toggle Line Comment",
        shortcut: "Ctrl+/",
        run: () => editorRef.current?.toggleComment(),
      },
      {
        id: "editor.toggleBlockComment",
        category: "Edit",
        label: "Toggle Block Comment",
        shortcut: "Shift+Alt+A",
        run: () => editorRef.current?.toggleBlockComment(),
      },
      {
        id: "editor.duplicateLine",
        category: "Edit",
        label: "Copy Line Down",
        shortcut: "Shift+Alt+Down",
        run: () => editorRef.current?.duplicateLineDown(),
      },
      {
        id: "editor.deleteLine",
        category: "Edit",
        label: "Delete Line",
        shortcut: "Ctrl+Shift+K",
        run: () => editorRef.current?.deleteLine(),
      },
      {
        id: "editor.addNextMatch",
        category: "Selection",
        label: "Add Selection To Next Find Match",
        shortcut: "Ctrl+D",
        run: () => editorRef.current?.selectNextMatch(),
      },
      {
        id: "editor.selectAllMatches",
        category: "Selection",
        label: "Select All Occurrences of Find Match",
        shortcut: "Ctrl+Shift+L",
        run: () => editorRef.current?.selectAllMatches(),
      },
      {
        id: "editor.foldAll",
        category: "View",
        label: "Fold All",
        run: () => editorRef.current?.foldAll(),
      },
      {
        id: "editor.unfoldAll",
        category: "View",
        label: "Unfold All",
        run: () => editorRef.current?.unfoldAll(),
      },
      {
        id: "debug.startOrContinue",
        category: "Debug",
        label: debug.status === "paused" ? "Continue" : "Start Debugging",
        shortcut: "F5",
        run: () => {
          if (debug.status === "paused") {
            void debug.continueRun();
          } else if (!debug.isSessionActive) {
            void debug.startDebugging();
          }
        },
      },
      {
        id: "debug.stop",
        category: "Debug",
        label: "Stop Debugging",
        shortcut: "Shift+F5",
        run: () => {
          if (debug.isSessionActive) {
            void debug.stopDebugging();
          }
        },
      },
    ];

    for (const extCmd of extensions.commands) {
      base.push({
        id: `ext.${extCmd.commandId}`,
        category: "Extension",
        label: extCmd.title,
        run: () => {
          void extensions.runCommand(extCmd.commandId);
        },
      });
    }
    return base;
  }, [
    createUntitled,
    debug,
    extensions,
    openFromDialog,
    openPanelTab,
    reopenLastClosedDocument,
    requestWorkspaceTransition,
    saveActiveDocument,
    saveAllDirtyDocuments,
    selectActivityPanel,
    state.options.wordWrap,
    terminal,
    toggleAgentWorkspace,
    togglePanelTab,
    toggleSidebar,
    toggleTheme,
    updateOptions,
    zoomFont,
  ]);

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
      onSaveAll: () => {
        void saveAllDirtyDocuments();
      },
      onCloseTab: () => {
        if (activeDocument) {
          requestCloseDocument(activeDocument.id);
        }
      },
      onReopenClosedTab: () => {
        void reopenLastClosedDocument();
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
      onSelectTabIndex: (idx: number) => {
        activateDocumentByIndex(idx);
      },
      onToggleSidebar: () => {
        toggleSidebar();
      },
      onToggleTerminal: () => {
        togglePanelTab("terminal");
      },
      onNewTerminal: () => {
        openPanelTab("terminal");
        void terminal.createSession();
      },
      onToggleDebug: () => {
        selectActivityPanel("debug");
      },
      onToggleAgent: toggleAgentWorkspace,
      onQuickOpen: () => {
        setPaletteMode("files");
      },
      onCommandPalette: () => {
        setPaletteMode("commands");
      },
      onGoToLine: () => {
        setPaletteMode("line");
      },
      onOpenWorkspaceSearch: () => {
        selectActivityPanel("search");
      },
      onOpenExplorer: () => {
        selectActivityPanel("explorer");
      },
      onOpenSourceControl: () => {
        selectActivityPanel("git");
      },
      onOpenExtensions: () => {
        selectActivityPanel("extensions");
      },
      onOpenProblems: () => {
        openPanelTab("problems");
      },
      onOpenSettings: () => {
        selectActivityPanel("settings");
      },
      onToggleWordWrap: () => {
        updateOptions({ wordWrap: !state.options.wordWrap });
      },
      onZoomIn: () => zoomFont("in"),
      onZoomOut: () => zoomFont("out"),
      onZoomReset: () => zoomFont("reset"),
      onDebugContinueOrStart: () => {
        if (debug.status === "paused") {
          void debug.continueRun();
        } else if (!debug.isSessionActive) {
          void debug.startDebugging();
        }
      },
      onDebugStop: () => {
        if (debug.isSessionActive) {
          void debug.stopDebugging();
        }
      },
      onDebugStepOver: () => {
        if (debug.status === "paused") {
          void debug.stepOver();
        }
      },
      onDebugStepIn: () => {
        if (debug.status === "paused") {
          void debug.stepIn();
        }
      },
      onDebugStepOut: () => {
        if (debug.status === "paused") {
          void debug.stepOut();
        }
      },
    }),
    [
      activateDocumentByIndex,
      activeDocument,
      createUntitled,
      cycleActiveDocument,
      debug,
      openFromDialog,
      openPanelTab,
      reopenLastClosedDocument,
      requestCloseDocument,
      saveActiveDocument,
      saveActiveDocumentAs,
      saveAllDirtyDocuments,
      selectActivityPanel,
      state.options.wordWrap,
      terminal,
      toggleAgentWorkspace,
      togglePanelTab,
      toggleSidebar,
      updateOptions,
      zoomFont,
    ],
  );

  useEditorShortcuts(shortcutHandlers);

  const openDocumentIds = useMemo(
    () => state.documents.map((doc) => doc.id),
    [state.documents],
  );

  const dirtyList = useMemo(
    () => state.documents.filter((doc) => doc.isDirty),
    [state.documents],
  );

  const activeModalPrompt = pendingClose
    ? pendingClose
    : pendingTransition
      ? {
          kind: "all" as const,
          dirtyDocuments: dirtyList,
        }
      : null;

  const handleResolveModal = async (choice: "save" | "discard" | "cancel") => {
    if (pendingClose) {
      await resolvePendingClose(choice);
      return;
    }

    if (!pendingTransition) return;
    if (choice === "cancel") {
      setPendingTransition(null);
      return;
    }

    if (choice === "save") {
      const ok = await saveAllDirtyDocuments();
      if (!ok) return;
    }

    const nextTransition = pendingTransition;
    setPendingTransition(null);
    await executeWorkspaceTransition(nextTransition);
  };

  return (
    <ShellLayout
      header={
        <EditorToolbar
          activeDocument={activeDocument}
          options={state.options}
          theme={theme}
          sidebarVisible={sidebarVisible}
          onToggleSidebar={toggleSidebar}
          panelVisible={panelLayout.isOpen}
          onTogglePanel={() => togglePanelTab("terminal")}
          onNewFile={() => createUntitled()}
          onOpenFile={() => {
            void openFromDialog();
          }}
          onOpenFolder={() =>
            requestWorkspaceTransition({ kind: "open-folder-dialog" })
          }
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
      activityBar={
        <ActivityBar
          activePanel={activePanel}
          sidebarVisible={sidebarVisible}
          gitChangeCount={git.status?.changes.length ?? 0}
          gitConflictedCount={gitConflictedCount}
          debugActive={debug.isSessionActive}
          debugBreakpointCount={debug.allBreakpoints.length}
          agentOpen={agentOpen}
          agentPendingApprovalCount={agent.pendingApproval ? 1 : 0}
          onSelectPanel={selectActivityPanel}
          onToggleAgent={toggleAgentWorkspace}
        />
      }
      sidebar={
        <ExplorerSidebar
          activePanel={activePanel}
          sidebarVisible={sidebarVisible}
          sidebarWidth={sidebarWidth}
          workspace={workspace}
          entriesByDir={entriesByDir}
          expandedFolders={expandedFolders}
          pinnedFolders={pinnedFolders}
          activeExplorerView={activeExplorerView}
          loadingFolders={loadingFolders}
          showHiddenFiles={showHiddenFiles}
          selectedPath={selectedPath}
          activeFilePath={activeDocument?.path ?? null}
          theme={theme}
          editorOptions={state.options}
          onResizeWidth={updateSidebarWidth}
          onOpenFolder={() =>
            requestWorkspaceTransition({ kind: "open-folder-dialog" })
          }
          onCloseWorkspace={() =>
            requestWorkspaceTransition({ kind: "close-workspace" })
          }
          onSelectEntry={(entry) => setSelectedPath(entry.path)}
          onToggleFolder={(dir) => {
            void toggleFolder(dir);
          }}
          onExpandFolder={expandFolder}
          onPinFolder={(folderPath) => {
            void pinFolder(folderPath);
          }}
          onUnpinFolder={unpinFolder}
          onSelectExplorerView={(viewPath) => {
            void selectExplorerView(viewPath);
          }}
          onCollapseAll={collapseAllFolders}
          onRefresh={() => {
            void refreshExplorer();
          }}
          onToggleHidden={() => {
            void toggleShowHiddenFiles();
          }}
          onOpenPreview={(entry) => {
            git.setActiveSurface(null);
            void openFromPath(entry.path, { isPreview: true });
          }}
          onOpenPermanent={(entry) => {
            git.setActiveSurface(null);
            void openFromPath(entry.path, { isPreview: false });
          }}
          onCreateFile={createFile}
          onCreateFolder={createFolder}
          onRenameEntry={renameEntry}
          onDeleteEntry={deleteEntryToTrash}
          onRevealEntry={(path) => {
            void revealEntry(path);
          }}
          onNotify={(tone, message) => {
            if (tone === "error") showError(message, message);
            else showInfo(message);
          }}
          onToggleTheme={toggleTheme}
          onUpdateEditorOptions={updateOptions}
          lspServers={lsp.servers}
          lspStatusById={lsp.statusByServerId}
          onUpdateLspConfig={(serverId, cfg) => {
            void lsp.updateServerConfig(serverId, cfg);
          }}
          onRestartLspServer={(languageId, serverId) => {
            void lsp.restartServer(languageId, serverId);
          }}
          onOpenAgentWorkspace={() => setAgentOpen(true)}
          searchSlot={
            <WorkspaceSearchSidebar
              workspaceRoot={workspace?.rootPath ?? null}
              onJumpToLocation={(p, ln, col) => {
                void jumpToFileLocation(p, ln, col);
              }}
              onReloadModifiedFile={(fp) => {
                const match = state.documents.find(
                  (d) => d.path && normalizePathKey(d.path) === normalizePathKey(fp),
                );
                if (match && !match.isDirty) {
                  void reloadDocumentFromDisk(match.id);
                }
              }}
              onNotify={(tone, message) => {
                if (tone === "error") showError(message, message);
                else showInfo(message);
              }}
            />
          }
          debugSlot={
            <DebugSidebar
              debug={debug}
              workspaceRoot={workspace?.rootPath ?? null}
              onJumpToLocation={(p, ln, col = 1) => {
                void jumpToFileLocation(p, ln, col);
              }}
            />
          }
          extensionsSlot={
            <ExtensionsSidebar
              extensions={extensions.extensions}
              commands={extensions.commands}
              panels={extensions.panels}
              runtimeStates={extensions.runtimeStates}
              onRefresh={() => {
                void extensions.refreshAndReconcile();
              }}
              onInstallFromFolder={() => {
                void extensions.installFromFolder();
              }}
              onToggleEnabled={(id, enabled) => {
                void extensions.toggleEnabled(id, enabled);
              }}
              onTogglePermission={(id, cap, granted) => {
                void extensions.togglePermission(id, cap, granted);
              }}
              onUninstall={(id) => {
                void extensions.removeExtension(id);
              }}
              onRunCommand={(cmdId) => {
                void extensions.runCommand(cmdId);
              }}
            />
          }
          onViewFileHistory={
            git.status?.isRepository
              ? (relPath) => {
                  void git.openHistory(relPath);
                }
              : undefined
          }
          sourceControlSlot={
            <SourceControlSidebar
              workspace={workspace}
              status={git.status}
              branches={git.branches}
              recentCommits={git.recentCommits}
              isHistoryOpen={git.activeSurface?.kind === "history"}
              isLoading={git.isLoadingStatus}
              commitMessage={git.commitMessage}
              isCommitting={git.isCommitting}
              onChangeCommitMessage={git.setCommitMessage}
              onCommit={git.commit}
              onRefresh={() => {
                void git.refreshStatus();
              }}
              onInitRepository={() => {
                void git.initializeRepository();
              }}
              onStageFile={(p) => {
                void git.stageFile(p);
              }}
              onUnstageFile={(p) => {
                void git.unstageFile(p);
              }}
              onStageAll={() => {
                void git.stageAll();
              }}
              onUnstageAll={() => {
                void git.unstageAll();
              }}
              onDiscardFile={(p, untracked) => {
                void git.discardFile(p, untracked);
              }}
              onOpenDiff={(p, scope) => {
                void git.openDiff(p, scope);
              }}
              onOpenConflict={(p) => {
                void git.openConflictEditor(p);
              }}
              onOpenHistory={(filterPath, preferredHash) => {
                void git.openHistory(filterPath, preferredHash);
              }}
              onCreateBranch={git.createBranch}
              onSwitchBranch={git.switchBranch}
              onDeleteBranch={(name, force) => {
                void git.deleteBranch(name, force);
              }}
              onMergeBranch={(name) => {
                void git.mergeBranch(name);
              }}
              onAbortMerge={() => {
                void git.abortActiveMerge();
              }}
              onFetch={() => {
                void git.fetchRemote();
              }}
              onPull={() => {
                void git.pullRemote();
              }}
              onPush={() => {
                void git.pushRemote();
              }}
              onClone={(url, parent, folder) => {
                void git.cloneRepo(url, parent, folder);
              }}
            />
          }
        />
      }
      panelPlacement={panelLayout.placement}
      panel={
        <DockPanel
          layout={panelLayout}
          terminalCount={terminal.sessions.length}
          outputCount={outputEntries.length}
          problemsCount={lsp.allProblems.length}
          onSelectTab={openPanelTab}
          onSetPlacement={setPanelPlacement}
          onResize={setPanelSizePx}
          onClose={closePanel}
        >
          <TerminalPanel
            isVisible={panelLayout.activeTab === "terminal"}
            theme={theme}
            shells={terminal.shells}
            preferredShellId={terminal.preferredShellId}
            sessions={terminal.sessions}
            activeSessionId={terminal.activeSessionId}
            onSelectSession={terminal.setActiveSessionId}
            onCreateSession={(shellId) => {
              void terminal.createSession(shellId);
            }}
            onSetPreferredShell={terminal.setPreferredShell}
            onRenameSession={(id, name) => {
              void terminal.renameSession(id, name);
            }}
            onCloseSession={(id) => {
              void terminal.closeSession(id);
            }}
            onRestartSession={(id) => {
              void terminal.restartSession(id);
            }}
            onClearSession={terminal.clearTerminal}
            onInput={terminal.sendInput}
            onResize={terminal.resize}
            registerViewport={terminal.registerViewport}
          />
          <OutputPanel
            isVisible={panelLayout.activeTab === "output"}
            entries={outputEntries}
            onClear={clearOutput}
          />
          <ProblemsPanel
            isVisible={panelLayout.activeTab === "problems"}
            problems={lsp.allProblems}
            onSelectProblem={(p, ln, col) => {
              void jumpToFileLocation(p, ln, col);
            }}
          />
          <DebugConsolePanel
            isVisible={panelLayout.activeTab === "debug-console"}
            status={debug.status}
            entries={debug.consoleEntries}
            onEvaluate={(expr) => {
              void debug.evaluateInConsole(expr);
            }}
            onClear={debug.clearConsole}
            onContinue={() => {
              void debug.continueRun();
            }}
            onStepOver={() => {
              void debug.stepOver();
            }}
            onStepIn={() => {
              void debug.stepIn();
            }}
            onStepOut={() => {
              void debug.stepOut();
            }}
            onStop={() => {
              void debug.stopDebugging();
            }}
          />
        </DockPanel>
      }
      footer={
        <EditorStatusBar
          activeDocument={activeDocument}
          options={state.options}
          appInfo={appInfo}
          gitBranch={
            git.status?.isRepository ? git.status.currentBranch : null
          }
          gitAhead={git.status?.ahead ?? 0}
          gitBehind={git.status?.behind ?? 0}
          gitOperation={git.activeOperation}
          lspStatus={lsp.activeServerStatus}
          problemsCount={lsp.allProblems.length}
          onOpenSourceControl={() => selectActivityPanel("git")}
          onCancelGitOperation={() => {
            void git.cancelActiveOperation();
          }}
          onInspectOutput={() => openPanelTab("output")}
          onOpenProblems={() => openPanelTab("problems")}
          onInspectLsp={() => selectActivityPanel("settings")}
          onToggleAutoSave={() =>
            updateOptions({ autoSave: !state.options.autoSave })
          }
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

      <div className="sutra-editor-and-agent-row">
        <div
          className="sutra-editor-primary-column"
          style={{
            display: agentOpen && agentExpanded ? "none" : "flex",
          }}
        >
          {state.documents.length > 0 && activeDocument ? (
            <EditorTabs
              documents={state.documents}
              activeDocumentId={state.activeDocumentId}
              onSelectTab={(id) => {
                git.setActiveSurface(null);
                activateDocument(id);
              }}
              onPromoteTab={promotePreviewDocument}
              onCloseTab={requestCloseDocument}
              onCloseOthers={requestCloseOthers}
              onCloseSaved={closeSavedDocuments}
              onCloseAll={requestCloseAll}
              onNewFile={() => {
                git.setActiveSurface(null);
                createUntitled();
              }}
            />
          ) : null}

          {git.activeSurface?.kind === "diff" && git.activeDiff ? (
            <GitDiffView
              diff={git.activeDiff}
              mode={git.diffMode}
              theme={theme}
              onChangeMode={git.setDiffMode}
              onChangeScope={(scope) => {
                if (git.activeDiff) {
                  void git.openDiff(git.activeDiff.filePath, scope);
                }
              }}
              onApplyHunk={(patch, reverse) => {
                void git.applyHunk(patch, reverse);
              }}
              onBackToHistory={
                git.activeDiff.scope === "commit"
                  ? () => {
                      void git.openHistory(
                        null,
                        git.selectedCommitDetails?.hash ?? null,
                      );
                    }
                  : undefined
              }
              onClose={() => git.setActiveSurface(null)}
            />
          ) : git.activeSurface?.kind === "merge" && git.activeConflict ? (
            <GitMergeView
              conflict={git.activeConflict}
              theme={theme}
              onSaveResolution={git.saveConflictResolution}
              onClose={() => git.setActiveSurface(null)}
            />
          ) : git.activeSurface?.kind === "history" ? (
            <GitHistoryView
              historyPage={git.historyPage}
              selectedDetails={git.selectedCommitDetails}
              filterFilePath={git.activeSurface.filterFilePath ?? null}
              isLoading={git.isLoadingHistory}
              onSelectCommit={(hash) => {
                void git.selectCommit(hash);
              }}
              onLoadMore={() => {
                void git.loadHistory(
                  false,
                  git.activeSurface?.kind === "history"
                    ? git.activeSurface.filterFilePath
                    : null,
                );
              }}
              onRefresh={() => {
                void git.openHistory(
                  git.activeSurface?.kind === "history"
                    ? git.activeSurface.filterFilePath
                    : null,
                  git.selectedCommitDetails?.hash ?? null,
                );
              }}
              onClearFilter={() => {
                void git.openHistory(null);
              }}
              onOpenCommitFileDiff={(commitHash, filePath) => {
                void git.openDiff(filePath, "commit", commitHash);
              }}
              onClose={() => git.setActiveSurface(null)}
            />
          ) : state.documents.length > 0 && activeDocument ? (
            <>
              <ExternalChangeBanner
                document={activeDocument}
                onReloadFromDisk={(id) => {
                  void reloadDocumentFromDisk(id);
                }}
                onKeepMyChanges={dismissExternalStatus}
                onSaveAs={() => {
                  void saveActiveDocumentAs();
                }}
              />
              {activeDocument.documentKind === "notebook" ? (
                <Suspense
                  fallback={
                    <div className="sutra-nb-loading">
                      Loading Jupyter Notebook...
                    </div>
                  }
                >
                  <LazyNotebookEditor
                    document={activeDocument}
                    workspaceRoot={workspace?.rootPath ?? null}
                    theme={theme}
                    onContentChange={updateContent}
                    onNotify={handleNotebookNotify}
                  />
                </Suspense>
              ) : (
                <Editor
                  ref={editorRef}
                  document={activeDocument}
                  openDocumentIds={openDocumentIds}
                  theme={theme}
                  options={state.options}
                  lspBridge={lspEditorBridge}
                  lspDiagnostics={lsp.activeDocDiagnostics}
                  lspSemanticTokens={lsp.activeDocSemanticTokens}
                  debugBridge={debugEditorBridge}
                  debugBreakpoints={activeDocBreakpoints}
                  debugActiveLine={activeDocDebugLine}
                  onContentChange={updateContent}
                  onCursorChange={updateCursor}
                  onScrollChange={updateScroll}
                />
              )}
            </>
          ) : (
            <EditorEmptyState
              appInfo={appInfo}
              backendError={backendError}
              workspace={workspace}
              recentWorkspaces={recentWorkspaces}
              missingWorkspacePath={missingWorkspacePath}
              onNewFile={() => createUntitled()}
              onOpenFile={() => {
                void openFromDialog();
              }}
              onOpenFolder={() =>
                requestWorkspaceTransition({ kind: "open-folder-dialog" })
              }
              onOpenRecentWorkspace={(path) =>
                requestWorkspaceTransition({ kind: "open-workspace-path", path })
              }
              onRemoveRecentWorkspace={(path) => {
                void removeRecentWorkspace(path);
              }}
            />
          )}
        </div>

        {agentOpen ? (
          <AgentWorkspace
            agent={agent}
            workspaceRoot={workspace?.rootPath ?? null}
            activeFilePath={activeDocument?.path ?? null}
            selectedText={null}
            theme={theme}
            expanded={agentExpanded}
            onToggleExpanded={() => setAgentExpanded((prev) => !prev)}
            onClose={() => {
              setAgentOpen(false);
              setAgentExpanded(false);
            }}
            onOpenFile={(fp) => {
              void openFromPath(fp, { isPreview: false });
            }}
            onUndoEditor={() => {
              editorRef.current?.undo();
            }}
          />
        ) : null}
      </div>

      <UnsavedChangesDialog
        prompt={activeModalPrompt}
        onResolve={(choice) => {
          void handleResolveModal(choice);
        }}
      />
      <LspPickerModal
        state={lsp.pickerState}
        onDismiss={() => lsp.setPickerState(null)}
        onJumpToLocation={(p, ln, col) => {
          void jumpToFileLocation(p, ln, col);
        }}
        onQueryWorkspaceSymbols={(q) => {
          void lsp.queryWorkspaceSymbols(q);
        }}
        onPerformRename={(docRef, pos, newName) => {
          void lsp.performRename(docRef, pos, newName);
        }}
        onApplyCodeAction={(docRef, action) => {
          void lsp.applyCodeAction(docRef, action);
        }}
      />
      <QuickPaletteModal
        mode={paletteMode}
        workspaceRoot={workspace?.rootPath ?? null}
        openDocuments={state.documents.map((d) => ({
          id: d.id,
          name: d.name,
          path: d.path,
        }))}
        activeLineCount={
          activeDocument ? activeDocument.content.split("\n").length : 1
        }
        commands={paletteCommands}
        onClose={() => setPaletteMode(null)}
        onOpenFile={(fp) => {
          git.setActiveSurface(null);
          void openFromPath(fp, { isPreview: false });
        }}
        onSelectOpenDoc={(id) => {
          git.setActiveSurface(null);
          activateDocument(id);
        }}
        onJumpToLine={(line, col) => {
          editorRef.current?.jumpToPosition(line, col);
        }}
      />
    </ShellLayout>
  );
}

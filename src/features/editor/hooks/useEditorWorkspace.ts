import { useCallback, useEffect, useMemo, useReducer, useRef, useState } from "react";
import {
  editorReducer,
  extractBasename,
  getActiveDocument,
  initialEditorState,
  normalizePathKey,
} from "@/features/editor/state/editorReducer";
import type {
  CursorPosition,
  EditorDocument,
  EditorOptions,
  OpenDocumentInput,
} from "@/features/editor/types/editor";
import {
  openFileDialog,
  readFileFromPath,
  saveFileAsDialog,
  saveFileToPath,
} from "@/services/files/fileService";
import type { LineEnding } from "@/services/files/fileTypes";

export type PendingCloseKind = "single" | "others" | "all";

export interface PendingClosePrompt {
  kind: PendingCloseKind;
  targetId?: string;
  dirtyDocuments: EditorDocument[];
}

export interface EditorNotice {
  tone: "error" | "info";
  message: string;
}

const AUTO_SAVE_DELAY_MS = 1000;

export function isAutoSaveEligible(doc: EditorDocument): boolean {
  return (
    doc.isDirty &&
    doc.path !== null &&
    !doc.isUntitled &&
    !doc.isReadOnly &&
    doc.externalStatus === "ok"
  );
}

export function useEditorWorkspace() {
  const [state, dispatch] = useReducer(editorReducer, initialEditorState);
  const [pendingClose, setPendingClose] = useState<PendingClosePrompt | null>(
    null,
  );
  const [notice, setNotice] = useState<EditorNotice | null>(null);
  const stateRef = useRef(state);
  stateRef.current = state;
  const inFlightSavesRef = useRef<Map<string, Promise<boolean>>>(new Map());
  const autoSaveTimerRef = useRef<number | null>(null);
  const queuedAutoSaveSnapshotRef = useRef<string>("");
  const prevActiveDocIdRef = useRef<string | null>(state.activeDocumentId);

  const activeDocument = useMemo(() => getActiveDocument(state), [state]);
  const hasDirtyDocuments = useMemo(
    () => state.documents.some((doc) => doc.isDirty),
    [state.documents],
  );

  const clearNotice = useCallback(() => setNotice(null), []);

  const showError = useCallback((err: unknown, fallback: string) => {
    const message =
      err instanceof Error
        ? err.message
        : typeof err === "string"
          ? err
          : fallback;
    setNotice({ tone: "error", message });
  }, []);

  const showInfo = useCallback((message: string) => {
    setNotice({ tone: "info", message });
  }, []);

  const createUntitled = useCallback(
    (initialContent?: string, language?: string) => {
      setNotice(null);
      dispatch({
        type: "CREATE_UNTITLED",
        payload: { content: initialContent, language },
      });
    },
    [],
  );

  const openDocument = useCallback((input: OpenDocumentInput) => {
    setNotice(null);
    dispatch({ type: "OPEN_DOCUMENT", payload: input });
  }, []);

  const openFromDialog = useCallback(async () => {
    try {
      const result = await openFileDialog();
      if (!result) return;
      setNotice(null);
      dispatch({
        type: "OPEN_DOCUMENT",
        payload: {
          path: result.path,
          name: result.name,
          content: result.content,
          encoding: result.encoding,
          lineEnding: result.lineEnding,
          isUntitled: false,
          isPreview: false,
        },
      });
    } catch (err) {
      showError(err, "Failed to open file.");
    }
  }, [showError]);

  const openFromPath = useCallback(
    async (path: string, options?: { isPreview?: boolean }) => {
      try {
        const result = await readFileFromPath(path);
        setNotice(null);
        dispatch({
          type: "OPEN_DOCUMENT",
          payload: {
            path: result.path,
            name: result.name,
            content: result.content,
            encoding: result.encoding,
            lineEnding: result.lineEnding,
            isUntitled: false,
            isPreview: options?.isPreview ?? false,
          },
        });
      } catch (err) {
        showError(err, `Failed to read '${path}'.`);
      }
    },
    [showError],
  );

  const promotePreviewDocument = useCallback((id: string) => {
    dispatch({ type: "PROMOTE_PREVIEW_DOCUMENT", payload: { id } });
  }, []);

  const saveDocumentAsById = useCallback(
    async (id: string): Promise<boolean> => {
      const target = stateRef.current.documents.find((doc) => doc.id === id);
      if (!target) return false;

      try {
        const result = await saveFileAsDialog(
          target.path ?? target.name,
          target.content,
          target.lineEnding,
        );
        if (!result) return false;

        setNotice(null);
        dispatch({
          type: "MARK_SAVED",
          payload: {
            id: target.id,
            path: result.path,
            name: result.name,
            savedContent: target.content,
            lineEnding: result.lineEnding,
          },
        });
        return true;
      } catch (err) {
        showError(err, `Failed to save '${target.name}'.`);
        return false;
      }
    },
    [showError],
  );

  const saveDocumentById = useCallback(
    async (id: string): Promise<boolean> => {
      const existingSave = inFlightSavesRef.current.get(id);
      if (existingSave) {
        await existingSave;
        const latest = stateRef.current.documents.find((doc) => doc.id === id);
        if (!latest || !latest.isDirty) {
          return true;
        }
      }

      const target = stateRef.current.documents.find((doc) => doc.id === id);
      if (!target) return false;

      if (
        !target.path ||
        target.isUntitled ||
        target.externalStatus === "deleted"
      ) {
        return saveDocumentAsById(target.id);
      }

      const contentSnapshot = target.content;
      const pathSnapshot = target.path;
      const lineEndingSnapshot = target.lineEnding;

      const savePromise = (async (): Promise<boolean> => {
        try {
          const result = await saveFileToPath(
            pathSnapshot,
            contentSnapshot,
            lineEndingSnapshot,
          );
          setNotice(null);
          dispatch({
            type: "MARK_SAVED",
            payload: {
              id: target.id,
              path: result.path,
              name: result.name,
              savedContent: contentSnapshot,
              lineEnding: result.lineEnding,
            },
          });
          return true;
        } catch (err) {
          showError(err, `Failed to save '${target.name}'.`);
          return false;
        }
      })();

      inFlightSavesRef.current.set(id, savePromise);
      try {
        return await savePromise;
      } finally {
        if (inFlightSavesRef.current.get(id) === savePromise) {
          inFlightSavesRef.current.delete(id);
        }
      }
    },
    [saveDocumentAsById, showError],
  );

  const flushAutoSave = useCallback(async (): Promise<boolean> => {
    if (autoSaveTimerRef.current !== null) {
      window.clearTimeout(autoSaveTimerRef.current);
      autoSaveTimerRef.current = null;
      queuedAutoSaveSnapshotRef.current = "";
    }

    if (stateRef.current.options.autoSave) {
      const eligible = stateRef.current.documents.filter(isAutoSaveEligible);
      if (eligible.length > 0) {
        await Promise.all(eligible.map((doc) => saveDocumentById(doc.id)));
      }
    }

    return !stateRef.current.documents.some((doc) => doc.isDirty);
  }, [saveDocumentById]);

  // Debounced auto-save after edits for backed, writable documents without external conflicts.
  useEffect(() => {
    if (!state.options.autoSave) {
      if (autoSaveTimerRef.current !== null) {
        window.clearTimeout(autoSaveTimerRef.current);
        autoSaveTimerRef.current = null;
      }
      queuedAutoSaveSnapshotRef.current = "";
      return;
    }

    const eligible = state.documents.filter(isAutoSaveEligible);
    if (eligible.length === 0) {
      if (autoSaveTimerRef.current !== null) {
        window.clearTimeout(autoSaveTimerRef.current);
        autoSaveTimerRef.current = null;
      }
      queuedAutoSaveSnapshotRef.current = "";
      return;
    }

    const nextSnapshot = eligible
      .map((doc) => `${doc.id}:${doc.lineEnding}:${doc.content}`)
      .join("\u0000");

    // Ignore cursor/scroll-only document updates so active typing timer isn't reset spuriously.
    if (nextSnapshot === queuedAutoSaveSnapshotRef.current) {
      return;
    }

    queuedAutoSaveSnapshotRef.current = nextSnapshot;
    if (autoSaveTimerRef.current !== null) {
      window.clearTimeout(autoSaveTimerRef.current);
    }

    autoSaveTimerRef.current = window.setTimeout(() => {
      autoSaveTimerRef.current = null;
      queuedAutoSaveSnapshotRef.current = "";
      if (!stateRef.current.options.autoSave) return;
      const toSave = stateRef.current.documents.filter(isAutoSaveEligible);
      for (const doc of toSave) {
        void saveDocumentById(doc.id);
      }
    }, AUTO_SAVE_DELAY_MS);
  }, [state.documents, state.options.autoSave, saveDocumentById]);

  // Flush pending auto-save immediately when switching tabs.
  useEffect(() => {
    const prevId = prevActiveDocIdRef.current;
    prevActiveDocIdRef.current = state.activeDocumentId;
    if (
      !state.options.autoSave ||
      !prevId ||
      prevId === state.activeDocumentId
    ) {
      return;
    }
    const prevDoc = stateRef.current.documents.find((doc) => doc.id === prevId);
    if (prevDoc && isAutoSaveEligible(prevDoc)) {
      void saveDocumentById(prevDoc.id);
    }
  }, [state.activeDocumentId, state.options.autoSave, saveDocumentById]);

  // Flush pending auto-save on window blur or hide, and clear timer on unmount.
  useEffect(() => {
    const handleFocusChange = () => {
      if (stateRef.current.options.autoSave) {
        void flushAutoSave();
      }
    };
    const handleVisibilityChange = () => {
      if (document.visibilityState === "hidden") {
        handleFocusChange();
      }
    };

    window.addEventListener("blur", handleFocusChange);
    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => {
      window.removeEventListener("blur", handleFocusChange);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
      if (autoSaveTimerRef.current !== null) {
        window.clearTimeout(autoSaveTimerRef.current);
        autoSaveTimerRef.current = null;
      }
    };
  }, [flushAutoSave]);

  const saveActiveDocument = useCallback(async (): Promise<boolean> => {
    const active = getActiveDocument(stateRef.current);
    if (!active) return false;
    return saveDocumentById(active.id);
  }, [saveDocumentById]);

  const saveActiveDocumentAs = useCallback(async (): Promise<boolean> => {
    const active = getActiveDocument(stateRef.current);
    if (!active) return false;
    return saveDocumentAsById(active.id);
  }, [saveDocumentAsById]);

  const saveAllDirtyDocuments = useCallback(async (): Promise<boolean> => {
    const dirtyDocs = stateRef.current.documents.filter((doc) => doc.isDirty);
    for (const doc of dirtyDocs) {
      const saved = await saveDocumentById(doc.id);
      if (!saved) return false;
    }
    return true;
  }, [saveDocumentById]);

  const activateDocument = useCallback((id: string) => {
    dispatch({ type: "ACTIVATE_DOCUMENT", payload: { id } });
  }, []);

  const cycleActiveDocument = useCallback((direction: 1 | -1) => {
    dispatch({ type: "CYCLE_ACTIVE_DOCUMENT", payload: { direction } });
  }, []);

  const requestCloseDocument = useCallback((id: string) => {
    const target = stateRef.current.documents.find((doc) => doc.id === id);
    if (!target) return;

    if (!target.isDirty) {
      dispatch({ type: "CLOSE_DOCUMENT", payload: { id } });
      return;
    }

    setPendingClose({
      kind: "single",
      targetId: id,
      dirtyDocuments: [target],
    });
  }, []);

  const requestCloseOthers = useCallback((id: string) => {
    const dirtyOthers = stateRef.current.documents.filter(
      (doc) => doc.id !== id && doc.isDirty,
    );
    if (dirtyOthers.length === 0) {
      dispatch({ type: "CLOSE_OTHER_DOCUMENTS", payload: { id } });
      return;
    }

    setPendingClose({
      kind: "others",
      targetId: id,
      dirtyDocuments: dirtyOthers,
    });
  }, []);

  const requestCloseAll = useCallback(() => {
    const dirtyAll = stateRef.current.documents.filter((doc) => doc.isDirty);
    if (dirtyAll.length === 0) {
      dispatch({ type: "CLOSE_ALL_DOCUMENTS" });
      return;
    }

    setPendingClose({
      kind: "all",
      dirtyDocuments: dirtyAll,
    });
  }, []);

  const closeSavedDocuments = useCallback(() => {
    dispatch({ type: "CLOSE_SAVED_DOCUMENTS" });
  }, []);

  const closeAllDocumentsForce = useCallback(() => {
    setPendingClose(null);
    dispatch({ type: "CLOSE_ALL_DOCUMENTS" });
  }, []);

  const resolvePendingClose = useCallback(
    async (choice: "save" | "discard" | "cancel") => {
      if (!pendingClose) return;
      if (choice === "cancel") {
        setPendingClose(null);
        return;
      }

      if (choice === "save") {
        for (const dirtyDoc of pendingClose.dirtyDocuments) {
          const saved = await saveDocumentById(dirtyDoc.id);
          if (!saved) {
            return;
          }
        }
      }

      if (pendingClose.kind === "single" && pendingClose.targetId) {
        dispatch({
          type: "CLOSE_DOCUMENT",
          payload: { id: pendingClose.targetId },
        });
      } else if (pendingClose.kind === "others" && pendingClose.targetId) {
        dispatch({
          type: "CLOSE_OTHER_DOCUMENTS",
          payload: { id: pendingClose.targetId },
        });
      } else if (pendingClose.kind === "all") {
        dispatch({ type: "CLOSE_ALL_DOCUMENTS" });
      }

      setPendingClose(null);
    },
    [pendingClose, saveDocumentById],
  );

  const updateContent = useCallback((id: string, content: string) => {
    dispatch({ type: "UPDATE_CONTENT", payload: { id, content } });
  }, []);

  const updateCursor = useCallback(
    (id: string, cursorPosition: CursorPosition, selectionCount: number) => {
      dispatch({
        type: "UPDATE_CURSOR",
        payload: { id, cursorPosition, selectionCount },
      });
    },
    [],
  );

  const updateScroll = useCallback(
    (id: string, scrollTop: number, scrollLeft: number) => {
      dispatch({
        type: "UPDATE_SCROLL",
        payload: { id, scrollTop, scrollLeft },
      });
    },
    [],
  );

  const setLanguage = useCallback((id: string, language: string) => {
    dispatch({ type: "SET_LANGUAGE", payload: { id, language } });
  }, []);

  const setLineEnding = useCallback((id: string, lineEnding: LineEnding) => {
    dispatch({ type: "SET_LINE_ENDING", payload: { id, lineEnding } });
  }, []);

  const toggleReadOnly = useCallback((id: string) => {
    dispatch({ type: "TOGGLE_READ_ONLY", payload: { id } });
  }, []);

  const updateOptions = useCallback((options: Partial<EditorOptions>) => {
    dispatch({ type: "UPDATE_OPTIONS", payload: options });
  }, []);

  const markExternalModified = useCallback((path: string) => {
    dispatch({ type: "MARK_EXTERNAL_MODIFIED", payload: { path } });
  }, []);

  const dismissExternalStatus = useCallback((id: string) => {
    dispatch({ type: "DISMISS_EXTERNAL_STATUS", payload: { id } });
  }, []);

  const reloadDocumentFromDisk = useCallback(
    async (id: string) => {
      const target = stateRef.current.documents.find((doc) => doc.id === id);
      if (!target?.path) return;
      try {
        const result = await readFileFromPath(target.path);
        dispatch({
          type: "RELOAD_FROM_DISK",
          payload: {
            id: target.id,
            content: result.content,
            lineEnding: result.lineEnding,
            encoding: result.encoding,
          },
        });
      } catch (err) {
        showError(err, `Failed to reload '${target.name}' from disk.`);
      }
    },
    [showError],
  );

  const markExternalDeleted = useCallback((path: string) => {
    dispatch({ type: "MARK_EXTERNAL_DELETED", payload: { path } });
  }, []);

  const reconcileExternalRename = useCallback(
    (fromPath: string, toPath: string) => {
      dispatch({
        type: "RECONCILE_EXTERNAL_RENAME",
        payload: {
          fromPath,
          toPath,
          newName: extractBasename(toPath),
        },
      });
    },
    [],
  );

  const prevDocumentsForClosedRef = useRef<EditorDocument[]>([]);
  const recentlyClosedPathsRef = useRef<string[]>([]);

  useEffect(() => {
    const prev = prevDocumentsForClosedRef.current;
    const currentIds = new Set(state.documents.map((d) => d.id));
    for (const oldDoc of prev) {
      if (!currentIds.has(oldDoc.id) && oldDoc.path && !oldDoc.isUntitled) {
        recentlyClosedPathsRef.current = [
          oldDoc.path,
          ...recentlyClosedPathsRef.current.filter((p) => p !== oldDoc.path),
        ].slice(0, 20);
      }
    }
    prevDocumentsForClosedRef.current = state.documents;
  }, [state.documents]);

  const reopenLastClosedDocument = useCallback(async () => {
    const openKeys = new Set(
      stateRef.current.documents
        .map((d) => d.path)
        .filter((p): p is string => Boolean(p))
        .map(normalizePathKey),
    );
    while (recentlyClosedPathsRef.current.length > 0) {
      const candidate = recentlyClosedPathsRef.current.shift()!;
      if (!openKeys.has(normalizePathKey(candidate))) {
        await openFromPath(candidate, { isPreview: false });
        return;
      }
    }
    showInfo("No recently closed files to reopen.");
  }, [openFromPath, showInfo]);

  const activateDocumentByIndex = useCallback((zeroBasedIndex: number) => {
    const docs = stateRef.current.documents;
    if (docs.length === 0) return;
    const target =
      zeroBasedIndex >= 8
        ? docs[docs.length - 1]
        : docs[Math.min(Math.max(0, zeroBasedIndex), docs.length - 1)];
    if (target) {
      dispatch({ type: "ACTIVATE_DOCUMENT", payload: { id: target.id } });
    }
  }, []);

  const zoomFont = useCallback((mode: "in" | "out" | "reset") => {
    const current = stateRef.current.options.fontSize || 13.5;
    const next =
      mode === "reset"
        ? 13.5
        : mode === "in"
          ? Math.min(28, Number((current + 1).toFixed(1)))
          : Math.max(10, Number((current - 1).toFixed(1)));
    dispatch({ type: "UPDATE_OPTIONS", payload: { fontSize: next } });
  }, []);

  const restoreSessionDocuments = useCallback(
    (documents: OpenDocumentInput[], activeDocumentPath: string | null) => {
      dispatch({
        type: "RESTORE_SESSION_DOCUMENTS",
        payload: { documents, activeDocumentPath },
      });
    },
    [],
  );

  return {
    state,
    activeDocument,
    hasDirtyDocuments,
    pendingClose,
    notice,
    clearNotice,
    showError,
    showInfo,
    createUntitled,
    openDocument,
    openFromDialog,
    openFromPath,
    promotePreviewDocument,
    saveDocumentById,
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
  };
}

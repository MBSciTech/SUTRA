import { useCallback, useMemo, useReducer, useRef, useState } from "react";
import {
  editorReducer,
  getActiveDocument,
  initialEditorState,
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

export function useEditorWorkspace() {
  const [state, dispatch] = useReducer(editorReducer, initialEditorState);
  const [pendingClose, setPendingClose] = useState<PendingClosePrompt | null>(
    null,
  );
  const [notice, setNotice] = useState<EditorNotice | null>(null);
  const stateRef = useRef(state);
  stateRef.current = state;

  const activeDocument = useMemo(() => getActiveDocument(state), [state]);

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
        },
      });
    } catch (err) {
      showError(err, "Failed to open file.");
    }
  }, [showError]);

  const openFromPath = useCallback(
    async (path: string) => {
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
          },
        });
      } catch (err) {
        showError(err, `Failed to read '${path}'.`);
      }
    },
    [showError],
  );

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
      const target = stateRef.current.documents.find((doc) => doc.id === id);
      if (!target) return false;

      if (!target.path || target.isUntitled) {
        return saveDocumentAsById(target.id);
      }

      try {
        const result = await saveFileToPath(
          target.path,
          target.content,
          target.lineEnding,
        );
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
    [saveDocumentAsById, showError],
  );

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

  return {
    state,
    activeDocument,
    pendingClose,
    notice,
    clearNotice,
    showInfo,
    createUntitled,
    openDocument,
    openFromDialog,
    openFromPath,
    saveDocumentById,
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
  };
}

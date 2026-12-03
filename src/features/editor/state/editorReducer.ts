import { detectLanguage } from "@/features/editor/languages/languageRegistry";
import type {
  CursorPosition,
  EditorDocument,
  EditorOptions,
  EditorState,
  OpenDocumentInput,
  TabDisplayInfo,
} from "@/features/editor/types/editor";
import type { LineEnding } from "@/services/files/fileTypes";

export const DEFAULT_EDITOR_OPTIONS: EditorOptions = {
  tabSize: 2,
  insertSpaces: true,
  wordWrap: false,
  fontSize: 13.5,
};

export const initialEditorState: EditorState = {
  documents: [],
  activeDocumentId: null,
  untitledCounter: 1,
  options: DEFAULT_EDITOR_OPTIONS,
};

export type EditorAction =
  | {
      type: "CREATE_UNTITLED";
      payload?: { id?: string; content?: string; language?: string };
    }
  | {
      type: "OPEN_DOCUMENT";
      payload: OpenDocumentInput & { id?: string };
    }
  | { type: "ACTIVATE_DOCUMENT"; payload: { id: string } }
  | { type: "CLOSE_DOCUMENT"; payload: { id: string } }
  | { type: "CLOSE_OTHER_DOCUMENTS"; payload: { id: string } }
  | { type: "CLOSE_SAVED_DOCUMENTS" }
  | { type: "CLOSE_ALL_DOCUMENTS" }
  | { type: "UPDATE_CONTENT"; payload: { id: string; content: string } }
  | {
      type: "MARK_SAVED";
      payload: {
        id: string;
        path: string;
        name: string;
        savedContent: string;
        lineEnding: LineEnding;
      };
    }
  | {
      type: "UPDATE_CURSOR";
      payload: { id: string; cursorPosition: CursorPosition; selectionCount: number };
    }
  | {
      type: "UPDATE_SCROLL";
      payload: { id: string; scrollTop: number; scrollLeft: number };
    }
  | { type: "SET_LANGUAGE"; payload: { id: string; language: string } }
  | { type: "SET_LINE_ENDING"; payload: { id: string; lineEnding: LineEnding } }
  | { type: "TOGGLE_READ_ONLY"; payload: { id: string } }
  | { type: "UPDATE_OPTIONS"; payload: Partial<EditorOptions> }
  | { type: "CYCLE_ACTIVE_DOCUMENT"; payload: { direction: 1 | -1 } };

function generateDocId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `doc-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
}

export function normalizePathKey(path: string): string {
  return path.replace(/\\/g, "/").toLowerCase();
}

export function getActiveDocument(state: EditorState): EditorDocument | null {
  if (!state.activeDocumentId) return null;
  return (
    state.documents.find((doc) => doc.id === state.activeDocumentId) ?? null
  );
}

/**
 * Computes tab label and parent directory disambiguation when multiple open
 * tabs share the same filename from different directories.
 */
export function getTabDisplayInfo(
  doc: EditorDocument,
  allDocs: readonly EditorDocument[],
): TabDisplayInfo {
  const duplicates = allDocs.filter(
    (other) => other.id !== doc.id && other.name === doc.name && doc.path,
  );

  let disambiguation: string | null = null;
  if (duplicates.length > 0 && doc.path) {
    const normalized = doc.path.replace(/\\/g, "/");
    const segments = normalized.split("/").filter(Boolean);
    if (segments.length >= 2) {
      disambiguation = segments[segments.length - 2] ?? null;
    }
  }

  return {
    title: doc.name,
    disambiguation,
    tooltip: doc.path ?? doc.name,
  };
}

function nextActiveAfterClose(
  remaining: EditorDocument[],
  closedIndex: number,
  currentActiveId: string | null,
  closedId: string,
): string | null {
  if (remaining.length === 0) return null;
  if (currentActiveId && currentActiveId !== closedId) {
    const stillExists = remaining.some((d) => d.id === currentActiveId);
    if (stillExists) return currentActiveId;
  }
  const targetIndex = Math.min(closedIndex, remaining.length - 1);
  return remaining[targetIndex]?.id ?? remaining[0]?.id ?? null;
}

export function editorReducer(
  state: EditorState,
  action: EditorAction,
): EditorState {
  switch (action.type) {
    case "CREATE_UNTITLED": {
      const index = state.untitledCounter;
      const id = action.payload?.id ?? generateDocId();
      const content = action.payload?.content ?? "";
      const language = action.payload?.language ?? "plaintext";
      const name = `Untitled-${index}`;

      const newDoc: EditorDocument = {
        id,
        name,
        path: null,
        language,
        content,
        savedContent: "",
        isDirty: content.length > 0,
        isUntitled: true,
        isReadOnly: false,
        encoding: "UTF-8",
        lineEnding: "LF",
        cursorPosition: { line: 1, column: 1 },
        selectionCount: 1,
        scrollTop: 0,
        scrollLeft: 0,
        externalRevision: 0,
      };

      return {
        ...state,
        documents: [...state.documents, newDoc],
        activeDocumentId: newDoc.id,
        untitledCounter: index + 1,
      };
    }

    case "OPEN_DOCUMENT": {
      const {
        path,
        name,
        content,
        language,
        encoding = "UTF-8",
        lineEnding = "LF",
        isUntitled = path === null,
      } = action.payload;

      if (path) {
        const key = normalizePathKey(path);
        const existing = state.documents.find(
          (doc) => doc.path !== null && normalizePathKey(doc.path) === key,
        );
        if (existing) {
          return {
            ...state,
            activeDocumentId: existing.id,
          };
        }
      }

      const detectedLanguage = language ?? detectLanguage(path ?? name).id;
      const newDoc: EditorDocument = {
        id: action.payload.id ?? generateDocId(),
        name,
        path,
        language: detectedLanguage,
        content,
        savedContent: content,
        isDirty: false,
        isUntitled,
        isReadOnly: false,
        encoding,
        lineEnding,
        cursorPosition: { line: 1, column: 1 },
        selectionCount: 1,
        scrollTop: 0,
        scrollLeft: 0,
        externalRevision: 0,
      };

      return {
        ...state,
        documents: [...state.documents, newDoc],
        activeDocumentId: newDoc.id,
      };
    }

    case "ACTIVATE_DOCUMENT": {
      const exists = state.documents.some((d) => d.id === action.payload.id);
      if (!exists || state.activeDocumentId === action.payload.id) {
        return state;
      }
      return {
        ...state,
        activeDocumentId: action.payload.id,
      };
    }

    case "CLOSE_DOCUMENT": {
      const idx = state.documents.findIndex((d) => d.id === action.payload.id);
      if (idx === -1) return state;

      const remaining = state.documents.filter(
        (d) => d.id !== action.payload.id,
      );
      return {
        ...state,
        documents: remaining,
        activeDocumentId: nextActiveAfterClose(
          remaining,
          idx,
          state.activeDocumentId,
          action.payload.id,
        ),
      };
    }

    case "CLOSE_OTHER_DOCUMENTS": {
      const kept = state.documents.find((d) => d.id === action.payload.id);
      if (!kept) return state;
      return {
        ...state,
        documents: [kept],
        activeDocumentId: kept.id,
      };
    }

    case "CLOSE_SAVED_DOCUMENTS": {
      const remaining = state.documents.filter((d) => d.isDirty);
      const nextActive =
        state.activeDocumentId &&
        remaining.some((d) => d.id === state.activeDocumentId)
          ? state.activeDocumentId
          : (remaining[0]?.id ?? null);

      return {
        ...state,
        documents: remaining,
        activeDocumentId: nextActive,
      };
    }

    case "CLOSE_ALL_DOCUMENTS": {
      return {
        ...state,
        documents: [],
        activeDocumentId: null,
      };
    }

    case "UPDATE_CONTENT": {
      let changed = false;
      const documents = state.documents.map((doc) => {
        if (doc.id !== action.payload.id) return doc;
        if (doc.content === action.payload.content) return doc;
        changed = true;
        return {
          ...doc,
          content: action.payload.content,
          isDirty: action.payload.content !== doc.savedContent,
        };
      });

      return changed ? { ...state, documents } : state;
    }

    case "MARK_SAVED": {
      const { id, path, name, savedContent, lineEnding } = action.payload;
      const documents = state.documents.map((doc) => {
        if (doc.id !== id) return doc;
        const resolvedLanguage =
          doc.isUntitled || doc.path !== path
            ? detectLanguage(path).id
            : doc.language;
        return {
          ...doc,
          path,
          name,
          language: resolvedLanguage,
          savedContent,
          lineEnding,
          isUntitled: false,
          isDirty: doc.content !== savedContent,
        };
      });
      return { ...state, documents };
    }

    case "UPDATE_CURSOR": {
      let changed = false;
      const documents = state.documents.map((doc) => {
        if (doc.id !== action.payload.id) return doc;
        if (
          doc.cursorPosition.line === action.payload.cursorPosition.line &&
          doc.cursorPosition.column === action.payload.cursorPosition.column &&
          doc.selectionCount === action.payload.selectionCount
        ) {
          return doc;
        }
        changed = true;
        return {
          ...doc,
          cursorPosition: action.payload.cursorPosition,
          selectionCount: action.payload.selectionCount,
        };
      });
      return changed ? { ...state, documents } : state;
    }

    case "UPDATE_SCROLL": {
      let changed = false;
      const documents = state.documents.map((doc) => {
        if (doc.id !== action.payload.id) return doc;
        if (
          doc.scrollTop === action.payload.scrollTop &&
          doc.scrollLeft === action.payload.scrollLeft
        ) {
          return doc;
        }
        changed = true;
        return {
          ...doc,
          scrollTop: action.payload.scrollTop,
          scrollLeft: action.payload.scrollLeft,
        };
      });
      return changed ? { ...state, documents } : state;
    }

    case "SET_LANGUAGE": {
      const documents = state.documents.map((doc) =>
        doc.id === action.payload.id
          ? { ...doc, language: action.payload.language }
          : doc,
      );
      return { ...state, documents };
    }

    case "SET_LINE_ENDING": {
      const documents = state.documents.map((doc) =>
        doc.id === action.payload.id
          ? { ...doc, lineEnding: action.payload.lineEnding }
          : doc,
      );
      return { ...state, documents };
    }

    case "TOGGLE_READ_ONLY": {
      const documents = state.documents.map((doc) =>
        doc.id === action.payload.id
          ? { ...doc, isReadOnly: !doc.isReadOnly }
          : doc,
      );
      return { ...state, documents };
    }

    case "UPDATE_OPTIONS": {
      return {
        ...state,
        options: {
          ...state.options,
          ...action.payload,
        },
      };
    }

    case "CYCLE_ACTIVE_DOCUMENT": {
      if (state.documents.length <= 1 || !state.activeDocumentId) {
        return state;
      }
      const currentIdx = state.documents.findIndex(
        (d) => d.id === state.activeDocumentId,
      );
      if (currentIdx === -1) return state;
      const len = state.documents.length;
      const nextIdx = (currentIdx + action.payload.direction + len) % len;
      const target = state.documents[nextIdx];
      return target ? { ...state, activeDocumentId: target.id } : state;
    }

    default:
      return state;
  }
}

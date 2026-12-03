import type { LineEnding } from "@/services/files/fileTypes";

export interface CursorPosition {
  line: number;
  column: number;
}

export interface EditorOptions {
  tabSize: number;
  insertSpaces: boolean;
  wordWrap: boolean;
  fontSize: number;
}

export interface EditorDocument {
  id: string;
  name: string;
  path: string | null;
  language: string;
  content: string;
  savedContent: string;
  isDirty: boolean;
  isUntitled: boolean;
  isReadOnly: boolean;
  encoding: string;
  lineEnding: LineEnding;
  cursorPosition: CursorPosition;
  selectionCount: number;
  scrollTop: number;
  scrollLeft: number;
  externalRevision: number;
}

export interface OpenDocumentInput {
  path: string | null;
  name: string;
  content: string;
  language?: string;
  encoding?: string;
  lineEnding?: LineEnding;
  isUntitled?: boolean;
}

export interface EditorState {
  documents: EditorDocument[];
  activeDocumentId: string | null;
  untitledCounter: number;
  options: EditorOptions;
}

export interface TabDisplayInfo {
  title: string;
  disambiguation: string | null;
  tooltip: string;
}

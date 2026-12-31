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
  autoSave: boolean;
}

export type ExternalDocumentStatus = "ok" | "modified" | "deleted";

export type DocumentKind = "text" | "notebook";

export interface EditorDocument {
  id: string;
  name: string;
  path: string | null;
  documentKind?: DocumentKind;
  language: string;
  content: string;
  savedContent: string;
  isDirty: boolean;
  isUntitled: boolean;
  isPreview: boolean;
  isReadOnly: boolean;
  externalStatus: ExternalDocumentStatus;
  encoding: string;
  lineEnding: LineEnding;
  cursorPosition: CursorPosition;
  selectionCount: number;
  scrollTop: number;
  scrollLeft: number;
  externalRevision: number;
  editVersion?: number;
}

export interface OpenDocumentInput {
  path: string | null;
  name: string;
  content: string;
  language?: string;
  encoding?: string;
  lineEnding?: LineEnding;
  isUntitled?: boolean;
  isPreview?: boolean;
  cursorPosition?: CursorPosition;
  scrollTop?: number;
  scrollLeft?: number;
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

export type LineEnding = "LF" | "CRLF";

export interface FileReadResult {
  path: string;
  name: string;
  content: string;
  encoding: string;
  lineEnding: LineEnding;
}

export interface FileSaveResult {
  path: string;
  name: string;
  lineEnding: LineEnding;
}

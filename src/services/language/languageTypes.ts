export interface LspPosition {
  line: number;
  character: number;
}

export interface LspRange {
  start: LspPosition;
  end: LspPosition;
}

export interface LspDiagnosticItem {
  range: LspRange;
  severity: number; // 1=Error, 2=Warning, 3=Info, 4=Hint
  message: string;
  source: string | null;
  code: string | null;
}

export interface LspDiagnosticsEvent {
  workspaceKey: string;
  serverId: string;
  uri: string;
  path: string | null;
  diagnostics: LspDiagnosticItem[];
}

export interface LspServerCapabilities {
  syncKind: number;
  completion: boolean;
  hover: boolean;
  definition: boolean;
  declaration: boolean;
  typeDefinition: boolean;
  implementation: boolean;
  references: boolean;
  documentSymbol: boolean;
  workspaceSymbol: boolean;
  rename: boolean;
  codeAction: boolean;
  formatting: boolean;
  rangeFormatting: boolean;
  semanticTokensLegend: [string[], string[]] | null;
}

export type LspServerStatusKind =
  | "unavailable"
  | "starting"
  | "ready"
  | "error"
  | "stopped";

export interface LspStatusEvent {
  workspaceKey: string;
  serverId: string;
  languages: string[];
  status: LspServerStatusKind;
  message: string | null;
  capabilities: LspServerCapabilities | null;
}

export interface LspLogEvent {
  serverId: string;
  level: string;
  message: string;
}

export interface LspServerUserConfig {
  enabled: boolean;
  command: string | null;
  args: string[] | null;
}

export interface LspServerDiscoveryInfo {
  id: string;
  displayName: string;
  languages: string[];
  enabled: boolean;
  available: boolean;
  resolvedExecutable: string | null;
  command: string;
  args: string[];
  installHint: string;
}

export interface LspTextChange {
  range: LspRange | null;
  text: string;
}

export interface LspTextEdit {
  range: LspRange;
  newText: string;
}

export interface LspFileEditBatch {
  uri: string;
  path: string | null;
  edits: LspTextEdit[];
}

export interface LspLocationItem {
  uri: string;
  path: string | null;
  range: LspRange;
}

export interface LspCompletionItem {
  label: string;
  kind: number | null;
  detail: string | null;
  documentation: string | null;
  insertText: string | null;
  insertTextFormat: number | null;
  filterText: string | null;
  sortText: string | null;
}

export interface LspHoverInfo {
  contents: string;
  range: LspRange | null;
}

export interface LspSymbolItem {
  name: string;
  detail: string | null;
  kind: number;
  uri: string;
  path: string | null;
  range: LspRange;
  containerName: string | null;
}

export interface LspCodeActionItem {
  title: string;
  kind: string | null;
  isPreferred: boolean;
  edits: LspFileEditBatch[];
  command: unknown | null;
}

export interface LspSemanticToken {
  line: number;
  startChar: number;
  length: number;
  tokenType: string;
  modifiers: string[];
}

export type LspGotoKind =
  | "definition"
  | "declaration"
  | "typeDefinition"
  | "implementation";

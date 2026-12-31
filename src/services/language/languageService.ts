import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  LspCodeActionItem,
  LspCompletionItem,
  LspDiagnosticItem,
  LspDiagnosticsEvent,
  LspFileEditBatch,
  LspGotoKind,
  LspHoverInfo,
  LspLocationItem,
  LspLogEvent,
  LspRange,
  LspSemanticToken,
  LspServerDiscoveryInfo,
  LspServerUserConfig,
  LspStatusEvent,
  LspSymbolItem,
  LspTextChange,
  LspTextEdit,
} from "@/services/language/languageTypes";

export function lspDiscoverServers(): Promise<LspServerDiscoveryInfo[]> {
  return invoke<LspServerDiscoveryInfo[]>("lsp_discover_servers");
}

export function lspUpdateServerConfig(
  serverId: string,
  config: LspServerUserConfig,
  workspaceRoot: string | null,
): Promise<LspServerDiscoveryInfo[]> {
  return invoke<LspServerDiscoveryInfo[]>("lsp_update_server_config", {
    serverId,
    config,
    workspaceRoot,
  });
}

export function lspRestartServer(
  workspaceRoot: string | null,
  languageId: string,
  serverId: string,
): Promise<LspStatusEvent | null> {
  return invoke<LspStatusEvent | null>("lsp_restart_server", {
    workspaceRoot,
    languageId,
    serverId,
  });
}

export function lspStopWorkspaceServers(
  workspaceRoot: string | null,
): Promise<void> {
  return invoke<void>("lsp_stop_workspace_servers", { workspaceRoot });
}

export function lspDidOpen(
  workspaceRoot: string | null,
  pathOrUri: string,
  languageId: string,
  version: number,
  text: string,
): Promise<LspStatusEvent | null> {
  return invoke<LspStatusEvent | null>("lsp_did_open", {
    workspaceRoot,
    pathOrUri,
    languageId,
    version,
    text,
  });
}

export function lspDidChange(
  pathOrUri: string,
  version: number,
  changes: LspTextChange[],
  fullText: string,
): Promise<void> {
  return invoke<void>("lsp_did_change", {
    pathOrUri,
    version,
    changes,
    fullText,
  });
}

export function lspDidSave(
  pathOrUri: string,
  text: string | null,
): Promise<void> {
  return invoke<void>("lsp_did_save", { pathOrUri, text });
}

export function lspDidClose(pathOrUri: string): Promise<void> {
  return invoke<void>("lsp_did_close", { pathOrUri });
}

export function lspCompletion(
  pathOrUri: string,
  line: number,
  character: number,
  triggerCharacter: string | null,
): Promise<LspCompletionItem[]> {
  return invoke<LspCompletionItem[]>("lsp_completion", {
    pathOrUri,
    line,
    character,
    triggerCharacter,
  });
}

export function lspHover(
  pathOrUri: string,
  line: number,
  character: number,
): Promise<LspHoverInfo | null> {
  return invoke<LspHoverInfo | null>("lsp_hover", {
    pathOrUri,
    line,
    character,
  });
}

export function lspGoto(
  pathOrUri: string,
  line: number,
  character: number,
  kind: LspGotoKind,
): Promise<LspLocationItem[]> {
  return invoke<LspLocationItem[]>("lsp_goto", {
    pathOrUri,
    line,
    character,
    kind,
  });
}

export function lspReferences(
  pathOrUri: string,
  line: number,
  character: number,
  includeDeclaration = true,
): Promise<LspLocationItem[]> {
  return invoke<LspLocationItem[]>("lsp_references", {
    pathOrUri,
    line,
    character,
    includeDeclaration,
  });
}

export function lspDocumentSymbols(
  pathOrUri: string,
): Promise<LspSymbolItem[]> {
  return invoke<LspSymbolItem[]>("lsp_document_symbols", { pathOrUri });
}

export function lspWorkspaceSymbols(
  pathOrUri: string,
  query: string,
): Promise<LspSymbolItem[]> {
  return invoke<LspSymbolItem[]>("lsp_workspace_symbols", { pathOrUri, query });
}

export function lspRename(
  pathOrUri: string,
  line: number,
  character: number,
  newName: string,
): Promise<LspFileEditBatch[]> {
  return invoke<LspFileEditBatch[]>("lsp_rename", {
    pathOrUri,
    line,
    character,
    newName,
  });
}

export function lspCodeActions(
  pathOrUri: string,
  range: LspRange,
  diagnostics: LspDiagnosticItem[],
): Promise<LspCodeActionItem[]> {
  return invoke<LspCodeActionItem[]>("lsp_code_actions", {
    pathOrUri,
    range,
    diagnostics,
  });
}

export function lspExecuteCommand(
  pathOrUri: string,
  command: string,
  argumentsList: unknown[] | null,
): Promise<unknown> {
  return invoke<unknown>("lsp_execute_command", {
    pathOrUri,
    command,
    arguments: argumentsList,
  });
}

export function lspFormatDocument(
  pathOrUri: string,
  range: LspRange | null,
  tabSize: number,
  insertSpaces: boolean,
): Promise<LspTextEdit[]> {
  return invoke<LspTextEdit[]>("lsp_format_document", {
    pathOrUri,
    range,
    tabSize,
    insertSpaces,
  });
}

export function lspSemanticTokens(
  pathOrUri: string,
): Promise<LspSemanticToken[]> {
  return invoke<LspSemanticToken[]>("lsp_semantic_tokens", { pathOrUri });
}

export function lspCancelRequests(pathOrUri: string): Promise<void> {
  return invoke<void>("lsp_cancel_requests", { pathOrUri });
}

export function lspApplyUnopenedFileEdits(
  workspaceRoot: string | null,
  filePath: string,
  edits: LspTextEdit[],
): Promise<void> {
  return invoke<void>("lsp_apply_unopened_file_edits", {
    workspaceRoot,
    filePath,
    edits,
  });
}

export function onLspDiagnostics(
  handler: (event: LspDiagnosticsEvent) => void,
): Promise<UnlistenFn> {
  return listen<LspDiagnosticsEvent>("lsp://diagnostics", (ev) => {
    handler(ev.payload);
  });
}

export function onLspStatus(
  handler: (event: LspStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<LspStatusEvent>("lsp://status", (ev) => {
    handler(ev.payload);
  });
}

export function onLspLog(
  handler: (event: LspLogEvent) => void,
): Promise<UnlistenFn> {
  return listen<LspLogEvent>("lsp://log", (ev) => {
    handler(ev.payload);
  });
}

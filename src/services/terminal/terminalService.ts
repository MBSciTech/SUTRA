import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DiscoveredShell,
  PanelLayoutRecord,
  TerminalDataEvent,
  TerminalExitEvent,
  TerminalSessionInfo,
  TerminalWorkspacePersistenceRecord,
} from "@/services/terminal/terminalTypes";

export interface CreateTerminalParams {
  id?: string;
  name?: string;
  shellId?: string;
  shellExecutable?: string;
  cwd?: string;
  workspaceRoot?: string;
  cols?: number;
  rows?: number;
}

export async function listAvailableShells(
  refresh = false,
): Promise<DiscoveredShell[]> {
  return invoke<DiscoveredShell[]>("list_available_shells", { refresh });
}

export async function createTerminalSession(
  params: CreateTerminalParams,
): Promise<TerminalSessionInfo> {
  return invoke<TerminalSessionInfo>("create_terminal_session", {
    options: {
      id: params.id ?? null,
      name: params.name ?? null,
      shellId: params.shellId ?? null,
      shellExecutable: params.shellExecutable ?? null,
      cwd: params.cwd ?? null,
      workspaceRoot: params.workspaceRoot ?? null,
      cols: params.cols ?? 80,
      rows: params.rows ?? 24,
    },
  });
}

export async function writeTerminalInput(
  sessionId: string,
  data: string,
): Promise<void> {
  return invoke<void>("write_terminal_input", { sessionId, data });
}

export async function resizeTerminalSession(
  sessionId: string,
  cols: number,
  rows: number,
): Promise<void> {
  return invoke<void>("resize_terminal_session", { sessionId, cols, rows });
}

export async function renameTerminalSession(
  sessionId: string,
  name: string,
): Promise<void> {
  return invoke<void>("rename_terminal_session", { sessionId, name });
}

export async function closeTerminalSession(sessionId: string): Promise<void> {
  return invoke<void>("close_terminal_session", { sessionId });
}

export async function restartTerminalSession(
  sessionId: string,
  workspaceRoot?: string,
  cols = 80,
  rows = 24,
): Promise<TerminalSessionInfo> {
  return invoke<TerminalSessionInfo>("restart_terminal_session", {
    sessionId,
    workspaceRoot: workspaceRoot ?? null,
    cols,
    rows,
  });
}

export async function savePanelLayout(
  scopeKey: string,
  layout: PanelLayoutRecord,
): Promise<void> {
  return invoke<void>("save_panel_layout", { scopeKey, layout });
}

export async function loadPanelLayout(
  scopeKey: string,
): Promise<PanelLayoutRecord | null> {
  return invoke<PanelLayoutRecord | null>("load_panel_layout", { scopeKey });
}

export async function saveTerminalWorkspaceState(
  record: TerminalWorkspacePersistenceRecord,
): Promise<void> {
  return invoke<void>("save_terminal_workspace_state", { record });
}

export async function loadTerminalWorkspaceState(
  scopeKey: string,
): Promise<TerminalWorkspacePersistenceRecord | null> {
  return invoke<TerminalWorkspacePersistenceRecord | null>(
    "load_terminal_workspace_state",
    { scopeKey },
  );
}

export async function onTerminalData(
  handler: (event: TerminalDataEvent) => void,
): Promise<UnlistenFn> {
  return listen<TerminalDataEvent>("terminal://data", (evt) => {
    handler(evt.payload);
  });
}

export async function onTerminalExit(
  handler: (event: TerminalExitEvent) => void,
): Promise<UnlistenFn> {
  return listen<TerminalExitEvent>("terminal://exit", (evt) => {
    handler(evt.payload);
  });
}

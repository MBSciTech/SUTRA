export interface DiscoveredShell {
  id: string;
  name: string;
  executable: string;
  args: string[];
  version: string | null;
  isDefault: boolean;
}

export type TerminalProcessState = "running" | "exited";

export interface TerminalSessionInfo {
  id: string;
  name: string;
  shellId: string;
  shellName: string;
  shellExecutable: string;
  args: string[];
  cwd: string;
  state: TerminalProcessState;
  createdAt: number;
  exitCode: number | null;
  notice: string | null;
}

export interface TerminalDataEvent {
  sessionId: string;
  data: string;
}

export interface TerminalExitEvent {
  sessionId: string;
  exitCode: number | null;
}

export type PanelPlacement = "bottom" | "left" | "right";

export type PanelTabId = "terminal" | "output" | "problems" | "debug-console";

export interface PanelLayoutRecord {
  placement: PanelPlacement;
  sizePx: number;
  isOpen: boolean;
  activeTab: PanelTabId;
}

export interface PersistedTerminalSessionRecord {
  id: string;
  tabOrder: number;
  name: string;
  shellId: string;
  shellExecutable: string;
  cwd: string;
  createdAt: number;
}

export interface TerminalWorkspacePersistenceRecord {
  scopeKey: string;
  activeTerminalId: string | null;
  preferredShellId: string | null;
  sessions: PersistedTerminalSessionRecord[];
}

export type OutputChannel = "SUTRA" | "Git" | "Terminal" | "LSP";

export type OutputLevel = "info" | "warn" | "error";

export interface OutputChannelEntry {
  id: string;
  timestamp: string;
  channel: OutputChannel;
  level: OutputLevel;
  message: string;
}

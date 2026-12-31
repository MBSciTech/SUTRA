export interface WorkspaceInfo {
  rootPath: string;
  name: string;
}

export interface WorkspaceEntry {
  name: string;
  path: string;
  parentPath: string;
  isDir: boolean;
  isHidden: boolean;
  isSymlink: boolean;
  hasChildren: boolean;
}

export interface RecentWorkspaceStatus {
  rootPath: string;
  name: string;
  lastOpenedAt: number;
  exists: boolean;
  isAccessible: boolean;
}

export interface PersistedDocumentRecord {
  filePath: string;
  tabOrder: number;
  isPreview: boolean;
  cursorLine: number;
  cursorColumn: number;
  scrollTop: number;
  scrollLeft: number;
}

export interface WorkspaceSessionRecord {
  workspaceRoot: string;
  activeDocumentPath: string | null;
  previewDocumentPath: string | null;
  sidebarVisible: boolean;
  sidebarWidth: number;
  showHiddenFiles: boolean;
  openDocuments: PersistedDocumentRecord[];
  expandedFolders: string[];
  pinnedFolders?: string[];
  activeExplorerView?: string | null;
  pinnedExpandedFolders?: Record<string, string[]>;
}

export interface OpenWorkspacePayload {
  workspace: WorkspaceInfo;
  rootEntries: WorkspaceEntry[];
  session: WorkspaceSessionRecord | null;
  recentWorkspaces: RecentWorkspaceStatus[];
}

export interface StartupWorkspacePayload {
  opened: OpenWorkspacePayload | null;
  missingWorkspacePath: string | null;
  recentWorkspaces: RecentWorkspaceStatus[];
  theme: string | null;
  sidebarVisible: boolean;
  sidebarWidth: number;
  showHiddenFiles: boolean;
}

export interface RenamedPathPair {
  fromPath: string;
  toPath: string;
}

export interface WorkspaceFsEvent {
  workspaceRoot: string;
  changedDirectories: string[];
  modifiedFiles: string[];
  removedPaths: string[];
  renamedPaths: RenamedPathPair[];
}

export type ActivityPanel =
  | "explorer"
  | "search"
  | "git"
  | "debug"
  | "agent"
  | "extensions"
  | "settings";

export interface WorkspaceFileMatch {
  path: string;
  relativePath: string;
  name: string;
}

export interface WorkspaceSearchMatch {
  path: string;
  relativePath: string;
  line: number;
  column: number;
  lineText: string;
}

export interface WorkspaceTextSearchResponse {
  matches: WorkspaceSearchMatch[];
  fileCount: number;
  totalMatches: number;
  truncated: boolean;
}

export interface WorkspaceReplaceResult {
  filesModified: number;
  replacements: number;
}

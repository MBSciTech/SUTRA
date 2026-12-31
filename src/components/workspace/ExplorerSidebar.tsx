import {
  ChevronsDownUp,
  Eye,
  EyeOff,
  FilePlus,
  FolderInput,
  FolderOpen,
  FolderPlus,
  Pin,
  RefreshCw,
  X,
} from "lucide-react";
import {
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { DeleteConfirmDialog } from "@/components/workspace/DeleteConfirmDialog";
import { RemoteSyncSettingsSection } from "@/components/notebook/RemoteSyncSettingsSection";
import {
  ExplorerContextMenu,
  type ExplorerContextMenuState,
} from "@/components/workspace/ExplorerContextMenu";
import {
  ExplorerTreeNode,
  InlineInputRow,
  type InlineTreePrompt,
} from "@/components/workspace/ExplorerTreeNode";
import type { EditorOptions } from "@/features/editor/types/editor";
import {
  extractBasename,
  normalizePathKey,
} from "@/features/editor/state/editorReducer";
import type {
  LspServerDiscoveryInfo,
  LspServerUserConfig,
  LspStatusEvent,
} from "@/services/language/languageTypes";
import type { SutraTheme } from "@/services/settings/themeService";
import type {
  ActivityPanel,
  WorkspaceEntry,
  WorkspaceInfo,
} from "@/services/workspace/workspaceTypes";

interface ExplorerSidebarProps {
  activePanel: ActivityPanel;
  sidebarVisible: boolean;
  sidebarWidth: number;
  workspace: WorkspaceInfo | null;
  entriesByDir: Record<string, WorkspaceEntry[]>;
  expandedFolders: Set<string>;
  pinnedFolders?: readonly string[];
  activeExplorerView?: string | null;
  loadingFolders: Set<string>;
  showHiddenFiles: boolean;
  selectedPath: string | null;
  activeFilePath: string | null;
  theme: SutraTheme;
  editorOptions: EditorOptions;
  onResizeWidth: (width: number) => void;
  onOpenFolder: () => void;
  onCloseWorkspace: () => void;
  onSelectEntry: (entry: WorkspaceEntry) => void;
  onToggleFolder: (dirPath: string) => void;
  onExpandFolder: (dirPath: string) => Promise<void>;
  onPinFolder?: (folderPath: string) => void;
  onUnpinFolder?: (folderPath: string) => void;
  onSelectExplorerView?: (viewPath: string | null) => void;
  onCollapseAll: () => void;
  onRefresh: () => void;
  onToggleHidden: () => void;
  onOpenPreview: (entry: WorkspaceEntry) => void;
  onOpenPermanent: (entry: WorkspaceEntry) => void;
  onCreateFile: (parentDir: string, name: string) => Promise<WorkspaceEntry | null>;
  onCreateFolder: (parentDir: string, name: string) => Promise<WorkspaceEntry | null>;
  onRenameEntry: (sourcePath: string, newName: string) => Promise<WorkspaceEntry | null>;
  onDeleteEntry: (entry: WorkspaceEntry) => Promise<boolean>;
  onRevealEntry: (targetPath: string) => void;
  onNotify: (tone: "error" | "info", message: string) => void;
  onToggleTheme: () => void;
  onUpdateEditorOptions: (opts: Partial<EditorOptions>) => void;
  onViewFileHistory?: (relativePath: string) => void;
  lspServers?: readonly LspServerDiscoveryInfo[];
  lspStatusById?: Record<string, LspStatusEvent>;
  onUpdateLspConfig?: (serverId: string, config: LspServerUserConfig) => void;
  onRestartLspServer?: (languageId: string, serverId: string) => void;
  onOpenAgentWorkspace?: () => void;
  searchSlot?: ReactNode;
  debugSlot?: ReactNode;
  extensionsSlot?: ReactNode;
  sourceControlSlot?: ReactNode;
}

function computeRelativePath(rootPath: string, targetPath: string): string {
  const normRoot = rootPath.replace(/\\/g, "/").replace(/\/+$/, "");
  const normTarget = targetPath.replace(/\\/g, "/");
  if (normTarget.toLowerCase().startsWith(`${normRoot.toLowerCase()}/`)) {
    return normTarget.slice(normRoot.length + 1);
  }
  return normTarget;
}

export function ExplorerSidebar({
  activePanel,
  sidebarVisible,
  sidebarWidth,
  workspace,
  entriesByDir,
  expandedFolders,
  pinnedFolders = [],
  activeExplorerView = null,
  loadingFolders,
  showHiddenFiles,
  selectedPath,
  activeFilePath,
  theme,
  editorOptions,
  onResizeWidth,
  onOpenFolder,
  onCloseWorkspace,
  onSelectEntry,
  onToggleFolder,
  onExpandFolder,
  onPinFolder,
  onUnpinFolder,
  onSelectExplorerView,
  onCollapseAll,
  onRefresh,
  onToggleHidden,
  onOpenPreview,
  onOpenPermanent,
  onCreateFile,
  onCreateFolder,
  onRenameEntry,
  onDeleteEntry,
  onRevealEntry,
  onNotify,
  onToggleTheme,
  onUpdateEditorOptions,
  onViewFileHistory,
  lspServers = [],
  lspStatusById = {},
  onUpdateLspConfig,
  onRestartLspServer,
  onOpenAgentWorkspace,
  searchSlot,
  debugSlot,
  extensionsSlot,
  sourceControlSlot,
}: ExplorerSidebarProps) {
  const [inlinePrompt, setInlinePrompt] = useState<InlineTreePrompt | null>(
    null,
  );
  const [contextMenu, setContextMenu] =
    useState<ExplorerContextMenuState | null>(null);
  const [pendingDelete, setPendingDelete] = useState<WorkspaceEntry | null>(
    null,
  );
  const [lspCmdDrafts, setLspCmdDrafts] = useState<Record<string, string>>({});
  const treeContainerRef = useRef<HTMLDivElement | null>(null);
  const scrollTopByViewRef = useRef<Record<string, number>>({});

  const effectiveViewKey = activeExplorerView
    ? normalizePathKey(activeExplorerView)
    : "__root__";

  useEffect(() => {
    const el = treeContainerRef.current;
    if (!el) return;
    el.scrollTop = scrollTopByViewRef.current[effectiveViewKey] ?? 0;
  }, [effectiveViewKey]);

  if (!sidebarVisible) {
    return null;
  }

  const handleResizeStart = (e: MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = sidebarWidth;

    const handleMove = (moveEvent: globalThis.MouseEvent) => {
      onResizeWidth(startWidth + (moveEvent.clientX - startX));
    };

    const handleUp = () => {
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
    };

    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
  };

  const effectiveRootPath = workspace
    ? (activeExplorerView ?? workspace.rootPath)
    : "";

  const resolveActiveParentDir = (): string => {
    if (!workspace) return "";
    if (!selectedPath) return effectiveRootPath;

    const normSelected = normalizePathKey(selectedPath);
    if (normSelected === normalizePathKey(effectiveRootPath)) {
      return effectiveRootPath;
    }

    for (const entries of Object.values(entriesByDir)) {
      const found = entries.find(
        (item) => normalizePathKey(item.path) === normSelected,
      );
      if (found) {
        return found.isDir ? found.path : found.parentPath;
      }
    }
    return effectiveRootPath;
  };

  const computeDepthForDir = (dirPath: string): number => {
    if (!workspace) return 0;
    const rel = computeRelativePath(effectiveRootPath, dirPath);
    if (!rel || rel === effectiveRootPath.replace(/\\/g, "/")) return 0;
    return rel.split("/").filter(Boolean).length;
  };

  const startNewFile = async (parentDir?: string) => {
    if (!workspace) return;
    const dir = parentDir ?? resolveActiveParentDir();
    if (normalizePathKey(dir) !== normalizePathKey(effectiveRootPath)) {
      await onExpandFolder(dir);
    }
    setInlinePrompt({
      kind: "new-file",
      parentDir: dir,
      depth: computeDepthForDir(dir),
    });
  };

  const startNewFolder = async (parentDir?: string) => {
    if (!workspace) return;
    const dir = parentDir ?? resolveActiveParentDir();
    if (normalizePathKey(dir) !== normalizePathKey(effectiveRootPath)) {
      await onExpandFolder(dir);
    }
    setInlinePrompt({
      kind: "new-folder",
      parentDir: dir,
      depth: computeDepthForDir(dir),
    });
  };

  const handleInlineSubmit = async (value: string) => {
    const prompt = inlinePrompt;
    setInlinePrompt(null);
    if (!prompt) return;

    if (prompt.kind === "new-file") {
      await onCreateFile(prompt.parentDir, value);
    } else if (prompt.kind === "new-folder") {
      await onCreateFolder(prompt.parentDir, value);
    } else if (prompt.kind === "rename") {
      await onRenameEntry(prompt.entry.path, value);
    }
  };

  const copyToClipboard = async (text: string, label: string) => {
    try {
      await navigator.clipboard.writeText(text);
      onNotify("info", `${label} copied to clipboard.`);
    } catch {
      onNotify("error", `Unable to copy ${label.toLowerCase()} to clipboard.`);
    }
  };

  const rootEntries = workspace
    ? (entriesByDir[normalizePathKey(effectiveRootPath)] ?? [])
    : [];

  const showRootInline =
    workspace &&
    (inlinePrompt?.kind === "new-file" || inlinePrompt?.kind === "new-folder") &&
    normalizePathKey(inlinePrompt.parentDir) ===
      normalizePathKey(effectiveRootPath);

  return (
    <aside
      className="sutra-sidebar"
      style={{ width: `${sidebarWidth}px` }}
      aria-label="Workspace Sidebar"
    >
      <div className="sutra-sidebar-inner">
        {activePanel === "explorer" ? (
          <>
            <div className="sutra-sidebar-header">
              <div className="sutra-sidebar-title-wrap">
                <span className="sutra-sidebar-kicker">Explorer</span>
              </div>

              {workspace ? (
                <div className="sutra-sidebar-actions">
                  <button
                    type="button"
                    className="sutra-icon-btn sutra-icon-btn--compact"
                    onClick={() => {
                      void startNewFile();
                    }}
                    title="New File"
                    aria-label="New Workspace File"
                  >
                    <FilePlus size={14} strokeWidth={1.75} />
                  </button>
                  <button
                    type="button"
                    className="sutra-icon-btn sutra-icon-btn--compact"
                    onClick={() => {
                      void startNewFolder();
                    }}
                    title="New Folder"
                    aria-label="New Workspace Folder"
                  >
                    <FolderPlus size={14} strokeWidth={1.75} />
                  </button>
                  <button
                    type="button"
                    className="sutra-icon-btn sutra-icon-btn--compact"
                    onClick={onRefresh}
                    title="Refresh Explorer"
                    aria-label="Refresh Explorer"
                  >
                    <RefreshCw size={14} strokeWidth={1.75} />
                  </button>
                  <button
                    type="button"
                    className="sutra-icon-btn sutra-icon-btn--compact"
                    onClick={onCollapseAll}
                    title="Collapse Folders"
                    aria-label="Collapse Folders"
                  >
                    <ChevronsDownUp size={14} strokeWidth={1.75} />
                  </button>
                  <button
                    type="button"
                    className={`sutra-icon-btn sutra-icon-btn--compact ${
                      showHiddenFiles ? "is-active" : ""
                    }`}
                    onClick={onToggleHidden}
                    title={
                      showHiddenFiles
                        ? "Hide Hidden Files"
                        : "Show Hidden Files"
                    }
                    aria-label="Toggle Hidden Files"
                    aria-pressed={showHiddenFiles}
                  >
                    {showHiddenFiles ? (
                      <Eye size={14} strokeWidth={1.75} />
                    ) : (
                      <EyeOff size={14} strokeWidth={1.75} />
                    )}
                  </button>
                  <button
                    type="button"
                    className="sutra-icon-btn sutra-icon-btn--compact"
                    onClick={onCloseWorkspace}
                    title="Close Workspace"
                    aria-label="Close Workspace"
                  >
                    <X size={14} strokeWidth={1.75} />
                  </button>
                </div>
              ) : null}
            </div>

            {workspace ? (
              <div
                className="sutra-explorer-tabs"
                role="tablist"
                aria-label="Explorer navigation tabs"
              >
                <button
                  type="button"
                  role="tab"
                  aria-selected={activeExplorerView === null}
                  className={`sutra-explorer-tab ${
                    activeExplorerView === null ? "is-active" : ""
                  }`}
                  onClick={() => onSelectExplorerView?.(null)}
                  title={workspace.rootPath}
                >
                  <span>Workspace Root</span>
                </button>
                {pinnedFolders.map((pinPath) => {
                  const pinName = extractBasename(pinPath);
                  const rel = computeRelativePath(workspace.rootPath, pinPath);
                  const isActive =
                    activeExplorerView !== null &&
                    normalizePathKey(activeExplorerView) ===
                      normalizePathKey(pinPath);
                  return (
                    <div
                      key={pinPath}
                      className={`sutra-explorer-tab-wrap ${
                        isActive ? "is-active" : ""
                      }`}
                    >
                      <button
                        type="button"
                        role="tab"
                        aria-selected={isActive}
                        className={`sutra-explorer-tab ${
                          isActive ? "is-active" : ""
                        }`}
                        onClick={() => onSelectExplorerView?.(pinPath)}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          setContextMenu({
                            entry: null,
                            pinnedTabPath: pinPath,
                            x: e.clientX,
                            y: e.clientY,
                          });
                        }}
                        title={rel}
                      >
                        <Pin size={11} strokeWidth={1.85} aria-hidden="true" />
                        <span>{pinName}</span>
                      </button>
                      {onUnpinFolder ? (
                        <button
                          type="button"
                          className="sutra-explorer-tab-unpin"
                          onClick={(e) => {
                            e.stopPropagation();
                            onUnpinFolder(pinPath);
                          }}
                          title={`Unpin ${pinName}`}
                          aria-label={`Unpin ${pinName}`}
                        >
                          <X size={10} strokeWidth={2} />
                        </button>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            ) : null}

            {workspace ? (
              <div
                className="sutra-sidebar-workspace-bar"
                title={effectiveRootPath}
              >
                <FolderOpen
                  size={13}
                  strokeWidth={1.75}
                  className="sutra-sidebar-workspace-icon"
                  aria-hidden="true"
                />
                <span className="sutra-sidebar-workspace-name">
                  {activeExplorerView
                    ? `${workspace.name} / ${computeRelativePath(workspace.rootPath, activeExplorerView)}`
                    : workspace.name}
                </span>
              </div>
            ) : null}

            {workspace ? (
              <div
                ref={treeContainerRef}
                className="sutra-tree-container"
                role="tree"
                aria-label={
                  activeExplorerView
                    ? `${extractBasename(activeExplorerView)} files`
                    : `${workspace.name} files`
                }
                onScroll={(e) => {
                  scrollTopByViewRef.current[effectiveViewKey] =
                    e.currentTarget.scrollTop;
                }}
                onContextMenu={(e) => {
                  if (e.target === e.currentTarget) {
                    e.preventDefault();
                    setContextMenu({
                      entry: null,
                      x: e.clientX,
                      y: e.clientY,
                    });
                  }
                }}
              >
                <div key={effectiveViewKey} className="sutra-tree-stage">
                  {showRootInline ? (
                    <InlineInputRow
                      depth={0}
                      initialValue=""
                      isDir={inlinePrompt.kind === "new-folder"}
                      onSubmit={(val) => {
                        void handleInlineSubmit(val);
                      }}
                      onCancel={() => setInlinePrompt(null)}
                    />
                  ) : null}

                  {rootEntries.length === 0 && !showRootInline ? (
                    <div className="sutra-sidebar-empty">
                      <p>This folder is empty.</p>
                    </div>
                  ) : (
                    rootEntries.map((entry) => (
                      <ExplorerTreeNode
                        key={entry.path}
                        entry={entry}
                        depth={0}
                        entriesByDir={entriesByDir}
                        expandedFolders={expandedFolders}
                        loadingFolders={loadingFolders}
                        pinnedFolders={pinnedFolders}
                        selectedPath={selectedPath}
                        activeFilePath={activeFilePath}
                        inlinePrompt={inlinePrompt}
                        onToggleFolder={(dir) => {
                          void onToggleFolder(dir);
                        }}
                        onPinFolder={onPinFolder}
                        onUnpinFolder={onUnpinFolder}
                        onSelectEntry={(item) => onSelectEntry(item)}
                        onOpenPreview={(item) => onOpenPreview(item)}
                        onOpenPermanent={(item) => onOpenPermanent(item)}
                        onContextMenu={(e, item) => {
                          e.preventDefault();
                          e.stopPropagation();
                          onSelectEntry(item);
                          setContextMenu({
                            entry: item,
                            x: e.clientX,
                            y: e.clientY,
                          });
                        }}
                        onInlineSubmit={(val) => {
                          void handleInlineSubmit(val);
                        }}
                        onInlineCancel={() => setInlinePrompt(null)}
                        onRequestRename={(item) =>
                          setInlinePrompt({
                            kind: "rename",
                            entry: item,
                            depth: computeDepthForDir(item.parentPath),
                          })
                        }
                        onRequestDelete={(item) => setPendingDelete(item)}
                      />
                    ))
                  )}
                </div>
              </div>
            ) : (
              <div className="sutra-sidebar-empty">
                <p>No workspace folder opened.</p>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--primary"
                  onClick={onOpenFolder}
                >
                  <FolderInput size={14} strokeWidth={1.8} />
                  <span>Open Folder</span>
                </button>
              </div>
            )}
          </>
        ) : activePanel === "settings" ? (
          <>
            <div className="sutra-sidebar-header">
              <div className="sutra-sidebar-title-wrap">
                <span className="sutra-sidebar-kicker">Settings</span>
              </div>
            </div>
            <div className="sutra-settings-panel">
              <div className="sutra-setting-row">
                <span>Theme</span>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                  onClick={onToggleTheme}
                >
                  {theme === "dark" ? "SUTRA Dark" : "SUTRA Light"}
                </button>
              </div>
              <div className="sutra-setting-row">
                <span>Tab Size</span>
                <select
                  className="sutra-status-select"
                  aria-label="Default tab size"
                  value={editorOptions.tabSize}
                  onChange={(e) =>
                    onUpdateEditorOptions({ tabSize: Number(e.target.value) })
                  }
                >
                  <option value={2}>2</option>
                  <option value={4}>4</option>
                  <option value={8}>8</option>
                </select>
              </div>
              <div className="sutra-setting-row">
                <label htmlFor="sutra-setting-spaces">Insert Spaces</label>
                <input
                  id="sutra-setting-spaces"
                  type="checkbox"
                  checked={editorOptions.insertSpaces}
                  onChange={(e) =>
                    onUpdateEditorOptions({ insertSpaces: e.target.checked })
                  }
                />
              </div>
              <div className="sutra-setting-row">
                <label htmlFor="sutra-setting-wrap">Word Wrap</label>
                <input
                  id="sutra-setting-wrap"
                  type="checkbox"
                  checked={editorOptions.wordWrap}
                  onChange={(e) =>
                    onUpdateEditorOptions({ wordWrap: e.target.checked })
                  }
                />
              </div>
              <div className="sutra-setting-row">
                <label htmlFor="sutra-setting-auto-save">
                  Auto Save
                </label>
                <input
                  id="sutra-setting-auto-save"
                  type="checkbox"
                  checked={editorOptions.autoSave}
                  onChange={(e) =>
                    onUpdateEditorOptions({ autoSave: e.target.checked })
                  }
                />
              </div>
              <div className="sutra-setting-row">
                <label htmlFor="sutra-setting-hidden">Show Hidden Files</label>
                <input
                  id="sutra-setting-hidden"
                  type="checkbox"
                  checked={showHiddenFiles}
                  onChange={onToggleHidden}
                />
              </div>

              {onOpenAgentWorkspace ? (
                <div className="sutra-setting-row">
                  <span>SUTRA AI Agent</span>
                  <button
                    type="button"
                    className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                    onClick={onOpenAgentWorkspace}
                  >
                    Open Agent
                  </button>
                </div>
              ) : null}

              <RemoteSyncSettingsSection
                workspaceRoot={workspace?.rootPath ?? null}
                onNotify={onNotify}
              />

              {lspServers.length > 0 ? (
                <div className="sutra-lsp-settings">
                  <div className="sutra-lsp-settings-title">
                    Language Servers (LSP)
                  </div>
                  {lspServers.map((srv) => {
                    const live = lspStatusById[srv.id];
                    const statusLabel = live
                      ? live.status
                      : !srv.enabled
                        ? "disabled"
                        : srv.available
                          ? "installed"
                          : "missing";
                    const cmdDraft = lspCmdDrafts[srv.id] ?? srv.command;
                    return (
                      <div key={srv.id} className="sutra-lsp-server-card">
                        <div className="sutra-lsp-server-head">
                          <span className="sutra-lsp-server-name">
                            {srv.displayName}
                          </span>
                          <span className={`sutra-lsp-badge is-${statusLabel}`}>
                            {statusLabel}
                          </span>
                        </div>
                        <div className="sutra-lsp-server-langs">
                          {srv.languages.join(", ")}
                        </div>
                        {!srv.available ? (
                          <div className="sutra-lsp-server-hint">
                            Install: <code>{srv.installHint}</code>
                          </div>
                        ) : null}
                        <div className="sutra-lsp-server-controls">
                          <label className="sutra-lsp-enable-check">
                            <input
                              type="checkbox"
                              checked={srv.enabled}
                              onChange={(e) =>
                                onUpdateLspConfig?.(srv.id, {
                                  enabled: e.target.checked,
                                  command: cmdDraft,
                                  args: srv.args,
                                })
                              }
                            />
                            <span>Enabled</span>
                          </label>
                          {onRestartLspServer && srv.available && srv.enabled ? (
                            <button
                              type="button"
                              className="sutra-btn sutra-btn--ghost sutra-btn--sm"
                              onClick={() =>
                                onRestartLspServer(
                                  srv.languages[0] ?? srv.id,
                                  srv.id,
                                )
                              }
                            >
                              Restart
                            </button>
                          ) : null}
                        </div>
                        <div className="sutra-lsp-server-path-row">
                          <input
                            type="text"
                            className="sutra-lsp-path-input"
                            value={cmdDraft}
                            aria-label={`${srv.displayName} executable`}
                            onChange={(e) =>
                              setLspCmdDrafts((prev) => ({
                                ...prev,
                                [srv.id]: e.target.value,
                              }))
                            }
                          />
                          <button
                            type="button"
                            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                            onClick={() =>
                              onUpdateLspConfig?.(srv.id, {
                                enabled: srv.enabled,
                                command: cmdDraft.trim() || null,
                                args: srv.args,
                              })
                            }
                          >
                            Apply
                          </button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              ) : null}
            </div>
          </>
        ) : activePanel === "debug" ? (
          debugSlot ?? (
            <div className="sutra-sidebar-empty">
              <p>Run &amp; Debug is ready.</p>
            </div>
          )
        ) : activePanel === "git" ? (
          <>
            <div className="sutra-sidebar-header">
              <div className="sutra-sidebar-title-wrap">
                <span className="sutra-sidebar-kicker">Source Control</span>
              </div>
            </div>
            {sourceControlSlot ?? (
              <div className="sutra-sidebar-empty">
                <p>Open a workspace folder to use Source Control.</p>
              </div>
            )}
          </>
        ) : activePanel === "extensions" ? (
          extensionsSlot ?? (
            <div className="sutra-sidebar-empty">
              <p>Extensions manager unavailable.</p>
            </div>
          )
        ) : activePanel === "search" ? (
          searchSlot ?? (
            <div className="sutra-sidebar-empty">
              <p>Open a workspace folder to search files.</p>
            </div>
          )
        ) : (
          <div className="sutra-sidebar-empty">
            <p>Panel unavailable.</p>
          </div>
        )}
      </div>

      <div
        className="sutra-sidebar-resizer"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize sidebar"
        onMouseDown={handleResizeStart}
      />

      {workspace ? (
        <ExplorerContextMenu
          menu={contextMenu}
          workspaceRoot={effectiveRootPath}
          pinnedFolders={pinnedFolders}
          onPinFolder={onPinFolder}
          onUnpinFolder={onUnpinFolder}
          onNewFile={(dir) => {
            void startNewFile(dir);
          }}
          onNewFolder={(dir) => {
            void startNewFolder(dir);
          }}
          onOpenPermanent={onOpenPermanent}
          onRename={(item) =>
            setInlinePrompt({
              kind: "rename",
              entry: item,
              depth: computeDepthForDir(item.parentPath),
            })
          }
          onDelete={(item) => setPendingDelete(item)}
          onCopyPath={(item) => {
            void copyToClipboard(item.path, "Path");
          }}
          onCopyRelativePath={(item) => {
            void copyToClipboard(
              computeRelativePath(workspace.rootPath, item.path),
              "Relative path",
            );
          }}
          onReveal={(item) => onRevealEntry(item.path)}
          onViewFileHistory={
            onViewFileHistory
              ? (item) =>
                  onViewFileHistory(
                    computeRelativePath(workspace.rootPath, item.path),
                  )
              : undefined
          }
          onRefresh={onRefresh}
          onDismiss={() => setContextMenu(null)}
        />
      ) : null}

      <DeleteConfirmDialog
        entry={pendingDelete}
        onConfirm={(entry) => {
          setPendingDelete(null);
          void onDeleteEntry(entry);
        }}
        onCancel={() => setPendingDelete(null)}
      />
    </aside>
  );
}

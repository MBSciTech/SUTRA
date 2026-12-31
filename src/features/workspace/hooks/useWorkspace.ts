import { useCallback, useEffect, useRef, useState } from "react";
import {
  extractBasename,
  normalizePathKey,
} from "@/features/editor/state/editorReducer";
import type { EditorDocument } from "@/features/editor/types/editor";
import { readFileFromPath } from "@/services/files/fileService";
import {
  closeWorkspace as closeWorkspaceIpc,
  createWorkspaceFile,
  createWorkspaceFolder,
  deleteWorkspaceEntryToTrash,
  getStartupWorkspaceState,
  listDirectory,
  onWorkspaceFsChanged,
  onWorkspaceWatcherError,
  openWorkspace as openWorkspaceIpc,
  pickWorkspaceFolder,
  removeRecentWorkspace as removeRecentWorkspaceIpc,
  renameWorkspaceEntry,
  revealWorkspaceEntry,
  saveWorkspaceSession,
  setAppPreference,
} from "@/services/workspace/workspaceService";
import type {
  ActivityPanel,
  OpenWorkspacePayload,
  RecentWorkspaceStatus,
  WorkspaceEntry,
  WorkspaceFsEvent,
  WorkspaceInfo,
  WorkspaceSessionRecord,
} from "@/services/workspace/workspaceTypes";

export interface WorkspaceEditorBridge {
  onOpenFileFromExplorer: (path: string, isPreview: boolean) => Promise<void>;
  onRestoreSession: (session: WorkspaceSessionRecord | null) => Promise<void>;
  onRestoreTheme: (theme: "light" | "dark") => void;
  onExternalFilesModified: (paths: string[]) => void;
  onExternalFilesRemoved: (paths: string[]) => void;
  onExternalPathsRenamed: (
    pairs: Array<{ fromPath: string; toPath: string }>,
  ) => void;
  onWorkspaceNotice: (tone: "error" | "info", message: string) => void;
}

const ROOT_VIEW_KEY = "__root__";
const EMPTY_EXPANDED_SET = new Set<string>();

function resolveViewKey(viewPath: string | null): string {
  return viewPath ? normalizePathKey(viewPath) : ROOT_VIEW_KEY;
}

function replacePathPrefix(
  targetPath: string,
  fromPath: string,
  toPath: string,
): string {
  const fromKey = normalizePathKey(fromPath);
  const targetKey = normalizePathKey(targetPath);
  if (targetKey === fromKey) {
    return toPath;
  }
  if (targetKey.startsWith(`${fromKey}/`)) {
    return `${toPath}${targetPath.slice(fromPath.length)}`;
  }
  return targetPath;
}

function isSameOrDescendantPath(targetPath: string, deletedPath: string): boolean {
  const delKey = normalizePathKey(deletedPath);
  const targetKey = normalizePathKey(targetPath);
  return targetKey === delKey || targetKey.startsWith(`${delKey}/`);
}

export function useWorkspace(bridge: WorkspaceEditorBridge) {
  const [workspace, setWorkspace] = useState<WorkspaceInfo | null>(null);
  const [entriesByDir, setEntriesByDir] = useState<
    Record<string, WorkspaceEntry[]>
  >({});
  const [expandedByView, setExpandedByView] = useState<
    Record<string, Set<string>>
  >({});
  const [pinnedFolders, setPinnedFolders] = useState<string[]>([]);
  const [activeExplorerView, setActiveExplorerView] = useState<string | null>(
    null,
  );
  const [loadingFolders, setLoadingFolders] = useState<Set<string>>(
    () => new Set(),
  );
  const [showHiddenFiles, setShowHiddenFiles] = useState<boolean>(true);
  const [sidebarVisible, setSidebarVisible] = useState<boolean>(true);
  const [sidebarWidth, setSidebarWidth] = useState<number>(260);
  const [activePanel, setActivePanel] = useState<ActivityPanel>("explorer");
  const [recentWorkspaces, setRecentWorkspaces] = useState<
    RecentWorkspaceStatus[]
  >([]);
  const [missingWorkspacePath, setMissingWorkspacePath] = useState<
    string | null
  >(null);
  const [isRestoring, setIsRestoring] = useState<boolean>(true);
  const [selectedPath, setSelectedPath] = useState<string | null>(null);

  const activeViewKey = resolveViewKey(activeExplorerView);
  const expandedFolders = expandedByView[activeViewKey] ?? EMPTY_EXPANDED_SET;

  const bridgeRef = useRef(bridge);
  bridgeRef.current = bridge;

  const workspaceRef = useRef(workspace);
  workspaceRef.current = workspace;

  const showHiddenRef = useRef(showHiddenFiles);
  showHiddenRef.current = showHiddenFiles;

  const expandedRef = useRef(expandedFolders);
  expandedRef.current = expandedFolders;

  const expandedByViewRef = useRef(expandedByView);
  expandedByViewRef.current = expandedByView;

  const pinnedFoldersRef = useRef(pinnedFolders);
  pinnedFoldersRef.current = pinnedFolders;

  const activeExplorerViewRef = useRef(activeExplorerView);
  activeExplorerViewRef.current = activeExplorerView;

  const entriesByDirRef = useRef(entriesByDir);
  entriesByDirRef.current = entriesByDir;

  const scanEpochRef = useRef(0);

  const updateActiveViewExpanded = useCallback(
    (updater: (prev: Set<string>) => Set<string>) => {
      const viewKey = resolveViewKey(activeExplorerViewRef.current);
      setExpandedByView((prev) => ({
        ...prev,
        [viewKey]: updater(prev[viewKey] ?? EMPTY_EXPANDED_SET),
      }));
    },
    [],
  );

  const applyOpenedWorkspace = useCallback(
    async (payload: OpenWorkspacePayload) => {
      scanEpochRef.current += 1;
      const epoch = scanEpochRef.current;

      const rootKey = normalizePathKey(payload.workspace.rootPath);
      const nextEntries: Record<string, WorkspaceEntry[]> = {
        [rootKey]: payload.rootEntries,
      };

      const session = payload.session;
      const nextHidden = session ? session.showHiddenFiles : showHiddenRef.current;
      const nextSidebarVisible = session ? session.sidebarVisible : true;
      const nextSidebarWidth = session ? session.sidebarWidth : 260;

      const restoredPins = session?.pinnedFolders ?? [];
      const rawActiveView = session?.activeExplorerView ?? null;
      const restoredActiveView =
        rawActiveView &&
        restoredPins.some(
          (p) => normalizePathKey(p) === normalizePathKey(rawActiveView),
        )
          ? rawActiveView
          : null;

      const restoredRootExpanded = new Set<string>(
        session?.expandedFolders ?? [],
      );
      const restoredByView: Record<string, Set<string>> = {
        [ROOT_VIEW_KEY]: restoredRootExpanded,
      };
      if (session?.pinnedExpandedFolders) {
        for (const [pinPath, folders] of Object.entries(
          session.pinnedExpandedFolders,
        )) {
          restoredByView[normalizePathKey(pinPath)] = new Set(folders);
        }
      }

      setWorkspace(payload.workspace);
      setEntriesByDir(nextEntries);
      setExpandedByView(restoredByView);
      setPinnedFolders(restoredPins);
      setActiveExplorerView(restoredActiveView);
      setShowHiddenFiles(nextHidden);
      setSidebarVisible(nextSidebarVisible);
      setSidebarWidth(nextSidebarWidth);
      setRecentWorkspaces(payload.recentWorkspaces);
      setMissingWorkspacePath(null);
      setSelectedPath(restoredActiveView ?? payload.workspace.rootPath);
      setActivePanel("explorer");

      const dirsToHydrate = new Set<string>(restoredRootExpanded);
      if (restoredActiveView) {
        dirsToHydrate.add(restoredActiveView);
        const activePinExpanded =
          restoredByView[normalizePathKey(restoredActiveView)];
        if (activePinExpanded) {
          for (const d of activePinExpanded) dirsToHydrate.add(d);
        }
      }

      if (dirsToHydrate.size > 0) {
        const folderLoads = await Promise.allSettled(
          Array.from(dirsToHydrate).map(async (folderPath) => {
            const items = await listDirectory(
              payload.workspace.rootPath,
              folderPath,
              nextHidden,
            );
            return { folderPath, items };
          }),
        );

        if (scanEpochRef.current !== epoch) return;

        const hydratedDirs = new Set<string>();
        const hydratedEntries: Record<string, WorkspaceEntry[]> = {
          [rootKey]: payload.rootEntries,
        };
        for (const res of folderLoads) {
          if (res.status === "fulfilled") {
            hydratedDirs.add(normalizePathKey(res.value.folderPath));
            hydratedEntries[normalizePathKey(res.value.folderPath)] =
              res.value.items;
          }
        }
        setExpandedByView((prev) => {
          const next = { ...prev };
          const rootSet = new Set(
            Array.from(prev[ROOT_VIEW_KEY] ?? []).filter((d) =>
              hydratedDirs.has(normalizePathKey(d)),
            ),
          );
          next[ROOT_VIEW_KEY] = rootSet;
          if (restoredActiveView) {
            const avKey = normalizePathKey(restoredActiveView);
            if (next[avKey]) {
              next[avKey] = new Set(
                Array.from(next[avKey]).filter((d) =>
                  hydratedDirs.has(normalizePathKey(d)),
                ),
              );
            }
          }
          return next;
        });
        setEntriesByDir(hydratedEntries);
      }

      if (scanEpochRef.current === epoch) {
        await bridgeRef.current.onRestoreSession(session);
      }
    },
    [],
  );

  // Startup restoration
  useEffect(() => {
    let active = true;
    setIsRestoring(true);

    getStartupWorkspaceState()
      .then(async (startup) => {
        if (!active) return;

        if (startup.theme === "light" || startup.theme === "dark") {
          bridgeRef.current.onRestoreTheme(startup.theme);
        }
        setSidebarVisible(startup.sidebarVisible);
        setSidebarWidth(startup.sidebarWidth);
        setShowHiddenFiles(startup.showHiddenFiles);
        setRecentWorkspaces(startup.recentWorkspaces);
        setMissingWorkspacePath(startup.missingWorkspacePath);

        if (startup.opened) {
          await applyOpenedWorkspace(startup.opened);
        }
      })
      .catch((err: unknown) => {
        if (!active) return;
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to initialize workspace state.";
        bridgeRef.current.onWorkspaceNotice("error", msg);
      })
      .finally(() => {
        if (active) setIsRestoring(false);
      });

    return () => {
      active = false;
    };
  }, [applyOpenedWorkspace]);

  const loadDirectoryEntries = useCallback(
    async (
      rootPath: string,
      dirPath: string,
      includeHidden: boolean,
    ): Promise<WorkspaceEntry[] | null> => {
      const epoch = scanEpochRef.current;
      const dirKey = normalizePathKey(dirPath);

      setLoadingFolders((prev) => {
        const next = new Set(prev);
        next.add(dirKey);
        return next;
      });

      try {
        const entries = await listDirectory(rootPath, dirPath, includeHidden);
        if (
          scanEpochRef.current !== epoch ||
          workspaceRef.current?.rootPath !== rootPath
        ) {
          return null;
        }
        setEntriesByDir((prev) => ({
          ...prev,
          [dirKey]: entries,
        }));
        return entries;
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : `Unable to read folder '${dirPath}'.`;
        bridgeRef.current.onWorkspaceNotice("error", msg);
        return null;
      } finally {
        setLoadingFolders((prev) => {
          const next = new Set(prev);
          next.delete(dirKey);
          return next;
        });
      }
    },
    [],
  );

  // Subscribe to native watcher events
  useEffect(() => {
    let unlistenFs: (() => void) | null = null;
    let unlistenErr: (() => void) | null = null;

    onWorkspaceFsChanged((event: WorkspaceFsEvent) => {
      const activeWs = workspaceRef.current;
      if (
        !activeWs ||
        normalizePathKey(activeWs.rootPath) !==
          normalizePathKey(event.workspaceRoot)
      ) {
        return;
      }

      // Incrementally refresh only directories already loaded in the tree cache.
      const loadedKeys = new Set(Object.keys(entriesByDirRef.current));
      const dirsToRefresh = event.changedDirectories.filter((dir) =>
        loadedKeys.has(normalizePathKey(dir)),
      );

      for (const dir of dirsToRefresh) {
        void loadDirectoryEntries(
          activeWs.rootPath,
          dir,
          showHiddenRef.current,
        );
      }

      if (event.renamedPaths.length > 0) {
        for (const pair of event.renamedPaths) {
          setPinnedFolders((prev) =>
            prev.map((p) => replacePathPrefix(p, pair.fromPath, pair.toPath)),
          );
          setActiveExplorerView((prev) =>
            prev ? replacePathPrefix(prev, pair.fromPath, pair.toPath) : null,
          );
          setExpandedByView((prev) => {
            const next: Record<string, Set<string>> = {};
            for (const [k, folderSet] of Object.entries(prev)) {
              const newKey =
                k === ROOT_VIEW_KEY
                  ? ROOT_VIEW_KEY
                  : normalizePathKey(
                      replacePathPrefix(k, pair.fromPath, pair.toPath),
                    );
              const nextSet = new Set<string>();
              for (const f of folderSet) {
                nextSet.add(replacePathPrefix(f, pair.fromPath, pair.toPath));
              }
              next[newKey] = nextSet;
            }
            return next;
          });
        }
        bridgeRef.current.onExternalPathsRenamed(event.renamedPaths);
      }
      if (event.modifiedFiles.length > 0) {
        bridgeRef.current.onExternalFilesModified(event.modifiedFiles);
      }
      if (event.removedPaths.length > 0) {
        const activePin = activeExplorerViewRef.current;
        if (
          activePin &&
          event.removedPaths.some((del) =>
            isSameOrDescendantPath(activePin, del),
          )
        ) {
          setActiveExplorerView(null);
          bridgeRef.current.onWorkspaceNotice(
            "info",
            `Pinned folder '${extractBasename(activePin)}' was removed externally; switched back to Workspace Root.`,
          );
        }
        setPinnedFolders((prev) =>
          prev.filter(
            (p) =>
              !event.removedPaths.some((del) => isSameOrDescendantPath(p, del)),
          ),
        );
        setExpandedByView((prev) => {
          const next: Record<string, Set<string>> = {};
          for (const [k, folderSet] of Object.entries(prev)) {
            if (
              k !== ROOT_VIEW_KEY &&
              event.removedPaths.some((del) => isSameOrDescendantPath(k, del))
            ) {
              continue;
            }
            const filtered = new Set<string>();
            for (const f of folderSet) {
              if (
                !event.removedPaths.some((del) =>
                  isSameOrDescendantPath(f, del),
                )
              ) {
                filtered.add(f);
              }
            }
            next[k] = filtered;
          }
          return next;
        });
        bridgeRef.current.onExternalFilesRemoved(event.removedPaths);
      }
    })
      .then((fn) => {
        unlistenFs = fn;
      })
      .catch(() => {
        // Ignore in non-Tauri browser test environment
      });

    onWorkspaceWatcherError((msg) => {
      bridgeRef.current.onWorkspaceNotice("error", msg);
    })
      .then((fn) => {
        unlistenErr = fn;
      })
      .catch(() => {
        // Ignore in non-Tauri browser test environment
      });

    return () => {
      unlistenFs?.();
      unlistenErr?.();
    };
  }, [loadDirectoryEntries]);

  const openFolderFromDialog = useCallback(async (): Promise<boolean> => {
    try {
      const payload = await pickWorkspaceFolder();
      if (!payload) return false;
      await applyOpenedWorkspace(payload);
      return true;
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to open workspace folder.";
      bridgeRef.current.onWorkspaceNotice("error", msg);
      return false;
    }
  }, [applyOpenedWorkspace]);

  const openWorkspacePath = useCallback(
    async (path: string): Promise<boolean> => {
      try {
        const payload = await openWorkspaceIpc(path);
        await applyOpenedWorkspace(payload);
        return true;
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : `Failed to open workspace '${path}'.`;
        bridgeRef.current.onWorkspaceNotice("error", msg);
        return false;
      }
    },
    [applyOpenedWorkspace],
  );

  const closeWorkspace = useCallback(async () => {
    scanEpochRef.current += 1;
    try {
      await closeWorkspaceIpc();
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to close workspace.";
      bridgeRef.current.onWorkspaceNotice("error", msg);
    }
    setWorkspace(null);
    setEntriesByDir({});
    setExpandedByView({});
    setPinnedFolders([]);
    setActiveExplorerView(null);
    setSelectedPath(null);
  }, []);

  const removeRecentWorkspace = useCallback(async (rootPath: string) => {
    try {
      await removeRecentWorkspaceIpc(rootPath);
      setRecentWorkspaces((prev) =>
        prev.filter(
          (w) => normalizePathKey(w.rootPath) !== normalizePathKey(rootPath),
        ),
      );
      setMissingWorkspacePath((prev) =>
        prev && normalizePathKey(prev) === normalizePathKey(rootPath)
          ? null
          : prev,
      );
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : "Failed to remove recent workspace.";
      bridgeRef.current.onWorkspaceNotice("error", msg);
    }
  }, []);

  const toggleFolder = useCallback(
    async (dirPath: string) => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return;

      const isCurrentlyExpanded = expandedRef.current.has(dirPath);
      if (isCurrentlyExpanded) {
        updateActiveViewExpanded((prev) => {
          const next = new Set(prev);
          next.delete(dirPath);
          return next;
        });
        return;
      }

      updateActiveViewExpanded((prev) => {
        const next = new Set(prev);
        next.add(dirPath);
        return next;
      });

      const key = normalizePathKey(dirPath);
      if (!entriesByDirRef.current[key]) {
        await loadDirectoryEntries(
          activeWs.rootPath,
          dirPath,
          showHiddenRef.current,
        );
      }
    },
    [loadDirectoryEntries, updateActiveViewExpanded],
  );

  const expandFolder = useCallback(
    async (dirPath: string) => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return;
      updateActiveViewExpanded((prev) => {
        const next = new Set(prev);
        next.add(dirPath);
        return next;
      });
      const key = normalizePathKey(dirPath);
      if (!entriesByDirRef.current[key]) {
        await loadDirectoryEntries(
          activeWs.rootPath,
          dirPath,
          showHiddenRef.current,
        );
      }
    },
    [loadDirectoryEntries, updateActiveViewExpanded],
  );

  const collapseAllFolders = useCallback(() => {
    updateActiveViewExpanded(() => new Set());
  }, [updateActiveViewExpanded]);

  const selectExplorerView = useCallback(
    async (viewPath: string | null) => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return;

      if (viewPath === null) {
        setActiveExplorerView(null);
        setSelectedPath(activeWs.rootPath);
        return;
      }

      const matchingPin = pinnedFoldersRef.current.find(
        (p) => normalizePathKey(p) === normalizePathKey(viewPath),
      );
      if (!matchingPin) {
        setActiveExplorerView(null);
        return;
      }

      setActiveExplorerView(matchingPin);
      setSelectedPath(matchingPin);

      const dirKey = normalizePathKey(matchingPin);
      if (!entriesByDirRef.current[dirKey]) {
        const loaded = await loadDirectoryEntries(
          activeWs.rootPath,
          matchingPin,
          showHiddenRef.current,
        );
        if (loaded === null) {
          // Folder no longer valid on disk; remove stale pin cleanly
          setPinnedFolders((prev) =>
            prev.filter((p) => normalizePathKey(p) !== dirKey),
          );
          setActiveExplorerView((curr) =>
            curr && normalizePathKey(curr) === dirKey ? null : curr,
          );
        }
      }

      const viewExpanded = expandedByViewRef.current[dirKey];
      if (viewExpanded && viewExpanded.size > 0) {
        const missingDirs = Array.from(viewExpanded).filter(
          (d) => !entriesByDirRef.current[normalizePathKey(d)],
        );
        if (missingDirs.length > 0) {
          await Promise.allSettled(
            missingDirs.map((d) =>
              loadDirectoryEntries(activeWs.rootPath, d, showHiddenRef.current),
            ),
          );
        }
      }
    },
    [loadDirectoryEntries],
  );

  const pinFolder = useCallback(
    async (folderPath: string) => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return;

      const rootKey = normalizePathKey(activeWs.rootPath);
      const targetKey = normalizePathKey(folderPath);
      if (targetKey === rootKey) {
        setActiveExplorerView(null);
        return;
      }

      const existing = pinnedFoldersRef.current.find(
        (p) => normalizePathKey(p) === targetKey,
      );
      const canonicalPin = existing ?? folderPath;
      if (!existing) {
        setPinnedFolders((prev) => [...prev, canonicalPin]);
      }

      setActiveExplorerView(canonicalPin);
      setSelectedPath(canonicalPin);

      if (!entriesByDirRef.current[targetKey]) {
        const loaded = await loadDirectoryEntries(
          activeWs.rootPath,
          canonicalPin,
          showHiddenRef.current,
        );
        if (loaded === null && !existing) {
          setPinnedFolders((prev) =>
            prev.filter((p) => normalizePathKey(p) !== targetKey),
          );
          setActiveExplorerView(null);
        }
      }
    },
    [loadDirectoryEntries],
  );

  const unpinFolder = useCallback((folderPath: string) => {
    const targetKey = normalizePathKey(folderPath);
    setPinnedFolders((prev) =>
      prev.filter((p) => normalizePathKey(p) !== targetKey),
    );
    setExpandedByView((prev) => {
      if (!(targetKey in prev)) return prev;
      const next = { ...prev };
      delete next[targetKey];
      return next;
    });
    setActiveExplorerView((curr) =>
      curr && normalizePathKey(curr) === targetKey ? null : curr,
    );
  }, []);

  const refreshExplorer = useCallback(
    async (targetDir?: string) => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return;

      if (targetDir) {
        await loadDirectoryEntries(
          activeWs.rootPath,
          targetDir,
          showHiddenRef.current,
        );
        return;
      }

      const rootTarget = activeExplorerViewRef.current ?? activeWs.rootPath;
      const dirs = new Set<string>([activeWs.rootPath, rootTarget]);
      for (const expanded of expandedRef.current) {
        dirs.add(expanded);
      }
      await Promise.all(
        Array.from(dirs).map((dir) =>
          loadDirectoryEntries(activeWs.rootPath, dir, showHiddenRef.current),
        ),
      );
    },
    [loadDirectoryEntries],
  );

  const toggleShowHiddenFiles = useCallback(async () => {
    const next = !showHiddenRef.current;
    setShowHiddenFiles(next);
    void setAppPreference("show_hidden_files", String(next)).catch(() => {});

    const activeWs = workspaceRef.current;
    if (!activeWs) return;

    const dirs = new Set<string>([activeWs.rootPath]);
    for (const expanded of expandedRef.current) {
      dirs.add(expanded);
    }
    await Promise.all(
      Array.from(dirs).map((dir) =>
        loadDirectoryEntries(activeWs.rootPath, dir, next),
      ),
    );
  }, [loadDirectoryEntries]);

  const toggleSidebar = useCallback(() => {
    setSidebarVisible((prev) => {
      const next = !prev;
      void setAppPreference("sidebar_visible", String(next)).catch(() => {});
      return next;
    });
  }, []);

  const selectActivityPanel = useCallback((panel: ActivityPanel) => {
    setActivePanel((current) => {
      if (current === panel) {
        setSidebarVisible((vis) => {
          const next = !vis;
          void setAppPreference("sidebar_visible", String(next)).catch(() => {});
          return next;
        });
        return current;
      }
      setSidebarVisible(true);
      void setAppPreference("sidebar_visible", "true").catch(() => {});
      return panel;
    });
  }, []);

  const updateSidebarWidth = useCallback((width: number) => {
    const clamped = Math.max(180, Math.min(520, Math.round(width)));
    setSidebarWidth(clamped);
    void setAppPreference("sidebar_width", String(clamped)).catch(() => {});
  }, []);

  const createFile = useCallback(
    async (parentDir: string, name: string): Promise<WorkspaceEntry | null> => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return null;
      try {
        const entry = await createWorkspaceFile(
          activeWs.rootPath,
          parentDir,
          name,
        );
        await loadDirectoryEntries(
          activeWs.rootPath,
          parentDir,
          showHiddenRef.current,
        );
        updateActiveViewExpanded((prev) => new Set(prev).add(parentDir));
        setSelectedPath(entry.path);
        await bridgeRef.current.onOpenFileFromExplorer(entry.path, false);
        return entry;
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : `Failed to create '${name}'.`;
        bridgeRef.current.onWorkspaceNotice("error", msg);
        return null;
      }
    },
    [loadDirectoryEntries, updateActiveViewExpanded],
  );

  const createFolder = useCallback(
    async (parentDir: string, name: string): Promise<WorkspaceEntry | null> => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return null;
      try {
        const entry = await createWorkspaceFolder(
          activeWs.rootPath,
          parentDir,
          name,
        );
        await loadDirectoryEntries(
          activeWs.rootPath,
          parentDir,
          showHiddenRef.current,
        );
        updateActiveViewExpanded((prev) => {
          const next = new Set(prev);
          next.add(parentDir);
          next.add(entry.path);
          return next;
        });
        await loadDirectoryEntries(
          activeWs.rootPath,
          entry.path,
          showHiddenRef.current,
        );
        setSelectedPath(entry.path);
        return entry;
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : `Failed to create folder '${name}'.`;
        bridgeRef.current.onWorkspaceNotice("error", msg);
        return null;
      }
    },
    [loadDirectoryEntries, updateActiveViewExpanded],
  );

  const renameEntry = useCallback(
    async (
      sourcePath: string,
      newName: string,
    ): Promise<WorkspaceEntry | null> => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return null;
      try {
        const entry = await renameWorkspaceEntry(
          activeWs.rootPath,
          sourcePath,
          newName,
        );
        await loadDirectoryEntries(
          activeWs.rootPath,
          entry.parentPath,
          showHiddenRef.current,
        );

        // Reconcile pinned folders, active explorer view, and all per-view expanded sets.
        setPinnedFolders((prev) =>
          prev.map((p) => replacePathPrefix(p, sourcePath, entry.path)),
        );
        setActiveExplorerView((prev) =>
          prev ? replacePathPrefix(prev, sourcePath, entry.path) : null,
        );
        setExpandedByView((prev) => {
          const next: Record<string, Set<string>> = {};
          for (const [k, folderSet] of Object.entries(prev)) {
            const newKey =
              k === ROOT_VIEW_KEY
                ? ROOT_VIEW_KEY
                : normalizePathKey(replacePathPrefix(k, sourcePath, entry.path));
            const nextSet = new Set<string>();
            for (const folder of folderSet) {
              nextSet.add(replacePathPrefix(folder, sourcePath, entry.path));
            }
            next[newKey] = nextSet;
          }
          return next;
        });

        setSelectedPath(entry.path);
        bridgeRef.current.onExternalPathsRenamed([
          { fromPath: sourcePath, toPath: entry.path },
        ]);
        return entry;
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : `Failed to rename item.`;
        bridgeRef.current.onWorkspaceNotice("error", msg);
        return null;
      }
    },
    [loadDirectoryEntries],
  );

  const deleteEntryToTrash = useCallback(
    async (entry: WorkspaceEntry): Promise<boolean> => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return false;
      try {
        await deleteWorkspaceEntryToTrash(activeWs.rootPath, entry.path);
        await loadDirectoryEntries(
          activeWs.rootPath,
          entry.parentPath,
          showHiddenRef.current,
        );
        setPinnedFolders((prev) =>
          prev.filter((p) => !isSameOrDescendantPath(p, entry.path)),
        );
        setActiveExplorerView((prev) =>
          prev && isSameOrDescendantPath(prev, entry.path) ? null : prev,
        );
        setExpandedByView((prev) => {
          const next: Record<string, Set<string>> = {};
          for (const [k, folderSet] of Object.entries(prev)) {
            if (
              k !== ROOT_VIEW_KEY &&
              isSameOrDescendantPath(k, entry.path)
            ) {
              continue;
            }
            const filtered = new Set<string>();
            for (const folder of folderSet) {
              if (!isSameOrDescendantPath(folder, entry.path)) {
                filtered.add(folder);
              }
            }
            next[k] = filtered;
          }
          return next;
        });
        bridgeRef.current.onExternalFilesRemoved([entry.path]);
        return true;
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : `Failed to move '${entry.name}' to Trash.`;
        bridgeRef.current.onWorkspaceNotice("error", msg);
        return false;
      }
    },
    [loadDirectoryEntries],
  );

  const revealEntry = useCallback(async (targetPath: string) => {
    const activeWs = workspaceRef.current;
    if (!activeWs) return;
    try {
      await revealWorkspaceEntry(activeWs.rootPath, targetPath);
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Unable to reveal item.";
      bridgeRef.current.onWorkspaceNotice("error", msg);
    }
  }, []);

  const persistSession = useCallback(
    async (
      documents: readonly EditorDocument[],
      activeDocument: EditorDocument | null,
    ) => {
      const activeWs = workspaceRef.current;
      if (!activeWs) return;

      const openDocuments = documents
        .filter((doc) => doc.path !== null && doc.externalStatus !== "deleted")
        .map((doc, idx) => ({
          filePath: doc.path!,
          tabOrder: idx,
          isPreview: doc.isPreview,
          cursorLine: doc.cursorPosition.line,
          cursorColumn: doc.cursorPosition.column,
          scrollTop: doc.scrollTop,
          scrollLeft: doc.scrollLeft,
        }));

      const previewDoc = documents.find((doc) => doc.isPreview && doc.path);

      const pinnedExpandedFolders: Record<string, string[]> = {};
      for (const pin of pinnedFolders) {
        const set = expandedByView[normalizePathKey(pin)];
        if (set && set.size > 0) {
          pinnedExpandedFolders[pin] = Array.from(set);
        }
      }

      try {
        await saveWorkspaceSession({
          workspaceRoot: activeWs.rootPath,
          activeDocumentPath: activeDocument?.path ?? null,
          previewDocumentPath: previewDoc?.path ?? null,
          sidebarVisible,
          sidebarWidth,
          showHiddenFiles,
          openDocuments,
          expandedFolders: Array.from(
            expandedByView[ROOT_VIEW_KEY] ?? EMPTY_EXPANDED_SET,
          ),
          pinnedFolders,
          activeExplorerView,
          pinnedExpandedFolders,
        });
      } catch {
        // Non-fatal persistence failure should not disrupt editing
      }
    },
    [
      activeExplorerView,
      expandedByView,
      pinnedFolders,
      showHiddenFiles,
      sidebarVisible,
      sidebarWidth,
    ],
  );

  return {
    workspace,
    entriesByDir,
    expandedFolders,
    pinnedFolders,
    activeExplorerView,
    loadingFolders,
    showHiddenFiles,
    sidebarVisible,
    sidebarWidth,
    activePanel,
    recentWorkspaces,
    missingWorkspacePath,
    isRestoring,
    selectedPath,
    setSelectedPath,
    openFolderFromDialog,
    openWorkspacePath,
    closeWorkspace,
    removeRecentWorkspace,
    toggleFolder,
    expandFolder,
    collapseAllFolders,
    pinFolder,
    unpinFolder,
    selectExplorerView,
    refreshExplorer,
    toggleShowHiddenFiles,
    toggleSidebar,
    selectActivityPanel,
    updateSidebarWidth,
    createFile,
    createFolder,
    renameEntry,
    deleteEntryToTrash,
    revealEntry,
    persistSession,
  };
}

export async function loadRestorableSessionDocuments(
  session: WorkspaceSessionRecord,
) {
  const results = await Promise.allSettled(
    session.openDocuments.map(async (persisted) => {
      const file = await readFileFromPath(persisted.filePath);
      return {
        path: file.path,
        name: file.name || extractBasename(file.path),
        content: file.content,
        encoding: file.encoding,
        lineEnding: file.lineEnding,
        isUntitled: false,
        isPreview: persisted.isPreview,
        cursorPosition: {
          line: persisted.cursorLine,
          column: persisted.cursorColumn,
        },
        scrollTop: persisted.scrollTop,
        scrollLeft: persisted.scrollLeft,
      };
    }),
  );

  return results
    .filter(
      (
        res,
      ): res is PromiseFulfilledResult<
        Awaited<ReturnType<typeof readFileFromPath>> & {
          isUntitled: boolean;
          isPreview: boolean;
          cursorPosition: { line: number; column: number };
          scrollTop: number;
          scrollLeft: number;
        }
      > => res.status === "fulfilled",
    )
    .map((res) => res.value);
}

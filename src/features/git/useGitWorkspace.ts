import { useCallback, useEffect, useRef, useState } from "react";
import {
  gitAbortMerge,
  gitApplyHunk,
  gitCancelOperation,
  gitClone,
  gitCommit,
  gitCreateBranch,
  gitDeleteBranch,
  gitDiscardFile,
  gitFetch,
  gitGetCommitDetails,
  gitGetFileDiff,
  gitGetHistory,
  gitGetStatus,
  gitInitRepository,
  gitListBranches,
  gitLoadConflictFile,
  gitMergeBranch,
  gitPull,
  gitPush,
  gitSaveConflictResolution,
  gitStageAll,
  gitStageFile,
  gitSwitchBranch,
  gitUnstageAll,
  gitUnstageFile,
  onGitOperation,
  onGitOutput,
} from "@/services/git/gitService";
import type {
  ActiveGitSurface,
  GitBranchList,
  GitCommitDetails,
  GitCommitSummary,
  GitConflictFilePayload,
  GitDiffMode,
  GitDiffScope,
  GitFileDiffPayload,
  GitHistoryPage,
  GitMergeResult,
  GitOperationEvent,
  GitRepositoryStatus,
  GitSwitchBranchResult,
} from "@/services/git/gitTypes";
import type { OutputChannel, OutputLevel } from "@/services/terminal/terminalTypes";
import {
  getAppPreference,
  onWorkspaceFsChanged,
  setAppPreference,
} from "@/services/workspace/workspaceService";

interface UseGitWorkspaceOptions {
  workspaceRoot: string | null;
  onLog: (channel: OutputChannel, level: OutputLevel, message: string) => void;
  onNotify: (tone: "info" | "error", message: string) => void;
}

const HISTORY_PAGE_SIZE = 50;

export function useGitWorkspace({
  workspaceRoot,
  onLog,
  onNotify,
}: UseGitWorkspaceOptions) {
  const [status, setStatus] = useState<GitRepositoryStatus | null>(null);
  const [branches, setBranches] = useState<GitBranchList | null>(null);
  const [isLoadingStatus, setIsLoadingStatus] = useState(false);
  const [activeOperation, setActiveOperation] =
    useState<GitOperationEvent | null>(null);

  const [diffMode, setDiffModeState] = useState<GitDiffMode>("side-by-side");
  const [activeSurface, setActiveSurface] = useState<ActiveGitSurface | null>(
    null,
  );
  const [activeDiff, setActiveDiff] = useState<GitFileDiffPayload | null>(null);
  const [activeConflict, setActiveConflict] =
    useState<GitConflictFilePayload | null>(null);

  const [historyPage, setHistoryPage] = useState<GitHistoryPage>({
    commits: [],
    hasMore: false,
  });
  const [recentCommits, setRecentCommits] = useState<GitCommitSummary[]>([]);
  const [isLoadingHistory, setIsLoadingHistory] = useState(false);
  const [selectedCommitDetails, setSelectedCommitDetails] =
    useState<GitCommitDetails | null>(null);

  const [commitMessage, setCommitMessage] = useState("");
  const [isCommitting, setIsCommitting] = useState(false);

  const workspaceRef = useRef(workspaceRoot);
  workspaceRef.current = workspaceRoot;
  const activeSurfaceRef = useRef(activeSurface);
  activeSurfaceRef.current = activeSurface;
  const onLogRef = useRef(onLog);
  onLogRef.current = onLog;
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;
  const refreshTimerRef = useRef<number | null>(null);

  // Load persisted diff mode preference from SQLite once.
  useEffect(() => {
    getAppPreference("git_diff_mode")
      .then((saved) => {
        if (saved === "inline" || saved === "side-by-side") {
          setDiffModeState(saved);
        }
      })
      .catch(() => {});
  }, []);

  const setDiffMode = useCallback((mode: GitDiffMode) => {
    setDiffModeState(mode);
    void setAppPreference("git_diff_mode", mode).catch(() => {});
  }, []);

  const refreshStatus = useCallback(async () => {
    const root = workspaceRef.current;
    if (!root) {
      setStatus(null);
      setBranches(null);
      return;
    }

    setIsLoadingStatus(true);
    try {
      const next = await gitGetStatus(root);
      if (workspaceRef.current !== root || !next) return;
      setStatus(next);

      if (next.isRepository) {
        try {
          const [br, recent] = await Promise.all([
            gitListBranches(root),
            next.hasCommits ? gitGetHistory(root, 0, 12, null) : Promise.resolve(null),
          ]);
          if (workspaceRef.current === root) {
            setBranches(br);
            setRecentCommits(recent ? recent.commits : []);
          }
        } catch {
          // Non-fatal branch/commit preview issue
        }
      } else {
        setBranches(null);
        setRecentCommits([]);
      }

      // Refresh open diff surface if present so file edits/external changes stay synced.
      const curSurface = activeSurfaceRef.current;
      if (next.isRepository && curSurface?.kind === "diff") {
        try {
          const updatedDiff = await gitGetFileDiff(
            root,
            curSurface.filePath,
            curSurface.scope,
            curSurface.commitHash,
          );
          if (workspaceRef.current === root) {
            setActiveDiff(updatedDiff);
          }
        } catch {
          // Keep current view if diff temporarily unavailable
        }
      }
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to inspect Git status.";
      onLogRef.current("Git", "error", msg);
    } finally {
      setIsLoadingStatus(false);
    }
  }, []);

  const scheduleDebouncedRefresh = useCallback(() => {
    if (refreshTimerRef.current !== null) {
      window.clearTimeout(refreshTimerRef.current);
    }
    refreshTimerRef.current = window.setTimeout(() => {
      refreshTimerRef.current = null;
      void refreshStatus();
    }, 350);
  }, [refreshStatus]);

  // Reset and inspect whenever workspace root switches.
  useEffect(() => {
    setActiveSurface(null);
    setActiveDiff(null);
    setActiveConflict(null);
    setSelectedCommitDetails(null);
    setRecentCommits([]);
    setHistoryPage({ commits: [], hasMore: false });
    void refreshStatus();
  }, [workspaceRoot, refreshStatus]);

  // Hybrid status detection: filesystem watcher triggers + occasional background reconciliation.
  useEffect(() => {
    let unlistenFs: (() => void) | null = null;
    onWorkspaceFsChanged(() => {
      if (workspaceRef.current) {
        scheduleDebouncedRefresh();
      }
    })
      .then((fn) => {
        unlistenFs = fn;
      })
      .catch(() => {});

    const intervalId = window.setInterval(() => {
      if (workspaceRef.current && !activeOperation) {
        void refreshStatus();
      }
    }, 20000);

    return () => {
      unlistenFs?.();
      window.clearInterval(intervalId);
      if (refreshTimerRef.current !== null) {
        window.clearTimeout(refreshTimerRef.current);
        refreshTimerRef.current = null;
      }
    };
  }, [scheduleDebouncedRefresh, refreshStatus, activeOperation]);

  // Subscribe to async Git operation progress & Output log events.
  useEffect(() => {
    let unlistenOp: (() => void) | null = null;
    let unlistenOut: (() => void) | null = null;

    onGitOperation((evt) => {
      if (evt.status === "running") {
        setActiveOperation(evt);
        return;
      }
      setActiveOperation((cur) =>
        cur?.operationId === evt.operationId ? null : cur,
      );

      if (evt.status === "succeeded") {
        onNotifyRef.current("info", evt.message || `${evt.label} completed.`);
      } else if (evt.status === "cancelled") {
        onNotifyRef.current("info", evt.message || `${evt.label} cancelled.`);
      } else {
        onNotifyRef.current("error", evt.message || `${evt.label} failed.`);
      }
      void refreshStatus();
    })
      .then((fn) => {
        unlistenOp = fn;
      })
      .catch(() => {});

    onGitOutput((evt) => {
      onLogRef.current("Git", evt.level, evt.message);
    })
      .then((fn) => {
        unlistenOut = fn;
      })
      .catch(() => {});

    return () => {
      unlistenOp?.();
      unlistenOut?.();
    };
  }, [refreshStatus]);

  const initializeRepository = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      const next = await gitInitRepository(workspaceRoot);
      setStatus(next);
      onLogRef.current(
        "Git",
        "info",
        `Initialized Git repository at '${workspaceRoot}'.`,
      );
      onNotifyRef.current("info", "Git repository initialized.");
      await refreshStatus();
    } catch (err) {
      const msg =
        err instanceof Error
          ? err.message
          : "Failed to initialize Git repository.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot, refreshStatus]);

  const openDiff = useCallback(
    async (filePath: string, scope: GitDiffScope, commitHash?: string) => {
      if (!workspaceRoot) return;
      try {
        const payload = await gitGetFileDiff(
          workspaceRoot,
          filePath,
          scope,
          commitHash,
        );
        setActiveDiff(payload);
        setActiveSurface({ kind: "diff", filePath, scope, commitHash });
      } catch (err) {
        const msg = err instanceof Error ? err.message : "Failed to load diff.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot],
  );

  const openConflictEditor = useCallback(
    async (filePath: string) => {
      if (!workspaceRoot) return;
      try {
        const payload = await gitLoadConflictFile(workspaceRoot, filePath);
        setActiveConflict(payload);
        setActiveSurface({ kind: "merge", filePath });
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to load conflict file.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot],
  );

  const loadHistory = useCallback(
    async (
      reset = true,
      filterFilePath?: string | null,
      preferredCommitHash?: string | null,
    ) => {
      if (!workspaceRoot) return;
      setIsLoadingHistory(true);
      try {
        const skip = reset ? 0 : historyPage.commits.length;
        const page = await gitGetHistory(
          workspaceRoot,
          skip,
          HISTORY_PAGE_SIZE,
          filterFilePath,
        );
        setHistoryPage((prev) =>
          reset
            ? page
            : {
                commits: [...prev.commits, ...page.commits],
                hasMore: page.hasMore,
              },
        );
        const targetHash =
          preferredCommitHash ?? (reset ? page.commits[0]?.hash : undefined);
        if (targetHash) {
          const details = await gitGetCommitDetails(workspaceRoot, targetHash);
          setSelectedCommitDetails(details);
        } else if (reset) {
          setSelectedCommitDetails(null);
        }
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to load Git history.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      } finally {
        setIsLoadingHistory(false);
      }
    },
    [workspaceRoot, historyPage.commits.length],
  );

  const openHistory = useCallback(
    async (
      filterFilePath?: string | null,
      preferredCommitHash?: string | null,
    ) => {
      setActiveSurface({ kind: "history", filterFilePath: filterFilePath ?? null });
      await loadHistory(true, filterFilePath ?? null, preferredCommitHash);
    },
    [loadHistory],
  );

  const selectCommit = useCallback(
    async (hash: string) => {
      if (!workspaceRoot) return;
      try {
        const details = await gitGetCommitDetails(workspaceRoot, hash);
        setSelectedCommitDetails(details);
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to load commit details.";
        onLogRef.current("Git", "error", msg);
      }
    },
    [workspaceRoot],
  );

  const stageFile = useCallback(
    async (filePath: string) => {
      if (!workspaceRoot) return;
      try {
        await gitStageFile(workspaceRoot, filePath);
        await refreshStatus();
      } catch (err) {
        const msg = err instanceof Error ? err.message : "Failed to stage file.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const unstageFile = useCallback(
    async (filePath: string) => {
      if (!workspaceRoot) return;
      try {
        await gitUnstageFile(workspaceRoot, filePath);
        await refreshStatus();
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to unstage file.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const stageAll = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      await gitStageAll(workspaceRoot);
      await refreshStatus();
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Failed to stage all.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot, refreshStatus]);

  const unstageAll = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      await gitUnstageAll(workspaceRoot);
      await refreshStatus();
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to unstage all.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot, refreshStatus]);

  const discardFile = useCallback(
    async (filePath: string, isUntracked: boolean) => {
      if (!workspaceRoot) return;
      try {
        await gitDiscardFile(workspaceRoot, filePath, isUntracked);
        onLogRef.current(
          "Git",
          "info",
          isUntracked
            ? `Moved untracked file '${filePath}' to Trash.`
            : `Discarded changes in '${filePath}'.`,
        );
        await refreshStatus();
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to discard changes.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const applyHunk = useCallback(
    async (patch: string, reverse: boolean) => {
      if (!workspaceRoot) return;
      try {
        await gitApplyHunk(workspaceRoot, patch, reverse);
        await refreshStatus();
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to apply selected diff hunk.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const commit = useCallback(
    async (pushAfter = false): Promise<boolean> => {
      if (!workspaceRoot) return false;
      setIsCommitting(true);
      try {
        const res = await gitCommit(workspaceRoot, commitMessage);
        onLogRef.current(
          "Git",
          "info",
          `Committed ${res.hash ?? ""}: ${commitMessage.trim().split("\n")[0]}`,
        );
        setCommitMessage("");
        onNotifyRef.current(
          "info",
          res.hash ? `Committed ${res.hash}.` : "Commit created.",
        );
        await refreshStatus();
        if (pushAfter) {
          await gitPush(workspaceRoot);
        }
        return true;
      } catch (err) {
        // Preserve commit message on error (empty message / no staged / hook failure).
        const msg = err instanceof Error ? err.message : "Git commit failed.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
        return false;
      } finally {
        setIsCommitting(false);
      }
    },
    [workspaceRoot, commitMessage, refreshStatus],
  );

  const createBranch = useCallback(
    async (name: string, checkout = true) => {
      if (!workspaceRoot) return false;
      try {
        const msg = await gitCreateBranch(workspaceRoot, name, checkout);
        onLogRef.current("Git", "info", msg);
        onNotifyRef.current("info", msg);
        await refreshStatus();
        return true;
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to create branch.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
        return false;
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const switchBranch = useCallback(
    async (
      name: string,
      confirmDirty = false,
    ): Promise<GitSwitchBranchResult | null> => {
      if (!workspaceRoot) return null;
      try {
        const res = await gitSwitchBranch(workspaceRoot, name, confirmDirty);
        if (res.switched) {
          onLogRef.current("Git", "info", res.message);
          onNotifyRef.current("info", res.message);
          await refreshStatus();
        }
        return res;
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to switch branch.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
        return null;
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const deleteBranch = useCallback(
    async (name: string, force = false) => {
      if (!workspaceRoot) return;
      try {
        const msg = await gitDeleteBranch(workspaceRoot, name, force);
        onLogRef.current("Git", "info", msg);
        onNotifyRef.current("info", msg);
        await refreshStatus();
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to delete branch.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const mergeBranch = useCallback(
    async (name: string): Promise<GitMergeResult | null> => {
      if (!workspaceRoot) return null;
      try {
        const res = await gitMergeBranch(workspaceRoot, name);
        if (res.status === "blocked") {
          onNotifyRef.current("error", res.output);
          onLogRef.current("Git", "warn", res.output);
        } else if (res.status === "conflicts") {
          onLogRef.current(
            "Git",
            "warn",
            `Merge produced conflicts in ${res.conflicts.length} file(s).`,
          );
          onNotifyRef.current(
            "info",
            `Merge conflict(s) in ${res.conflicts.length} file(s). Resolve them in Source Control.`,
          );
          await refreshStatus();
          if (res.conflicts[0]) {
            await openConflictEditor(res.conflicts[0]);
          }
        } else {
          onLogRef.current("Git", "info", res.output || `Merged '${name}'.`);
          onNotifyRef.current("info", res.output || `Merged '${name}'.`);
          await refreshStatus();
        }
        return res;
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to merge branch.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
        return null;
      }
    },
    [workspaceRoot, refreshStatus, openConflictEditor],
  );

  const saveConflictResolution = useCallback(
    async (
      filePath: string,
      content: string,
      lineEnding: "LF" | "CRLF",
      markResolved: boolean,
    ) => {
      if (!workspaceRoot) return false;
      try {
        await gitSaveConflictResolution(
          workspaceRoot,
          filePath,
          content,
          lineEnding,
          markResolved,
        );
        if (markResolved) {
          onLogRef.current(
            "Git",
            "info",
            `Resolved and staged conflict file '${filePath}'.`,
          );
          onNotifyRef.current("info", `Marked '${filePath}' as resolved.`);
          setActiveSurface(null);
          setActiveConflict(null);
        } else {
          onNotifyRef.current("info", `Saved draft resolution for '${filePath}'.`);
        }
        await refreshStatus();
        return true;
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to save conflict resolution.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
        return false;
      }
    },
    [workspaceRoot, refreshStatus],
  );

  const abortActiveMerge = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      const msg = await gitAbortMerge(workspaceRoot);
      onLogRef.current("Git", "info", msg);
      onNotifyRef.current("info", msg);
      if (activeSurfaceRef.current?.kind === "merge") {
        setActiveSurface(null);
        setActiveConflict(null);
      }
      await refreshStatus();
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to abort merge.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot, refreshStatus]);

  const fetchRemote = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      await gitFetch(workspaceRoot);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Git fetch failed.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot]);

  const pullRemote = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      await gitPull(workspaceRoot);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Git pull failed.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot]);

  const pushRemote = useCallback(async () => {
    if (!workspaceRoot) return;
    try {
      await gitPush(workspaceRoot);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Git push failed.";
      onLogRef.current("Git", "error", msg);
      onNotifyRef.current("error", msg);
    }
  }, [workspaceRoot]);

  const cloneRepo = useCallback(
    async (url: string, parentDir: string, folderName?: string) => {
      try {
        await gitClone(url, parentDir, folderName);
      } catch (err) {
        const msg = err instanceof Error ? err.message : "Git clone failed.";
        onLogRef.current("Git", "error", msg);
        onNotifyRef.current("error", msg);
      }
    },
    [],
  );

  const cancelActiveOperation = useCallback(async () => {
    const target = activeOperation?.repoRoot ?? workspaceRoot;
    if (!target) return;
    try {
      await gitCancelOperation(target);
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to cancel Git operation.";
      onNotifyRef.current("error", msg);
    }
  }, [activeOperation, workspaceRoot]);

  return {
    status,
    branches,
    isLoadingStatus,
    activeOperation,
    diffMode,
    setDiffMode,
    activeSurface,
    setActiveSurface,
    activeDiff,
    activeConflict,
    recentCommits,
    historyPage,
    isLoadingHistory,
    selectedCommitDetails,
    commitMessage,
    setCommitMessage,
    isCommitting,
    refreshStatus,
    initializeRepository,
    openDiff,
    openConflictEditor,
    openHistory,
    loadHistory,
    selectCommit,
    stageFile,
    unstageFile,
    stageAll,
    unstageAll,
    discardFile,
    applyHunk,
    commit,
    createBranch,
    switchBranch,
    deleteBranch,
    mergeBranch,
    saveConflictResolution,
    abortActiveMerge,
    fetchRemote,
    pullRemote,
    pushRemote,
    cloneRepo,
    cancelActiveOperation,
  };
}

import { useCallback, useEffect, useRef, useState } from "react";
import {
  closeTerminalSession,
  createTerminalSession,
  listAvailableShells,
  loadTerminalWorkspaceState,
  onTerminalData,
  onTerminalExit,
  renameTerminalSession,
  resizeTerminalSession,
  restartTerminalSession,
  saveTerminalWorkspaceState,
  writeTerminalInput,
} from "@/services/terminal/terminalService";
import type {
  DiscoveredShell,
  OutputChannel,
  OutputLevel,
  TerminalSessionInfo,
} from "@/services/terminal/terminalTypes";

const GLOBAL_TERMINAL_SCOPE = "__global__";

export interface TerminalViewportHandle {
  write: (data: string) => void;
  clear: () => void;
  focus: () => void;
  getDimensions: () => { cols: number; rows: number } | null;
}

interface UseTerminalSessionsOptions {
  workspaceRoot: string | null;
  panelIsOpen: boolean;
  activePanelTab: string;
  onLog: (channel: OutputChannel, level: OutputLevel, message: string) => void;
  onNotice?: (tone: "info" | "error", message: string) => void;
}

export function useTerminalSessions({
  workspaceRoot,
  panelIsOpen,
  activePanelTab,
  onLog,
  onNotice,
}: UseTerminalSessionsOptions) {
  const scopeKey = workspaceRoot ?? GLOBAL_TERMINAL_SCOPE;

  const [shells, setShells] = useState<DiscoveredShell[]>([]);
  const [preferredShellId, setPreferredShellIdState] = useState<string | null>(
    null,
  );
  const [sessions, setSessions] = useState<TerminalSessionInfo[]>([]);
  const [activeSessionId, setActiveSessionId] = useState<string | null>(null);
  const [isRestoring, setIsRestoring] = useState<boolean>(true);

  const handlesRef = useRef<Map<string, TerminalViewportHandle>>(new Map());
  const pendingOutputRef = useRef<Map<string, string[]>>(new Map());
  const sessionIdsRef = useRef<Set<string>>(new Set());
  const onLogRef = useRef(onLog);
  onLogRef.current = onLog;
  const onNoticeRef = useRef(onNotice);
  onNoticeRef.current = onNotice;
  const scopeRef = useRef(scopeKey);
  scopeRef.current = scopeKey;

  useEffect(() => {
    sessionIdsRef.current = new Set(sessions.map((s) => s.id));
  }, [sessions]);

  // Discover available shells once on mount.
  useEffect(() => {
    let active = true;
    listAvailableShells(false)
      .then((list) => {
        if (!active || !Array.isArray(list)) return;
        setShells(list);
      })
      .catch(() => {
        // Non-Tauri unit test environment
      });
    return () => {
      active = false;
    };
  }, []);

  // Subscribe to backend PTY output & exit events.
  useEffect(() => {
    let unlistenData: (() => void) | null = null;
    let unlistenExit: (() => void) | null = null;

    onTerminalData((evt) => {
      const handle = handlesRef.current.get(evt.sessionId);
      if (handle) {
        handle.write(evt.data);
      } else {
        const queue = pendingOutputRef.current.get(evt.sessionId) ?? [];
        queue.push(evt.data);
        if (queue.length > 500) {
          queue.shift();
        }
        pendingOutputRef.current.set(evt.sessionId, queue);
      }
    })
      .then((fn) => {
        unlistenData = fn;
      })
      .catch(() => {});

    onTerminalExit((evt) => {
      setSessions((prev) =>
        prev.map((s) =>
          s.id === evt.sessionId
            ? { ...s, state: "exited", exitCode: evt.exitCode }
            : s,
        ),
      );
      onLogRef.current(
        "Terminal",
        evt.exitCode === 0 || evt.exitCode === null ? "info" : "warn",
        `Terminal session ${evt.sessionId} exited (code: ${evt.exitCode ?? "unknown"}).`,
      );
    })
      .then((fn) => {
        unlistenExit = fn;
      })
      .catch(() => {});

    return () => {
      unlistenData?.();
      unlistenExit?.();
    };
  }, []);

  // Restore persisted terminal metadata for current workspace scope and start fresh PTYs.
  useEffect(() => {
    let cancelled = false;
    setIsRestoring(true);

    const existingIds = Array.from(sessionIdsRef.current);
    for (const id of existingIds) {
      pendingOutputRef.current.delete(id);
      void closeTerminalSession(id).catch(() => {});
    }
    setSessions([]);
    setActiveSessionId(null);

    loadTerminalWorkspaceState(scopeKey)
      .then(async (saved) => {
        if (cancelled) return;
        if (!saved) {
          setPreferredShellIdState(null);
          return;
        }

        setPreferredShellIdState(saved.preferredShellId);
        if (saved.sessions.length === 0) {
          return;
        }

        const restored: TerminalSessionInfo[] = [];
        for (const item of saved.sessions) {
          if (cancelled) return;
          try {
            const spawned = await createTerminalSession({
              id: item.id,
              name: item.name,
              shellId: item.shellId,
              shellExecutable: item.shellExecutable,
              cwd: item.cwd,
              workspaceRoot: workspaceRoot ?? undefined,
              cols: 80,
              rows: 24,
            });
            if (spawned.notice) {
              onLogRef.current("Terminal", "warn", spawned.notice);
              onNoticeRef.current?.("info", spawned.notice);
            }
            restored.push(spawned);
          } catch (err) {
            const msg =
              err instanceof Error ? err.message : "Failed to restore terminal.";
            onLogRef.current("Terminal", "error", msg);
          }
        }

        if (cancelled) {
          for (const s of restored) {
            void closeTerminalSession(s.id).catch(() => {});
          }
          return;
        }

        setSessions(restored);
        const preferredActive =
          saved.activeTerminalId &&
          restored.some((s) => s.id === saved.activeTerminalId)
            ? saved.activeTerminalId
            : (restored[0]?.id ?? null);
        setActiveSessionId(preferredActive);
      })
      .catch(() => {
        // Non-Tauri unit test environment
      })
      .finally(() => {
        if (!cancelled) {
          setIsRestoring(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [scopeKey, workspaceRoot]);

  // Persist terminal session metadata (never live PIDs or output) debounced to SQLite.
  useEffect(() => {
    if (isRestoring) return;
    const timer = window.setTimeout(() => {
      void saveTerminalWorkspaceState({
        scopeKey,
        activeTerminalId: activeSessionId,
        preferredShellId,
        sessions: sessions.map((s, idx) => ({
          id: s.id,
          tabOrder: idx,
          name: s.name,
          shellId: s.shellId,
          shellExecutable: s.shellExecutable,
          cwd: s.cwd,
          createdAt: s.createdAt,
        })),
      }).catch(() => {});
    }, 280);
    return () => {
      window.clearTimeout(timer);
    };
  }, [isRestoring, scopeKey, activeSessionId, preferredShellId, sessions]);

  const createSession = useCallback(
    async (explicitShellId?: string) => {
      const targetShell = explicitShellId ?? preferredShellId ?? undefined;
      try {
        const info = await createTerminalSession({
          shellId: targetShell,
          cwd: workspaceRoot ?? undefined,
          workspaceRoot: workspaceRoot ?? undefined,
          cols: 80,
          rows: 24,
        });
        if (info.notice) {
          onLogRef.current("Terminal", "warn", info.notice);
          onNoticeRef.current?.("info", info.notice);
        }
        setSessions((prev) => [...prev, info]);
        setActiveSessionId(info.id);
        return info;
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to start integrated terminal.";
        onLogRef.current("Terminal", "error", msg);
        onNoticeRef.current?.("error", msg);
        return null;
      }
    },
    [preferredShellId, workspaceRoot],
  );

  // Auto-open an initial terminal session if user opens the Terminal tab with none active.
  useEffect(() => {
    if (
      !isRestoring &&
      panelIsOpen &&
      activePanelTab === "terminal" &&
      sessions.length === 0
    ) {
      void createSession();
    }
  }, [isRestoring, panelIsOpen, activePanelTab, sessions.length, createSession]);

  const registerViewport = useCallback(
    (sessionId: string, handle: TerminalViewportHandle | null) => {
      if (handle) {
        handlesRef.current.set(sessionId, handle);
        const queued = pendingOutputRef.current.get(sessionId);
        if (queued && queued.length > 0) {
          for (const chunk of queued) {
            handle.write(chunk);
          }
          pendingOutputRef.current.delete(sessionId);
        }
      } else {
        handlesRef.current.delete(sessionId);
      }
    },
    [],
  );

  const sendInput = useCallback((sessionId: string, data: string) => {
    void writeTerminalInput(sessionId, data).catch(() => {});
  }, []);

  const resize = useCallback(
    (sessionId: string, cols: number, rows: number) => {
      void resizeTerminalSession(sessionId, cols, rows).catch(() => {});
    },
    [],
  );

  const renameSession = useCallback(async (sessionId: string, name: string) => {
    const trimmed = name.trim();
    if (!trimmed) return;
    setSessions((prev) =>
      prev.map((s) => (s.id === sessionId ? { ...s, name: trimmed } : s)),
    );
    try {
      await renameTerminalSession(sessionId, trimmed);
    } catch {
      // Fallback if session already exited cleanly in map
    }
  }, []);

  const closeSession = useCallback(async (sessionId: string) => {
    pendingOutputRef.current.delete(sessionId);
    handlesRef.current.delete(sessionId);

    setSessions((prev) => {
      const idx = prev.findIndex((s) => s.id === sessionId);
      if (idx === -1) return prev;
      const remaining = prev.filter((s) => s.id !== sessionId);
      setActiveSessionId((curActive) => {
        if (curActive !== sessionId) return curActive;
        if (remaining.length === 0) return null;
        return remaining[Math.min(idx, remaining.length - 1)]?.id ?? null;
      });
      return remaining;
    });

    try {
      await closeTerminalSession(sessionId);
    } catch {
      // Already terminated
    }
  }, []);

  const clearTerminal = useCallback((sessionId: string) => {
    const handle = handlesRef.current.get(sessionId);
    handle?.clear();
    handle?.focus();
  }, []);

  const restartSession = useCallback(
    async (sessionId: string) => {
      const handle = handlesRef.current.get(sessionId);
      const dims = handle?.getDimensions();
      handle?.clear();
      try {
        const updated = await restartTerminalSession(
          sessionId,
          workspaceRoot ?? undefined,
          dims?.cols ?? 80,
          dims?.rows ?? 24,
        );
        setSessions((prev) =>
          prev.map((s) => (s.id === sessionId ? updated : s)),
        );
        setActiveSessionId(sessionId);
        handle?.focus();
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed to restart terminal.";
        onLogRef.current("Terminal", "error", msg);
        onNoticeRef.current?.("error", msg);
      }
    },
    [workspaceRoot],
  );

  const setPreferredShell = useCallback(
    (shellId: string | null) => {
      setPreferredShellIdState(shellId);
      const chosen = shells.find((s) => s.id === shellId);
      if (chosen) {
        onLogRef.current(
          "Terminal",
          "info",
          `Default terminal shell preference set to ${chosen.name}.`,
        );
      }
    },
    [shells],
  );

  return {
    shells,
    preferredShellId,
    sessions,
    activeSessionId,
    setActiveSessionId,
    setPreferredShell,
    createSession,
    closeSession,
    renameSession,
    restartSession,
    clearTerminal,
    sendInput,
    resize,
    registerViewport,
  };
}

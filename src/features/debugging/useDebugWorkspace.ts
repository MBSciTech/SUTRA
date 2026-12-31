import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { normalizePathKey } from "@/features/editor/state/editorReducer";
import {
  continueDebugSession,
  discoverDebugAdapters,
  evaluateDebugExpression,
  getDebugScopes,
  getDebugStackTrace,
  getDebugThreads,
  getDebugVariables,
  onDapContinued,
  onDapOutput,
  onDapStatus,
  onDapStopped,
  onDapTerminated,
  pauseDebugSession,
  setDebugBreakpoints,
  startDebugSession,
  stepInDebugSession,
  stepOutDebugSession,
  stepOverDebugSession,
  stopDebugSession,
  updateDebugAdapterConfig,
} from "@/services/debugging/dapService";
import type {
  DapAdapterDiscoveryInfo,
  DapAdapterUserConfig,
  DapBreakpointEntry,
  DapBreakpointSpec,
  DapConsoleEntry,
  DapLaunchConfig,
  DapScope,
  DapSessionStatus,
  DapStackFrame,
  DapThread,
  DapVariable,
  DapWatchEntry,
} from "@/services/debugging/dapTypes";

const MAX_CONSOLE_ENTRIES = 500;

function inferAdapterForPath(filePath: string | null): string {
  if (!filePath) return "python";
  const lower = filePath.toLowerCase();
  if (
    lower.endsWith(".js") ||
    lower.endsWith(".ts") ||
    lower.endsWith(".jsx") ||
    lower.endsWith(".tsx") ||
    lower.endsWith(".mjs")
  ) {
    return "node";
  }
  if (
    lower.endsWith(".rs") ||
    lower.endsWith(".c") ||
    lower.endsWith(".cpp") ||
    lower.endsWith(".cc")
  ) {
    return "lldb";
  }
  return "python";
}

function buildWorkspaceKey(workspaceRoot: string | null): string {
  if (!workspaceRoot) return "__global__";
  const trimmed = workspaceRoot.trim().replace(/\\/g, "/");
  return trimmed.toLowerCase();
}

export function useDebugWorkspace(params: {
  workspaceRoot: string | null;
  activeFilePath: string | null;
  onJumpToLocation: (
    filePath: string,
    line: number,
    column?: number,
  ) => Promise<void> | void;
  onOpenDebugConsole?: () => void;
  onNotify?: (tone: "error" | "info", message: string) => void;
}) {
  const {
    workspaceRoot,
    activeFilePath,
    onJumpToLocation,
    onOpenDebugConsole,
    onNotify,
  } = params;

  const [adapters, setAdapters] = useState<DapAdapterDiscoveryInfo[]>([]);
  const [breakpointsByKey, setBreakpointsByKey] = useState<
    Record<string, DapBreakpointEntry[]>
  >({});
  const [launchConfig, setLaunchConfig] = useState<DapLaunchConfig>({
    sessionName: "Current File",
    adapterId: "python",
    request: "launch",
    program: null,
    args: [],
    cwd: null,
    stopOnEntry: false,
    host: null,
    port: null,
  });

  const [status, setStatus] = useState<DapSessionStatus>("idle");
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [stoppedReason, setStoppedReason] = useState<string | null>(null);

  const [threads, setThreads] = useState<DapThread[]>([]);
  const [activeThreadId, setActiveThreadId] = useState<number | null>(null);
  const [stackFrames, setStackFrames] = useState<DapStackFrame[]>([]);
  const [activeFrameId, setActiveFrameId] = useState<number | null>(null);
  const [scopes, setScopes] = useState<DapScope[]>([]);
  const [variablesByRef, setVariablesByRef] = useState<
    Record<number, DapVariable[]>
  >({});
  const [watches, setWatches] = useState<DapWatchEntry[]>([]);
  const [consoleEntries, setConsoleEntries] = useState<DapConsoleEntry[]>([]);
  const [activeExecutionLocation, setActiveExecutionLocation] = useState<{
    path: string;
    line: number;
    column: number;
  } | null>(null);

  const wsRef = useRef(workspaceRoot);
  wsRef.current = workspaceRoot;
  const activeFrameRef = useRef(activeFrameId);
  activeFrameRef.current = activeFrameId;
  const watchesRef = useRef(watches);
  watchesRef.current = watches;
  const onJumpRef = useRef(onJumpToLocation);
  onJumpRef.current = onJumpToLocation;

  const expectedWsKey = useMemo(
    () => buildWorkspaceKey(workspaceRoot),
    [workspaceRoot],
  );

  const appendConsole = useCallback(
    (category: DapConsoleEntry["category"], text: string) => {
      setConsoleEntries((prev) => {
        const entry: DapConsoleEntry = {
          id: `dbglog-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
          category,
          text,
          timestampMs: Date.now(),
        };
        const next = [...prev, entry];
        return next.length > MAX_CONSOLE_ENTRIES
          ? next.slice(next.length - MAX_CONSOLE_ENTRIES)
          : next;
      });
    },
    [],
  );

  const refreshAdapters = useCallback(async () => {
    try {
      const found = await discoverDebugAdapters(workspaceRoot);
      if (Array.isArray(found)) {
        setAdapters(found);
      }
    } catch {
      // ignore if command unavailable in older mocks
    }
  }, [workspaceRoot]);

  useEffect(() => {
    void refreshAdapters();
  }, [refreshAdapters]);

  // Keep default launch program aligned when user has not pinned a custom path
  useEffect(() => {
    setLaunchConfig((prev) => {
      if (prev.program && prev.sessionName !== "Current File") {
        return prev;
      }
      return {
        ...prev,
        adapterId: activeFilePath
          ? inferAdapterForPath(activeFilePath)
          : prev.adapterId,
        program: activeFilePath ?? prev.program,
        cwd: prev.cwd ?? workspaceRoot,
      };
    });
  }, [activeFilePath, workspaceRoot]);

  const evaluateWatchesForFrame = useCallback(
    async (frameId: number | null) => {
      const currentWatches = watchesRef.current;
      if (currentWatches.length === 0) return;
      const updated = await Promise.all(
        currentWatches.map(async (w) => {
          try {
            const res = await evaluateDebugExpression(
              wsRef.current,
              w.expression,
              frameId,
              "watch",
            );
            return {
              ...w,
              value: res.result,
              type: res.type,
              error: null,
            };
          } catch (err) {
            return {
              ...w,
              value: null,
              type: null,
              error: err instanceof Error ? err.message : String(err),
            };
          }
        }),
      );
      setWatches(updated);
    },
    [],
  );

  const selectFrame = useCallback(
    async (frame: DapStackFrame) => {
      setActiveFrameId(frame.id);
      setVariablesByRef({});
      if (frame.sourcePath) {
        setActiveExecutionLocation({
          path: frame.sourcePath,
          line: frame.line,
          column: frame.column,
        });
        await onJumpRef.current(frame.sourcePath, frame.line, frame.column);
      }
      try {
        const fetchedScopes = await getDebugScopes(wsRef.current, frame.id);
        setScopes(fetchedScopes);
        const topVars: Record<number, DapVariable[]> = {};
        for (const sc of fetchedScopes) {
          if (!sc.expensive && sc.variablesReference > 0) {
            const vars = await getDebugVariables(
              wsRef.current,
              sc.variablesReference,
            ).catch(() => []);
            topVars[sc.variablesReference] = vars;
          }
        }
        setVariablesByRef(topVars);
        await evaluateWatchesForFrame(frame.id);
      } catch {
        // Ignore transient stop/continue transitions
      }
    },
    [evaluateWatchesForFrame],
  );

  const loadStoppedState = useCallback(
    async (preferredThreadId: number | null) => {
      try {
        const threadList = await getDebugThreads(wsRef.current);
        setThreads(threadList);
        const tid = preferredThreadId ?? threadList[0]?.id ?? null;
        setActiveThreadId(tid);
        if (tid === null) return;
        const frames = await getDebugStackTrace(wsRef.current, tid, 50);
        setStackFrames(frames);
        const top = frames[0];
        if (top) {
          await selectFrame(top);
        }
      } catch {
        // Ignore if session resumed or exited
      }
    },
    [selectFrame],
  );

  useEffect(() => {
    const unsubs: Array<() => void> = [];

    void onDapStatus((ev) => {
      if (
        ev.workspaceKey !== expectedWsKey &&
        ev.workspaceKey !== "__global__"
      ) {
        return;
      }
      setSessionId(ev.sessionId);
      setStatus((ev.status as DapSessionStatus) ?? "idle");
      setStatusMessage(ev.message);
      if (ev.status === "running") {
        setActiveExecutionLocation(null);
        setStoppedReason(null);
      }
    }).then((u) => unsubs.push(u));

    void onDapStopped((ev) => {
      if (
        ev.workspaceKey !== expectedWsKey &&
        ev.workspaceKey !== "__global__"
      ) {
        return;
      }
      setStatus("paused");
      setStoppedReason(ev.description ?? ev.reason);
      void loadStoppedState(ev.threadId);
    }).then((u) => unsubs.push(u));

    void onDapContinued((ev) => {
      if (
        ev.workspaceKey !== expectedWsKey &&
        ev.workspaceKey !== "__global__"
      ) {
        return;
      }
      setStatus("running");
      setStoppedReason(null);
      setActiveExecutionLocation(null);
      setStackFrames([]);
      setScopes([]);
      setVariablesByRef({});
    }).then((u) => unsubs.push(u));

    void onDapOutput((ev) => {
      if (
        ev.workspaceKey !== expectedWsKey &&
        ev.workspaceKey !== "__global__"
      ) {
        return;
      }
      appendConsole(ev.category, ev.output);
    }).then((u) => unsubs.push(u));

    void onDapTerminated((ev) => {
      if (
        ev.workspaceKey !== expectedWsKey &&
        ev.workspaceKey !== "__global__"
      ) {
        return;
      }
      setStatus("stopped");
      setStatusMessage("Debug session ended");
      setStoppedReason(null);
      setActiveExecutionLocation(null);
      setThreads([]);
      setActiveThreadId(null);
      setStackFrames([]);
      setActiveFrameId(null);
      setScopes([]);
      setVariablesByRef({});
    }).then((u) => unsubs.push(u));

    return () => {
      for (const u of unsubs) {
        try {
          u();
        } catch {
          // ignore
        }
      }
    };
  }, [appendConsole, expectedWsKey, loadStoppedState]);

  const syncFileBreakpointsIfActive = useCallback(
    async (filePath: string, entries: DapBreakpointEntry[]) => {
      if (status !== "running" && status !== "paused" && status !== "starting") {
        return;
      }
      const key = normalizePathKey(filePath);
      const specs: DapBreakpointSpec[] = entries
        .filter((b) => b.enabled)
        .map((b) => ({
          line: b.line,
          condition: b.condition ?? null,
          hitCondition: b.hitCondition ?? null,
          logMessage: b.logMessage ?? null,
        }));
      try {
        const results = await setDebugBreakpoints(workspaceRoot, filePath, specs);
        setBreakpointsByKey((prev) => {
          const list = prev[key] ?? [];
          let rIdx = 0;
          const updated = list.map((bp) => {
            if (!bp.enabled) return bp;
            const res = results[rIdx++];
            if (!res) return bp;
            return {
              ...bp,
              line: res.line ?? bp.line,
              verified: res.verified,
              message: res.message,
            };
          });
          return { ...prev, [key]: updated };
        });
      } catch {
        // Ignore if session ended
      }
    },
    [status, workspaceRoot],
  );

  const toggleBreakpoint = useCallback(
    (filePath: string, line: number) => {
      const key = normalizePathKey(filePath);
      let nextEntries: DapBreakpointEntry[] = [];
      setBreakpointsByKey((prev) => {
        const list = prev[key] ?? [];
        const exists = list.some((b) => b.line === line);
        nextEntries = exists
          ? list.filter((b) => b.line !== line)
          : [
              ...list,
              {
                id: `bp-${key}-${line}`,
                path: filePath,
                line,
                enabled: true,
                verified: true,
              },
            ].sort((a, b) => a.line - b.line);
        return { ...prev, [key]: nextEntries };
      });
      void syncFileBreakpointsIfActive(filePath, nextEntries);
    },
    [syncFileBreakpointsIfActive],
  );

  const removeBreakpoint = useCallback(
    (filePath: string, line: number) => {
      const key = normalizePathKey(filePath);
      let nextEntries: DapBreakpointEntry[] = [];
      setBreakpointsByKey((prev) => {
        const list = prev[key] ?? [];
        nextEntries = list.filter((b) => b.line !== line);
        return { ...prev, [key]: nextEntries };
      });
      void syncFileBreakpointsIfActive(filePath, nextEntries);
    },
    [syncFileBreakpointsIfActive],
  );

  const toggleBreakpointEnabled = useCallback(
    (filePath: string, line: number) => {
      const key = normalizePathKey(filePath);
      let nextEntries: DapBreakpointEntry[] = [];
      setBreakpointsByKey((prev) => {
        const list = prev[key] ?? [];
        nextEntries = list.map((b) =>
          b.line === line ? { ...b, enabled: !b.enabled } : b,
        );
        return { ...prev, [key]: nextEntries };
      });
      void syncFileBreakpointsIfActive(filePath, nextEntries);
    },
    [syncFileBreakpointsIfActive],
  );

  const allBreakpoints = useMemo(
    () =>
      Object.values(breakpointsByKey)
        .flat()
        .sort((a, b) =>
          a.path === b.path ? a.line - b.line : a.path.localeCompare(b.path),
        ),
    [breakpointsByKey],
  );

  const getBreakpointsForPath = useCallback(
    (filePath: string | null): DapBreakpointEntry[] => {
      if (!filePath) return [];
      return breakpointsByKey[normalizePathKey(filePath)] ?? [];
    },
    [breakpointsByKey],
  );

  const startDebugging = useCallback(
    async (overrideCfg?: Partial<DapLaunchConfig>) => {
      const cfg: DapLaunchConfig = {
        ...launchConfig,
        ...overrideCfg,
        program:
          overrideCfg?.program !== undefined
            ? overrideCfg.program
            : (launchConfig.program ?? activeFilePath),
        cwd: overrideCfg?.cwd ?? launchConfig.cwd ?? workspaceRoot,
      };
      const groupedSpecs: Record<string, DapBreakpointSpec[]> = {};
      for (const bp of allBreakpoints) {
        if (!bp.enabled) continue;
        const arr = groupedSpecs[bp.path] ?? [];
        arr.push({
          line: bp.line,
          condition: bp.condition ?? null,
          hitCondition: bp.hitCondition ?? null,
          logMessage: bp.logMessage ?? null,
        });
        groupedSpecs[bp.path] = arr;
      }

      setStatus("starting");
      setStatusMessage(`Starting ${cfg.adapterId} debugger...`);
      setConsoleEntries([]);
      onOpenDebugConsole?.();
      appendConsole(
        "console",
        `Starting ${cfg.adapterId} (${cfg.request}) on ${cfg.program ?? cfg.host ?? "target"}...\n`,
      );

      try {
        const sid = await startDebugSession(workspaceRoot, cfg, groupedSpecs);
        setSessionId(sid);
        setStatus("running");
        setStatusMessage("Debug session running");
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Failed starting debug session.";
        setStatus("error");
        setStatusMessage(msg);
        appendConsole("error", `${msg}\n`);
        onNotify?.("error", msg);
      }
    },
    [
      activeFilePath,
      allBreakpoints,
      appendConsole,
      launchConfig,
      onNotify,
      onOpenDebugConsole,
      workspaceRoot,
    ],
  );

  const stopDebugging = useCallback(async () => {
    try {
      await stopDebugSession(workspaceRoot);
      setStatus("stopped");
      setActiveExecutionLocation(null);
      setStoppedReason(null);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed stopping debug session.",
      );
    }
  }, [onNotify, workspaceRoot]);

  const currentThreadId = activeThreadId ?? threads[0]?.id ?? 1;

  const continueRun = useCallback(async () => {
    try {
      await continueDebugSession(workspaceRoot, currentThreadId);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed continuing execution.",
      );
    }
  }, [currentThreadId, onNotify, workspaceRoot]);

  const stepOver = useCallback(async () => {
    try {
      await stepOverDebugSession(workspaceRoot, currentThreadId);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed stepping over.",
      );
    }
  }, [currentThreadId, onNotify, workspaceRoot]);

  const stepIn = useCallback(async () => {
    try {
      await stepInDebugSession(workspaceRoot, currentThreadId);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed stepping in.",
      );
    }
  }, [currentThreadId, onNotify, workspaceRoot]);

  const stepOut = useCallback(async () => {
    try {
      await stepOutDebugSession(workspaceRoot, currentThreadId);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed stepping out.",
      );
    }
  }, [currentThreadId, onNotify, workspaceRoot]);

  const pauseRun = useCallback(async () => {
    try {
      await pauseDebugSession(workspaceRoot, currentThreadId);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed pausing execution.",
      );
    }
  }, [currentThreadId, onNotify, workspaceRoot]);

  const expandVariable = useCallback(
    async (variablesReference: number) => {
      if (variablesReference <= 0 || variablesByRef[variablesReference]) return;
      try {
        const children = await getDebugVariables(
          workspaceRoot,
          variablesReference,
        );
        setVariablesByRef((prev) => ({
          ...prev,
          [variablesReference]: children,
        }));
      } catch {
        // ignore if resumed
      }
    },
    [variablesByRef, workspaceRoot],
  );

  const evaluateInConsole = useCallback(
    async (expression: string) => {
      const trimmed = expression.trim();
      if (!trimmed) return;
      appendConsole("eval-input", `> ${trimmed}\n`);
      try {
        const res = await evaluateDebugExpression(
          workspaceRoot,
          trimmed,
          activeFrameRef.current,
          "repl",
        );
        appendConsole(
          "eval-result",
          `${res.result}${res.type ? ` (${res.type})` : ""}\n`,
        );
      } catch (err) {
        appendConsole(
          "error",
          `${err instanceof Error ? err.message : String(err)}\n`,
        );
      }
    },
    [appendConsole, workspaceRoot],
  );

  const addWatch = useCallback(
    async (expression: string) => {
      const trimmed = expression.trim();
      if (!trimmed) return;
      const entry: DapWatchEntry = {
        id: `watch-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        expression: trimmed,
        value: null,
        type: null,
        error: null,
      };
      setWatches((prev) => [...prev, entry]);
      if (status === "paused") {
        try {
          const res = await evaluateDebugExpression(
            workspaceRoot,
            trimmed,
            activeFrameRef.current,
            "watch",
          );
          setWatches((prev) =>
            prev.map((w) =>
              w.id === entry.id
                ? { ...w, value: res.result, type: res.type, error: null }
                : w,
            ),
          );
        } catch (err) {
          setWatches((prev) =>
            prev.map((w) =>
              w.id === entry.id
                ? {
                    ...w,
                    error: err instanceof Error ? err.message : String(err),
                  }
                : w,
            ),
          );
        }
      }
    },
    [status, workspaceRoot],
  );

  const removeWatch = useCallback((id: string) => {
    setWatches((prev) => prev.filter((w) => w.id !== id));
  }, []);

  const updateAdapterConfig = useCallback(
    async (adapterId: string, config: DapAdapterUserConfig) => {
      try {
        await updateDebugAdapterConfig(adapterId, config);
        await refreshAdapters();
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed saving adapter config.",
        );
      }
    },
    [onNotify, refreshAdapters],
  );

  const isSessionActive =
    status === "starting" || status === "running" || status === "paused";

  return {
    adapters,
    launchConfig,
    setLaunchConfig,
    status,
    isSessionActive,
    sessionId,
    statusMessage,
    stoppedReason,
    threads,
    activeThreadId,
    setActiveThreadId,
    stackFrames,
    activeFrameId,
    scopes,
    variablesByRef,
    watches,
    allBreakpoints,
    getBreakpointsForPath,
    consoleEntries,
    activeExecutionLocation,
    refreshAdapters,
    updateAdapterConfig,
    toggleBreakpoint,
    removeBreakpoint,
    toggleBreakpointEnabled,
    startDebugging,
    stopDebugging,
    continueRun,
    stepOver,
    stepIn,
    stepOut,
    pauseRun,
    selectFrame,
    expandVariable,
    evaluateInConsole,
    addWatch,
    removeWatch,
    clearConsole: () => setConsoleEntries([]),
  };
}

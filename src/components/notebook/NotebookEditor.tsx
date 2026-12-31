import {
  AlertTriangle,
  Cloud,
  Cpu,
  Eraser,
  FileCode2,
  FileText,
  FolderSync,
  Play,
  PlayCircle,
  Plus,
  RefreshCw,
  RotateCcw,
  Square,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AutoSyncStatusPill,
  type AutoSyncUiState,
} from "@/components/notebook/AutoSyncStatusPill";
import { NotebookCell } from "@/components/notebook/NotebookCell";
import {
  RemoteApprovalDialog,
  type ApprovalDecision,
} from "@/components/notebook/RemoteApprovalDialog";
import { RemoteConnectionDialog } from "@/components/notebook/RemoteConnectionDialog";
import { RemoteSyncPanel } from "@/components/notebook/RemoteSyncPanel";
import {
  createNewCell,
  duplicateCell,
  extractNotebookLanguage,
  parseNotebookJson,
  serializeNotebookJson,
  type NotebookCellType,
  type NotebookDocumentModel,
} from "@/features/notebook/notebookFormat";
import type {
  PreparedExecutionResult,
  RemoteArtifactSnapshotEntry,
  RemoteConnectRequest,
  RemoteConnectionStatus,
  RemoteKernelSpec,
  RemoteProfileSummary,
  RemoteProviderId,
  RemoteRuntimeInfo,
  RemoteSyncConfig,
  RemoteTransferProgressEvent,
} from "@/features/notebook/runtime/remoteConnectionTypes";
import { getRuntimeProvider } from "@/features/notebook/runtime/runtimeRegistry";
import {
  addTrustedRoot,
  collectGeneratedRemoteArtifacts,
  connectRemoteProfile,
  deleteRemoteProfile,
  disconnectRemoteProfile,
  getNotebookBinding,
  getRemoteRuntimeInfo,
  getRemoteSyncConfig,
  inspectRemoteRuntime,
  listRemoteKernels,
  listRemoteProfiles,
  onRemoteAutoSyncStatus,
  onRemoteConnectionStatus,
  onRemoteTransferProgress,
  prepareRemoteCellExecution,
  saveNotebookBinding,
  shutdownRemoteKernel,
  snapshotRemoteArtifacts,
  syncSingleNotebookFile,
  testRemoteConnection,
} from "@/features/notebook/runtime/runtimeService";
import type {
  NotebookRuntimeMode,
  RuntimeKernelOption,
} from "@/features/notebook/runtime/runtimeTypes";
import type { EditorDocument } from "@/features/editor/types/editor";
import {
  discoverNotebookKernels,
  onKernelStatus,
  onNotebookExecutionEvent,
  stopNotebookKernel,
} from "@/services/notebook/notebookService";
import type {
  KernelStatusValue,
  NotebookCellOutput,
  NotebookEnvironmentStatus,
} from "@/services/notebook/notebookTypes";
import type { SutraTheme } from "@/services/settings/themeService";

interface NotebookEditorProps {
  document: EditorDocument;
  workspaceRoot: string | null;
  theme: SutraTheme;
  onContentChange: (docId: string, content: string) => void;
  onNotify?: (tone: "error" | "info", message: string) => void;
}

function makeRequestId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `req-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
}

export function NotebookEditor({
  document,
  workspaceRoot,
  theme,
  onContentChange,
  onNotify,
}: NotebookEditorProps) {
  const sessionKey = document.path ?? document.id;
  const [model, setModel] = useState<NotebookDocumentModel>(() =>
    parseNotebookJson(document.content),
  );
  const [selectedCellId, setSelectedCellId] = useState<string | null>(
    () => model.cells[0]?.localId ?? null,
  );
  const [editingMarkdownIds, setEditingMarkdownIds] = useState<Set<string>>(
    () => new Set(),
  );
  const [envStatus, setEnvStatus] = useState<NotebookEnvironmentStatus | null>(
    null,
  );
  const [isDiscoveringKernels, setIsDiscoveringKernels] = useState(false);
  const [selectedKernelId, setSelectedKernelId] = useState<string>("");
  const [kernelStatus, setKernelStatus] =
    useState<KernelStatusValue>("stopped");
  const [kernelMessage, setKernelMessage] = useState<string | null>(null);
  const [runningCellIds, setRunningCellIds] = useState<Set<string>>(
    () => new Set(),
  );

  // Remote Compute & Sync state
  const [runtimeMode, setRuntimeMode] = useState<NotebookRuntimeMode>("local");
  const [remoteProviderId, setRemoteProviderId] =
    useState<RemoteProviderId>("kaggle");
  const [remoteProfiles, setRemoteProfiles] = useState<RemoteProfileSummary[]>(
    [],
  );
  const [activeRemoteProfileId, setActiveRemoteProfileId] = useState<
    string | null
  >(null);
  const [remoteStatus, setRemoteStatus] =
    useState<RemoteConnectionStatus>("disconnected");
  const [remoteRuntimeInfo, setRemoteRuntimeInfo] =
    useState<RemoteRuntimeInfo | null>(null);
  const [remoteKernels, setRemoteKernels] = useState<RemoteKernelSpec[]>([]);
  const [selectedRemoteKernelName, setSelectedRemoteKernelName] =
    useState<string>("python3");
  const [remoteError, setRemoteError] = useState<string | null>(null);
  const [isRemoteBusy, setIsRemoteBusy] = useState(false);
  const [isInspectingRemote, setIsInspectingRemote] = useState(false);
  const [syncConfig, setSyncConfig] = useState<RemoteSyncConfig | null>(null);
  const [transferProgress, setTransferProgress] =
    useState<RemoteTransferProgressEvent | null>(null);
  const [connectionModalOpen, setConnectionModalOpen] = useState(false);
  const [connectionModalTab, setConnectionModalTab] = useState<
    "connection" | "runtime"
  >("connection");
  const [syncPanelOpen, setSyncPanelOpen] = useState(false);
  const [autoSyncState, setAutoSyncState] = useState<AutoSyncUiState>({
    phase: "idle",
    label: "Files ready",
    references: [],
    retrievedArtifacts: [],
    lastError: null,
  });
  const [pendingApproval, setPendingApproval] =
    useState<PreparedExecutionResult | null>(null);
  const approvalResolverRef = useRef<
    ((decision: ApprovalDecision | null) => void) | null
  >(null);
  const sessionApprovedRootsRef = useRef<string[]>([]);
  const approvedSensitiveRef = useRef<string[]>([]);
  const approvedLargeRef = useRef<string[]>([]);
  const artifactSnapshotsRef = useRef<
    Map<
      string,
      {
        profileId: string;
        remoteWorkingDir: string;
        beforeSnapshot: RemoteArtifactSnapshotEntry[];
        ignoredContentsPaths: string[];
      }
    >
  >(new Map());

  const modelRef = useRef(model);
  modelRef.current = model;

  const runtimeModeRef = useRef(runtimeMode);
  runtimeModeRef.current = runtimeMode;

  const activeRemoteProfileRef = useRef(activeRemoteProfileId);
  activeRemoteProfileRef.current = activeRemoteProfileId;

  const remoteProviderRef = useRef(remoteProviderId);
  remoteProviderRef.current = remoteProviderId;

  const remoteStatusRef = useRef(remoteStatus);
  remoteStatusRef.current = remoteStatus;

  const docIdRef = useRef(document.id);
  docIdRef.current = document.id;

  const sessionKeyRef = useRef(sessionKey);
  sessionKeyRef.current = sessionKey;

  const kernelStatusRef = useRef(kernelStatus);
  kernelStatusRef.current = kernelStatus;

  const lastSerializedRef = useRef<string>(document.content);
  const activeRevisionRef = useRef<number>(document.externalRevision);

  const onContentChangeRef = useRef(onContentChange);
  onContentChangeRef.current = onContentChange;

  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;

  const workspaceRootRef = useRef(workspaceRoot);
  workspaceRootRef.current = workspaceRoot;

  const kernelWaitersRef = useRef<Array<() => void>>([]);
  const pendingWaitClearRef = useRef<Set<string>>(new Set());
  const ownedRequestIdsRef = useRef<Set<string>>(new Set());
  const executingCellIdsRef = useRef<Set<string>>(new Set());

  // Re-parse only when switching documents or external reload updates content outside this component.
  useEffect(() => {
    const revChanged = activeRevisionRef.current !== document.externalRevision;
    if (
      document.content !== lastSerializedRef.current ||
      revChanged
    ) {
      activeRevisionRef.current = document.externalRevision;
      lastSerializedRef.current = document.content;
      const parsed = parseNotebookJson(document.content);
      setModel(parsed);
      setSelectedCellId((prev) =>
        prev && parsed.cells.some((c) => c.localId === prev)
          ? prev
          : (parsed.cells[0]?.localId ?? null),
      );
    }
  }, [document.id, document.content, document.externalRevision]);

  const commitModelUpdate = useCallback(
    (updater: (prev: NotebookDocumentModel) => NotebookDocumentModel) => {
      const next = updater(modelRef.current);
      modelRef.current = next;
      setModel(next);
      const serialized = serializeNotebookJson(next);
      lastSerializedRef.current = serialized;
      onContentChangeRef.current(docIdRef.current, serialized);
    },
    [],
  );

  const refreshKernels = useCallback(async () => {
    setIsDiscoveringKernels(true);
    try {
      const status = await discoverNotebookKernels(workspaceRoot);
      setEnvStatus(status);
      const nbKernelName = (
        modelRef.current.metadata.kernelspec as Record<string, unknown> | undefined
      )?.name;

      setSelectedKernelId((prev) => {
        if (prev && status.kernels.some((k) => k.id === prev)) return prev;
        if (typeof nbKernelName === "string") {
          const matched = status.kernels.find(
            (k) => k.name === nbKernelName || k.id === nbKernelName,
          );
          if (matched) return matched.id;
        }
        return status.kernels.find((k) => k.isReady)?.id ?? status.kernels[0]?.id ?? "";
      });
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Kernel discovery failed.";
      onNotifyRef.current?.("error", msg);
    } finally {
      setIsDiscoveringKernels(false);
    }
  }, [workspaceRoot]);

  useEffect(() => {
    void refreshKernels();
  }, [refreshKernels]);

  // Hydrate saved remote profiles, sync config, and notebook runtime binding (without auto-connecting/running).
  useEffect(() => {
    let active = true;
    listRemoteProfiles()
      .then((list) => {
        if (!active || !Array.isArray(list)) return;
        setRemoteProfiles(list);
        if (list.length > 0 && !activeRemoteProfileRef.current) {
          setActiveRemoteProfileId(list[0]!.id);
          setRemoteProviderId(list[0]!.providerId);
          void getRemoteRuntimeInfo(list[0]!.id)
            .then((rt) => {
              if (!active || !rt) return;
              setRemoteRuntimeInfo(rt);
              setRemoteStatus(rt.connectionStatus);
            })
            .catch(() => {});
        }
      })
      .catch(() => {});

    getNotebookBinding(sessionKey)
      .then((binding) => {
        if (!active || !binding) return;
        if (binding.runtimeMode === "remote") {
          setRuntimeMode("remote");
          if (binding.profileId) {
            setActiveRemoteProfileId(binding.profileId);
            void getRemoteRuntimeInfo(binding.profileId)
              .then((rt) => {
                if (!active || !rt) return;
                setRemoteRuntimeInfo(rt);
                setRemoteStatus(rt.connectionStatus);
              })
              .catch(() => {});
          }
          if (binding.remoteKernelName) {
            setSelectedRemoteKernelName(binding.remoteKernelName);
          }
        }
      })
      .catch(() => {});

    return () => {
      active = false;
    };
  }, [sessionKey]);

  useEffect(() => {
    let active = true;
    const scopeKey = workspaceRoot ?? sessionKey;
    getRemoteSyncConfig(
      scopeKey,
      activeRemoteProfileId ?? `${remoteProviderId}:default`,
      remoteRuntimeInfo?.remoteWorkingDir ?? "working/sutra-project",
    )
      .then((cfg) => {
        if (active && cfg) setSyncConfig(cfg);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [
    workspaceRoot,
    sessionKey,
    activeRemoteProfileId,
    remoteProviderId,
    remoteRuntimeInfo?.remoteWorkingDir,
  ]);

  // Listen to backend remote connection & file transfer events.
  useEffect(() => {
    let disposed = false;
    let unConn: (() => void) | null = null;
    let unProg: (() => void) | null = null;
    let unAutoSync: (() => void) | null = null;

    onRemoteConnectionStatus((ev) => {
      if (disposed) return;
      if (
        activeRemoteProfileRef.current &&
        ev.profileId !== activeRemoteProfileRef.current
      ) {
        return;
      }
      setRemoteStatus(ev.status);
      remoteStatusRef.current = ev.status;
      if (ev.runtime) {
        setRemoteRuntimeInfo(ev.runtime);
      }
      if (ev.status === "error" || ev.status === "expired") {
        setRemoteError(ev.message ?? "Remote connection lost.");
      } else if (ev.status === "connected") {
        setRemoteError(null);
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unConn = fn;
      })
      .catch(() => {});

    onRemoteTransferProgress((ev) => {
      if (disposed) return;
      setTransferProgress(ev);
    })
      .then((fn) => {
        if (disposed) fn();
        else unProg = fn;
      })
      .catch(() => {});

    onRemoteAutoSyncStatus((ev) => {
      if (disposed) return;
      if (ev.sessionKey !== sessionKeyRef.current) return;
      setAutoSyncState((prev) => ({
        ...prev,
        phase:
          ev.phase === "resolving"
            ? "resolving"
            : ev.phase === "uploading"
              ? "uploading"
              : ev.phase === "retrieving"
                ? "retrieving"
                : ev.phase === "error"
                  ? "error"
                  : "ready",
        label: ev.label,
        lastError: ev.phase === "error" ? (ev.message ?? prev.lastError) : null,
      }));
    })
      .then((fn) => {
        if (disposed) fn();
        else unAutoSync = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unConn?.();
      unProg?.();
      unAutoSync?.();
    };
  }, []);

  // Listen to backend kernel status & execution events (never executes on open!)
  useEffect(() => {
    let disposed = false;
    let unlistenStatus: (() => void) | null = null;
    let unlistenExec: (() => void) | null = null;

    onKernelStatus((ev) => {
      if (disposed) return;
      if (ev.sessionKey !== sessionKeyRef.current) return;
      setKernelStatus(ev.status);
      kernelStatusRef.current = ev.status;
      if (
        ev.status === "stopped" ||
        ev.status === "restarting" ||
        ev.status === "error"
      ) {
        executingCellIdsRef.current.clear();
        setRunningCellIds(new Set());
      }
      if (ev.message) {
        setKernelMessage(ev.message);
      } else if (ev.status === "idle") {
        setKernelMessage(null);
      }
      if (ev.status === "idle") {
        const waiters = kernelWaitersRef.current.splice(0);
        for (const resolve of waiters) resolve();
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unlistenStatus = fn;
      })
      .catch(() => {});

    onNotebookExecutionEvent((ev) => {
      if (disposed) return;
      if (ev.sessionKey !== sessionKeyRef.current) return;
      if (ev.requestId && !ownedRequestIdsRef.current.has(ev.requestId)) {
        return;
      }

      if (ev.kind === "clear_output") {
        if (ev.wait) {
          pendingWaitClearRef.current.add(ev.cellId);
        } else {
          pendingWaitClearRef.current.delete(ev.cellId);
          commitModelUpdate((prev) => ({
            ...prev,
            cells: prev.cells.map((c) =>
              c.localId === ev.cellId ? { ...c, outputs: [] } : c,
            ),
          }));
        }
        return;
      }

      if (ev.kind === "output" && ev.output) {
        const shouldReplace = pendingWaitClearRef.current.delete(ev.cellId);
        const nextOut: NotebookCellOutput = ev.output;
        commitModelUpdate((prev) => ({
          ...prev,
          cells: prev.cells.map((c) =>
            c.localId === ev.cellId
              ? {
                  ...c,
                  outputs: shouldReplace ? [nextOut] : [...c.outputs, nextOut],
                }
              : c,
          ),
        }));
        return;
      }

      if (ev.kind === "execute_reply") {
        executingCellIdsRef.current.delete(ev.cellId);
        setRunningCellIds((prev) => {
          const next = new Set(prev);
          next.delete(ev.cellId);
          return next;
        });
        if (typeof ev.executionCount === "number") {
          commitModelUpdate((prev) => ({
            ...prev,
            cells: prev.cells.map((c) =>
              c.localId === ev.cellId
                ? { ...c, executionCount: ev.executionCount ?? c.executionCount }
                : c,
            ),
          }));
        }

        const snapCtx = artifactSnapshotsRef.current.get(ev.requestId);
        if (snapCtx) {
          artifactSnapshotsRef.current.delete(ev.requestId);
          setAutoSyncState((prev) => ({
            ...prev,
            phase: "retrieving",
            label: "Retrieving outputs...",
          }));
          void collectGeneratedRemoteArtifacts({
            profileId: snapCtx.profileId,
            remoteWorkingDir: snapCtx.remoteWorkingDir,
            workspaceRoot: workspaceRootRef.current,
            beforeSnapshot: snapCtx.beforeSnapshot,
            ignoredContentsPaths: snapCtx.ignoredContentsPaths,
          })
            .then((ret) => {
              if (!ret) {
                setAutoSyncState((prev) => ({
                  ...prev,
                  phase: "ready",
                  label: "Sync complete",
                }));
                return;
              }
              setAutoSyncState((prev) => ({
                ...prev,
                phase: "ready",
                label:
                  ret.downloaded.length > 0
                    ? `Outputs (${ret.downloaded.length})`
                    : "Sync complete",
                retrievedArtifacts:
                  ret.downloaded.length > 0
                    ? ret.downloaded
                    : prev.retrievedArtifacts,
              }));
              if (ret.downloaded.length > 0) {
                onNotifyRef.current?.(
                  "info",
                  `Retrieved ${ret.downloaded.length} generated artifact(s).`,
                );
              } else if (ret.message) {
                onNotifyRef.current?.("info", ret.message);
              }
            })
            .catch(() => {
              setAutoSyncState((prev) => ({
                ...prev,
                phase: "ready",
                label: "Sync complete",
              }));
            });
        }
      }
    })
      .then((fn) => {
        if (disposed) fn();
        else unlistenExec = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlistenStatus?.();
      unlistenExec?.();
    };
  }, [commitModelUpdate]);

  // Clean up local kernel session when notebook closes/unmounts (never auto-destroy remote Kaggle sessions!)
  useEffect(() => {
    const keyToStop = sessionKey;
    return () => {
      if (runtimeModeRef.current === "local") {
        void stopNotebookKernel(keyToStop).catch(() => {});
      }
    };
  }, [sessionKey]);

  const activeKernel = useMemo(
    () => envStatus?.kernels.find((k) => k.id === selectedKernelId) ?? null,
    [envStatus, selectedKernelId],
  );

  const waitForKernelIdle = (): Promise<boolean> =>
    new Promise((resolve) => {
      if (kernelStatusRef.current === "idle") {
        resolve(true);
        return;
      }
      const timeout = window.setTimeout(() => resolve(false), 25000);
      kernelWaitersRef.current.push(() => {
        window.clearTimeout(timeout);
        resolve(kernelStatusRef.current === "idle");
      });
    });

  const ensureKernelStarted = useCallback(async (): Promise<boolean> => {
    if (kernelStatusRef.current === "idle" || kernelStatusRef.current === "busy") {
      return true;
    }

    if (runtimeModeRef.current === "remote") {
      const pid = activeRemoteProfileRef.current;
      if (!pid || remoteStatusRef.current !== "connected") {
        setConnectionModalTab("connection");
        setConnectionModalOpen(true);
        onNotifyRef.current?.(
          "error",
          "Remote Kaggle runtime is not connected. Connect your Jupyter URL first.",
        );
        return false;
      }

      const provider = getRuntimeProvider(remoteProviderRef.current);
      const kernelOpt: RuntimeKernelOption = {
        id: `remote:${selectedRemoteKernelName}`,
        name: selectedRemoteKernelName,
        displayName: selectedRemoteKernelName,
        language: "python",
        mode: "remote",
        providerId: remoteProviderRef.current,
        pythonExecutable: null,
        isReady: true,
      };
      try {
        setKernelStatus("starting");
        kernelStatusRef.current = "starting";
        const rt = await provider.startKernel({
          sessionKey: sessionKeyRef.current,
          profileId: pid,
          kernelOption: kernelOpt,
          notebookDir: null,
        });
        if (rt) setRemoteRuntimeInfo(rt);
        return await waitForKernelIdle();
      } catch (err) {
        const msg =
          err instanceof Error
            ? err.message
            : "Failed to start remote notebook kernel.";
        setKernelStatus("error");
        setKernelMessage(msg);
        onNotifyRef.current?.("error", msg);
        return false;
      }
    }

    if (!activeKernel || !activeKernel.isReady) {
      onNotifyRef.current?.(
        "error",
        envStatus?.guidance[0] ??
          "No ready Jupyter Python kernel was detected. Install ipykernel & jupyter_client.",
      );
      return false;
    }

    const notebookDir = document.path
      ? document.path.replace(/\\/g, "/").split("/").slice(0, -1).join("/") ||
        workspaceRoot
      : workspaceRoot;

    try {
      setKernelStatus("starting");
      kernelStatusRef.current = "starting";
      const localProvider = getRuntimeProvider("local");
      await localProvider.startKernel({
        sessionKey: sessionKeyRef.current,
        kernelOption: {
          id: activeKernel.id,
          name: activeKernel.name,
          displayName: activeKernel.displayName,
          language: activeKernel.language,
          mode: "local",
          providerId: "local",
          pythonExecutable: activeKernel.pythonExecutable,
          isReady: activeKernel.isReady,
          rawLocalSpec: activeKernel,
        },
        notebookDir,
      });
      return await waitForKernelIdle();
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed to start notebook kernel.";
      setKernelStatus("error");
      setKernelMessage(msg);
      onNotifyRef.current?.("error", msg);
      return false;
    }
  }, [
    activeKernel,
    document.path,
    envStatus,
    selectedRemoteKernelName,
    workspaceRoot,
  ]);

  const handleRunCells = useCallback(
    async (cellIds: string[], advanceSelected = false) => {
      if (document.isReadOnly) return;

      const currentCells = modelRef.current.cells;
      const codeCells = cellIds
        .map((id) => currentCells.find((c) => c.localId === id))
        .filter((c): c is NonNullable<typeof c> => Boolean(c));

      // Handle Markdown render-only cells cleanly without touching kernel
      for (const cell of codeCells) {
        if (cell.cellType === "markdown") {
          setEditingMarkdownIds((prev) => {
            const next = new Set(prev);
            next.delete(cell.localId);
            return next;
          });
        }
      }

      const executableCells = codeCells.filter(
        (c) =>
          c.cellType === "code" &&
          !runningCellIds.has(c.localId) &&
          !executingCellIdsRef.current.has(c.localId),
      );
      for (const c of executableCells) {
        executingCellIdsRef.current.add(c.localId);
      }
      if (executableCells.length > 0) {
        const ready = await ensureKernelStarted();
        if (!ready) {
          for (const c of executableCells) {
            executingCellIdsRef.current.delete(c.localId);
          }
          return;
        }

        if (
          runtimeModeRef.current === "remote" &&
          syncConfig?.autoSyncNotebook &&
          document.path &&
          activeRemoteProfileRef.current
        ) {
          try {
            await syncSingleNotebookFile(
              activeRemoteProfileRef.current,
              document.path,
              remoteRuntimeInfo?.remoteWorkingDir ??
                syncConfig.remoteWorkingDir,
            );
          } catch (err) {
            onNotifyRef.current?.(
              "error",
              err instanceof Error
                ? `Auto-sync notebook copy warning: ${err.message}`
                : "Unable to auto-sync notebook copy before remote execution.",
            );
          }
        }

        const provider = getRuntimeProvider(
          runtimeModeRef.current === "local"
            ? "local"
            : remoteProviderRef.current,
        );

        const requestUserApproval = (
          prep: PreparedExecutionResult,
        ): Promise<ApprovalDecision | null> =>
          new Promise((resolve) => {
            approvalResolverRef.current = resolve;
            setPendingApproval(prep);
          });

        const notebookDir = document.path
          ? document.path.replace(/\\/g, "/").split("/").slice(0, -1).join("/") ||
            workspaceRoot
          : workspaceRoot;
        const remoteWorkingDir =
          remoteRuntimeInfo?.remoteWorkingDir ??
          syncConfig?.remoteWorkingDir ??
          "working/sutra-project";
        const scopeKey = workspaceRoot ?? sessionKeyRef.current;

        for (let cellIdx = 0; cellIdx < executableCells.length; cellIdx++) {
          const cell = executableCells[cellIdx]!;
          const clearRemainingLocks = () => {
            for (let j = cellIdx; j < executableCells.length; j++) {
              executingCellIdsRef.current.delete(executableCells[j]!.localId);
            }
          };
          let codeToExecute = cell.source;
          let ignoredForArtifacts: string[] = [];

          if (
            runtimeModeRef.current === "remote" &&
            activeRemoteProfileRef.current
          ) {
            const profileId = activeRemoteProfileRef.current;
            try {
              setAutoSyncState((prev) => ({
                ...prev,
                phase: "resolving",
                label: "Resolving paths...",
                lastError: null,
              }));

              let prep = await prepareRemoteCellExecution({
                profileId,
                sessionKey: sessionKeyRef.current,
                cellId: cell.localId,
                scopeKey,
                workspaceRoot,
                notebookDir,
                remoteWorkingDir,
                code: cell.source,
                sessionApprovedRoots: sessionApprovedRootsRef.current,
                approvedSensitivePaths: approvedSensitiveRef.current,
                approvedLargePaths: approvedLargeRef.current,
              });

              while (
                prep &&
                !prep.ready &&
                (prep.needsTrustRoots.length > 0 ||
                  prep.needsSensitivePaths.length > 0 ||
                  prep.needsLargeConfirm.length > 0) &&
                !prep.errorMessage
              ) {
                const decision = await requestUserApproval(prep);
                if (!decision) {
                  clearRemainingLocks();
                  setAutoSyncState((prev) => ({
                    ...prev,
                    phase: "error",
                    label: "Cancelled",
                    references: prep.references,
                  }));
                  return;
                }
                for (const p of decision.persistRoots) {
                  await addTrustedRoot(p);
                }
                sessionApprovedRootsRef.current = Array.from(
                  new Set([
                    ...sessionApprovedRootsRef.current,
                    ...decision.sessionRoots,
                  ]),
                );
                approvedSensitiveRef.current = Array.from(
                  new Set([
                    ...approvedSensitiveRef.current,
                    ...decision.approvedSensitivePaths,
                  ]),
                );
                approvedLargeRef.current = Array.from(
                  new Set([
                    ...approvedLargeRef.current,
                    ...decision.approvedLargePaths,
                  ]),
                );

                prep = await prepareRemoteCellExecution({
                  profileId,
                  sessionKey: sessionKeyRef.current,
                  cellId: cell.localId,
                  scopeKey,
                  workspaceRoot,
                  notebookDir,
                  remoteWorkingDir,
                  code: cell.source,
                  sessionApprovedRoots: sessionApprovedRootsRef.current,
                  approvedSensitivePaths: approvedSensitiveRef.current,
                  approvedLargePaths: approvedLargeRef.current,
                });
              }

              if (prep) {
                setAutoSyncState((prev) => ({
                  ...prev,
                  phase: prep.ready ? "executing" : "error",
                  label: prep.ready ? "Executing remotely" : prep.statusLabel,
                  references: prep.references,
                  lastError: prep.errorMessage,
                }));

                for (const w of prep.warnings) {
                  onNotifyRef.current?.("info", w);
                }

                if (!prep.ready) {
                  clearRemainingLocks();
                  const errMsg =
                    prep.errorMessage ??
                    "Remote execution was not started because required local files could not be synchronized.";
                  onNotifyRef.current?.("error", errMsg);
                  break;
                }

                codeToExecute = prep.transformedCode;
                ignoredForArtifacts = prep.references
                  .map((r) => r.remoteContentsPath)
                  .filter(Boolean);
              }
            } catch (err) {
              clearRemainingLocks();
              const msg =
                err instanceof Error
                  ? err.message
                  : "Failed resolving or synchronizing local file paths.";
              setAutoSyncState((prev) => ({
                ...prev,
                phase: "error",
                label: "Sync error",
                lastError: msg,
              }));
              onNotifyRef.current?.("error", msg);
              break;
            }
          }

          commitModelUpdate((prev) => ({
            ...prev,
            cells: prev.cells.map((c) =>
              c.localId === cell.localId ? { ...c, outputs: [] } : c,
            ),
          }));
          setRunningCellIds((prev) => new Set(prev).add(cell.localId));
          const reqId = makeRequestId();

          if (
            runtimeModeRef.current === "remote" &&
            activeRemoteProfileRef.current
          ) {
            const snap = await snapshotRemoteArtifacts(
              activeRemoteProfileRef.current,
              remoteWorkingDir,
            ).catch(() => []);
            if (Array.isArray(snap)) {
              artifactSnapshotsRef.current.set(reqId, {
                profileId: activeRemoteProfileRef.current,
                remoteWorkingDir,
                beforeSnapshot: snap,
                ignoredContentsPaths: ignoredForArtifacts,
              });
            }
          }

          try {
            ownedRequestIdsRef.current.add(reqId);
            await provider.executeCell({
              sessionKey: sessionKeyRef.current,
              profileId: activeRemoteProfileRef.current ?? undefined,
              requestId: reqId,
              cellId: cell.localId,
              code: codeToExecute,
            });
          } catch (err) {
            ownedRequestIdsRef.current.delete(reqId);
            clearRemainingLocks();
            artifactSnapshotsRef.current.delete(reqId);
            setRunningCellIds((prev) => {
              const next = new Set(prev);
              next.delete(cell.localId);
              return next;
            });
            const msg =
              err instanceof Error ? err.message : "Cell execution failed.";
            onNotifyRef.current?.("error", msg);
            break;
          }
        }
      }

      if (advanceSelected && cellIds.length === 1) {
        const idx = modelRef.current.cells.findIndex(
          (c) => c.localId === cellIds[0],
        );
        if (idx >= 0 && idx + 1 < modelRef.current.cells.length) {
          setSelectedCellId(modelRef.current.cells[idx + 1]!.localId);
        }
      }
    },
    [commitModelUpdate, document.isReadOnly, ensureKernelStarted, runningCellIds],
  );

  const handleAddCell = (cellType: NotebookCellType) => {
    if (document.isReadOnly) return;
    const nextCell = createNewCell(cellType);
    commitModelUpdate((prev) => {
      const idx = prev.cells.findIndex((c) => c.localId === selectedCellId);
      const insertAt = idx >= 0 ? idx + 1 : prev.cells.length;
      const copy = [...prev.cells];
      copy.splice(insertAt, 0, nextCell);
      return { ...prev, cells: copy };
    });
    setSelectedCellId(nextCell.localId);
    if (cellType === "markdown") {
      setEditingMarkdownIds((prev) => new Set(prev).add(nextCell.localId));
    }
  };

  const handleClearAllOutputs = () => {
    commitModelUpdate((prev) => ({
      ...prev,
      cells: prev.cells.map((c) =>
        c.cellType === "code" ? { ...c, executionCount: null, outputs: [] } : c,
      ),
    }));
  };

  const handleKernelSelection = async (nextId: string) => {
    setSelectedKernelId(nextId);
    const chosen = envStatus?.kernels.find((k) => k.id === nextId);
    if (chosen) {
      commitModelUpdate((prev) => ({
        ...prev,
        metadata: {
          ...prev.metadata,
          kernelspec: {
            ...(prev.metadata.kernelspec as Record<string, unknown> | undefined),
            name: chosen.name,
            display_name: chosen.displayName,
            language: chosen.language,
          },
        },
      }));
      if (kernelStatus === "idle" || kernelStatus === "busy") {
        await stopNotebookKernel(sessionKey);
      }
      if (chosen.isReady) {
        const notebookDir = document.path
          ? document.path.replace(/\\/g, "/").split("/").slice(0, -1).join("/") ||
            workspaceRoot
          : workspaceRoot;
        const localProvider = getRuntimeProvider("local");
        await localProvider.startKernel({
          sessionKey,
          kernelOption: {
            id: chosen.id,
            name: chosen.name,
            displayName: chosen.displayName,
            language: chosen.language,
            mode: "local",
            providerId: "local",
            pythonExecutable: chosen.pythonExecutable,
            isReady: chosen.isReady,
            rawLocalSpec: chosen,
          },
          notebookDir,
        });
      }
    }
  };

  const handleRuntimeModeSelect = (rawChoice: string) => {
    if (rawChoice === "local") {
      setRuntimeMode("local");
      setKernelStatus("stopped");
      void saveNotebookBinding({
        notebookKey: sessionKey,
        runtimeMode: "local",
        profileId: null,
        remoteKernelId: null,
        remoteKernelName: null,
      }).catch(() => {});
      return;
    }

    const nextProvider: RemoteProviderId =
      rawChoice === "remote:jupyter" ? "jupyter" : "kaggle";
    setRemoteProviderId(nextProvider);
    setRuntimeMode("remote");
    setKernelStatus(
      remoteStatus === "connected" && remoteRuntimeInfo?.kernelId
        ? "idle"
        : "stopped",
    );
    void saveNotebookBinding({
      notebookKey: sessionKey,
      runtimeMode: "remote",
      profileId: activeRemoteProfileId ?? `${nextProvider}:default`,
      remoteKernelId: remoteRuntimeInfo?.kernelId ?? null,
      remoteKernelName: selectedRemoteKernelName,
    }).catch(() => {});

    if (remoteStatus !== "connected") {
      setConnectionModalTab("connection");
      setConnectionModalOpen(true);
    }
  };

  const handleConnectRemote = async (req: RemoteConnectRequest) => {
    setIsRemoteBusy(true);
    setRemoteError(null);
    try {
      const rt = await connectRemoteProfile(req);
      setRemoteRuntimeInfo(rt);
      setActiveRemoteProfileId(rt.profileId);
      setRemoteProviderId(rt.providerId);
      setRemoteStatus("connected");
      setRuntimeMode("remote");
      const kernelsRes = await listRemoteKernels(rt.profileId).catch(() => null);
      if (kernelsRes) {
        setRemoteKernels(kernelsRes.kernelspecs);
        if (kernelsRes.kernelspecs.length > 0) {
          setSelectedRemoteKernelName(kernelsRes.kernelspecs[0]!.name);
        }
      }
      const profiles = await listRemoteProfiles().catch(() => []);
      if (Array.isArray(profiles)) setRemoteProfiles(profiles);
      void saveNotebookBinding({
        notebookKey: sessionKey,
        runtimeMode: "remote",
        profileId: rt.profileId,
        remoteKernelId: rt.kernelId,
        remoteKernelName: rt.kernelName,
      }).catch(() => {});
      onNotify?.(
        "info",
        `Connected to ${rt.providerId === "kaggle" ? "Kaggle" : "Remote Jupyter"} (${rt.sanitizedEndpoint}).`,
      );
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Failed connecting to remote session.";
      setRemoteError(msg);
      onNotify?.("error", msg);
    } finally {
      setIsRemoteBusy(false);
    }
  };

  const handleReconnectSavedProfile = async (prof: RemoteProfileSummary) => {
    await handleConnectRemote({
      profileId: prof.id,
      providerId: prof.providerId,
      profileName: prof.profileName,
      remoteWorkingDir: prof.remoteWorkingDir,
      useSavedCredentials: true,
    });
  };

  const handleDisconnectRemote = async (pid: string) => {
    setIsRemoteBusy(true);
    try {
      await disconnectRemoteProfile(pid);
      setRemoteStatus("disconnected");
      setKernelStatus("stopped");
      const profiles = await listRemoteProfiles().catch(() => []);
      if (Array.isArray(profiles)) setRemoteProfiles(profiles);
      onNotify?.(
        "info",
        "Disconnected SUTRA from remote session (Kaggle kernel left running).",
      );
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Disconnect failed.",
      );
    } finally {
      setIsRemoteBusy(false);
    }
  };

  const handleDeleteRemoteProfile = async (pid: string) => {
    setIsRemoteBusy(true);
    try {
      await deleteRemoteProfile(pid);
      if (activeRemoteProfileId === pid) {
        setActiveRemoteProfileId(null);
        setRemoteRuntimeInfo(null);
        setRemoteStatus("disconnected");
      }
      const profiles = await listRemoteProfiles().catch(() => []);
      if (Array.isArray(profiles)) setRemoteProfiles(profiles);
    } finally {
      setIsRemoteBusy(false);
    }
  };

  const handleShutdownRemoteKernel = async () => {
    if (!activeRemoteProfileId) return;
    setIsRemoteBusy(true);
    try {
      await shutdownRemoteKernel(activeRemoteProfileId, sessionKey);
      setKernelStatus("stopped");
      setRemoteRuntimeInfo((prev) =>
        prev ? { ...prev, kernelId: null, sessionStatus: "Kernel shut down" } : prev,
      );
      onNotify?.("info", "Remote kernel shut down.");
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed shutting down remote kernel.",
      );
    } finally {
      setIsRemoteBusy(false);
    }
  };

  const handleRefreshRemoteInspection = async () => {
    if (!activeRemoteProfileId) return;
    setIsInspectingRemote(true);
    try {
      const rt = await inspectRemoteRuntime(activeRemoteProfileId, sessionKey);
      setRemoteRuntimeInfo(rt);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Hardware inspection failed.",
      );
    } finally {
      setIsInspectingRemote(false);
    }
  };

  const runtimeProvider = getRuntimeProvider(
    runtimeMode === "local" ? "local" : remoteProviderId,
  );
  const selectedLocalKernelOption: RuntimeKernelOption | null = activeKernel
    ? {
        id: activeKernel.id,
        name: activeKernel.name,
        displayName: activeKernel.displayName,
        language: activeKernel.language,
        mode: "local",
        providerId: "local",
        pythonExecutable: activeKernel.pythonExecutable,
        isReady: activeKernel.isReady,
        rawLocalSpec: activeKernel,
      }
    : null;
  const runtimeBadgeLabel = runtimeProvider.formatStatusBadge({
    connectionStatus: remoteStatus,
    runtimeInfo: remoteRuntimeInfo,
    localKernel: selectedLocalKernelOption,
  });

  const codeLanguageId = extractNotebookLanguage(model);

  if (model.parseError) {
    return (
      <div className="sutra-nb-error-state" role="alert">
        <AlertTriangle size={20} strokeWidth={1.75} />
        <h3>Unable to parse Jupyter Notebook (.ipynb)</h3>
        <p>{model.parseError}</p>
      </div>
    );
  }

  return (
    <section
      className="sutra-nb-workbench"
      data-testid="sutra-notebook-editor"
      aria-label={`Jupyter Notebook ${document.name}`}
    >
      <div className="sutra-nb-toolbar">
        <div className="sutra-nb-toolbar-group">
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => handleAddCell("code")}
            disabled={document.isReadOnly}
          >
            <Plus size={12} strokeWidth={2} />
            <span>Code</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => handleAddCell("markdown")}
            disabled={document.isReadOnly}
          >
            <FileText size={12} strokeWidth={1.8} />
            <span>Markdown</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => handleAddCell("raw")}
            disabled={document.isReadOnly}
          >
            <FileCode2 size={12} strokeWidth={1.8} />
            <span>Raw</span>
          </button>

          <span className="sutra-nb-toolbar-sep" aria-hidden="true" />

          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => {
              if (selectedCellId) {
                void handleRunCells([selectedCellId], true);
              }
            }}
            disabled={document.isReadOnly || !selectedCellId}
            title="Run Selected Cell (Shift+Enter)"
          >
            <Play size={12} strokeWidth={2} />
            <span>Run Cell</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => {
              void handleRunCells(model.cells.map((c) => c.localId));
            }}
            disabled={document.isReadOnly || model.cells.length === 0}
            title="Run All Cells"
          >
            <PlayCircle size={12} strokeWidth={1.8} />
            <span>Run All</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--sm"
            onClick={() => {
              const provider = getRuntimeProvider(
                runtimeMode === "local" ? "local" : remoteProviderId,
              );
              void provider
                .interruptKernel({
                  sessionKey,
                  profileId: activeRemoteProfileId ?? undefined,
                })
                .catch((err) => {
                  onNotify?.(
                    "error",
                    err instanceof Error ? err.message : "Interrupt failed.",
                  );
                });
            }}
            disabled={kernelStatus !== "busy"}
            title="Interrupt Kernel"
          >
            <Square size={12} strokeWidth={2} />
            <span>Interrupt</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--sm"
            onClick={() => {
              const provider = getRuntimeProvider(
                runtimeMode === "local" ? "local" : remoteProviderId,
              );
              void provider
                .restartKernel({
                  sessionKey,
                  profileId: activeRemoteProfileId ?? undefined,
                })
                .catch((err) => {
                  onNotify?.(
                    "error",
                    err instanceof Error ? err.message : "Restart failed.",
                  );
                });
            }}
            disabled={kernelStatus === "stopped"}
            title="Restart Kernel"
          >
            <RotateCcw size={12} strokeWidth={1.8} />
            <span>Restart</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--sm"
            onClick={handleClearAllOutputs}
            title="Clear All Outputs"
          >
            <Eraser size={12} strokeWidth={1.8} />
            <span>Clear Outputs</span>
          </button>
        </div>

        <div className="sutra-nb-kernel-bar">
          <select
            className="sutra-status-select"
            aria-label="Select runtime mode"
            value={
              runtimeMode === "local"
                ? "local"
                : `remote:${remoteProviderId}`
            }
            onChange={(e) => handleRuntimeModeSelect(e.target.value)}
          >
            <option value="local">Local Python</option>
            <option value="remote:kaggle">Kaggle GPU (Remote)</option>
            <option value="remote:jupyter">Remote Jupyter</option>
          </select>

          <button
            type="button"
            className={`sutra-nb-runtime-pill ${
              runtimeMode === "remote" ? `is-${remoteStatus}` : "is-local"
            }`}
            onClick={() => {
              setConnectionModalTab(
                runtimeMode === "remote" && remoteStatus === "connected"
                  ? "runtime"
                  : "connection",
              );
              setConnectionModalOpen(true);
            }}
            title="Configure Remote Compute / Inspect Runtime & GPU Details"
            aria-label={`Runtime ${runtimeBadgeLabel}`}
          >
            <Cloud size={12} strokeWidth={1.85} />
            <span>{runtimeBadgeLabel}</span>
          </button>

          {runtimeMode === "remote" ? (
            <>
              <AutoSyncStatusPill
                state={autoSyncState}
                onOpenSyncPanel={() => setSyncPanelOpen(true)}
              />
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                onClick={() => setSyncPanelOpen(true)}
                title="Synchronize project files & download remote artifacts"
                aria-label="Sync and Remote Artifacts"
              >
                <FolderSync size={13} strokeWidth={1.8} />
                <span>
                  {transferProgress?.status === "running"
                    ? `${transferProgress.completedFiles}/${transferProgress.totalFiles}`
                    : "Sync"}
                </span>
              </button>
            </>
          ) : null}

          <span
            className={`sutra-nb-kernel-pill is-${kernelStatus}`}
            title={kernelMessage ?? `Kernel status: ${kernelStatus}`}
          >
            <Cpu size={12} strokeWidth={1.8} />
            <span>Kernel: {kernelStatus}</span>
          </span>

          {runtimeMode === "local" ? (
            <>
              <select
                className="sutra-status-select sutra-nb-kernel-select"
                aria-label="Select notebook kernel"
                value={selectedKernelId}
                onChange={(e) => {
                  void handleKernelSelection(e.target.value);
                }}
              >
                {envStatus?.kernels.length ? (
                  envStatus.kernels.map((k) => (
                    <option key={k.id} value={k.id}>
                      {k.displayName}
                      {k.isReady ? "" : " (missing ipykernel/jupyter_client)"}
                    </option>
                  ))
                ) : (
                  <option value="">No kernels discovered</option>
                )}
              </select>

              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={() => {
                  void refreshKernels();
                }}
                disabled={isDiscoveringKernels}
                title="Refresh Kernel Discovery"
                aria-label="Refresh kernel discovery"
              >
                <RefreshCw
                  size={13}
                  strokeWidth={1.75}
                  className={isDiscoveringKernels ? "is-spinning" : ""}
                />
              </button>
            </>
          ) : (
            <select
              className="sutra-status-select sutra-nb-kernel-select"
              aria-label="Select remote notebook kernel"
              value={selectedRemoteKernelName}
              onChange={(e) => setSelectedRemoteKernelName(e.target.value)}
            >
              {remoteKernels.length > 0 ? (
                remoteKernels.map((rk) => (
                  <option key={rk.name} value={rk.name}>
                    {rk.displayName}
                  </option>
                ))
              ) : (
                <option value="python3">python3</option>
              )}
            </select>
          )}
        </div>
      </div>

      {runtimeMode === "local" && envStatus && !envStatus.jupyterReady ? (
        <div className="sutra-nb-setup-banner" role="status">
          <AlertTriangle size={14} strokeWidth={1.85} />
          <span>
            {envStatus.guidance[0] ??
              "Install Jupyter kernel support (`pip install ipykernel jupyter_client`) to execute code cells."}
          </span>
        </div>
      ) : null}

      {runtimeMode === "remote" && remoteStatus !== "connected" ? (
        <div className="sutra-nb-setup-banner" role="status">
          <Cloud size={14} strokeWidth={1.85} />
          <span>
            {remoteStatus === "expired"
              ? "Kaggle remote session expired or disconnected. Open Runtime setup to reconnect or paste a new VS Code-Compatible URL."
              : "Remote runtime selected. Click the runtime badge to connect your Kaggle Jupyter Server URL."}
          </span>
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--xs"
            onClick={() => {
              setConnectionModalTab("connection");
              setConnectionModalOpen(true);
            }}
          >
            Connect Kaggle
          </button>
        </div>
      ) : null}

      {kernelMessage && kernelStatus === "error" ? (
        <div className="sutra-nb-setup-banner is-error" role="alert">
          <AlertTriangle size={14} strokeWidth={1.85} />
          <span>{kernelMessage}</span>
        </div>
      ) : null}

      <div className="sutra-nb-cells-scroll">
        {model.cells.map((cell, index) => (
          <NotebookCell
            key={cell.localId}
            cell={cell}
            index={index}
            totalCells={model.cells.length}
            isSelected={selectedCellId === cell.localId}
            isRunning={runningCellIds.has(cell.localId)}
            isMarkdownEditing={editingMarkdownIds.has(cell.localId)}
            codeLanguageId={codeLanguageId}
            theme={theme}
            readOnly={document.isReadOnly}
            onSelect={() => setSelectedCellId(cell.localId)}
            onChangeSource={(nextSource) => {
              commitModelUpdate((prev) => ({
                ...prev,
                cells: prev.cells.map((c) =>
                  c.localId === cell.localId ? { ...c, source: nextSource } : c,
                ),
              }));
            }}
            onChangeType={(nextType) => {
              commitModelUpdate((prev) => ({
                ...prev,
                cells: prev.cells.map((c) =>
                  c.localId === cell.localId
                    ? {
                        ...c,
                        cellType: nextType,
                        executionCount: nextType === "code" ? c.executionCount : null,
                        outputs: nextType === "code" ? c.outputs : [],
                      }
                    : c,
                ),
              }));
              if (nextType === "markdown") {
                setEditingMarkdownIds((prev) => new Set(prev).add(cell.localId));
              }
            }}
            onToggleMarkdownEdit={(editing) => {
              setEditingMarkdownIds((prev) => {
                const next = new Set(prev);
                if (editing) next.add(cell.localId);
                else next.delete(cell.localId);
                return next;
              });
            }}
            onRunCell={(advance) => {
              void handleRunCells([cell.localId], advance);
            }}
            onMoveUp={() => {
              if (index <= 0) return;
              commitModelUpdate((prev) => {
                const copy = [...prev.cells];
                const [item] = copy.splice(index, 1);
                copy.splice(index - 1, 0, item!);
                return { ...prev, cells: copy };
              });
            }}
            onMoveDown={() => {
              if (index >= model.cells.length - 1) return;
              commitModelUpdate((prev) => {
                const copy = [...prev.cells];
                const [item] = copy.splice(index, 1);
                copy.splice(index + 1, 0, item!);
                return { ...prev, cells: copy };
              });
            }}
            onDuplicate={() => {
              const copyCell = duplicateCell(cell);
              commitModelUpdate((prev) => {
                const copy = [...prev.cells];
                copy.splice(index + 1, 0, copyCell);
                return { ...prev, cells: copy };
              });
              setSelectedCellId(copyCell.localId);
            }}
            onClearOutput={() => {
              commitModelUpdate((prev) => ({
                ...prev,
                cells: prev.cells.map((c) =>
                  c.localId === cell.localId
                    ? { ...c, executionCount: null, outputs: [] }
                    : c,
                ),
              }));
            }}
            onDelete={() => {
              if (model.cells.length <= 1) return;
              commitModelUpdate((prev) => {
                const filtered = prev.cells.filter(
                  (c) => c.localId !== cell.localId,
                );
                return { ...prev, cells: filtered };
              });
              if (selectedCellId === cell.localId) {
                const fallback =
                  model.cells[index + 1]?.localId ??
                  model.cells[index - 1]?.localId ??
                  null;
                setSelectedCellId(fallback);
              }
            }}
          />
        ))}
      </div>

      <RemoteConnectionDialog
        isOpen={connectionModalOpen}
        initialTab={connectionModalTab}
        profiles={remoteProfiles}
        activeProfileId={activeRemoteProfileId}
        connectionStatus={remoteStatus}
        runtimeInfo={remoteRuntimeInfo}
        lastError={remoteError}
        isBusy={isRemoteBusy}
        isInspecting={isInspectingRemote}
        onClose={() => setConnectionModalOpen(false)}
        onTestConnection={testRemoteConnection}
        onConnect={handleConnectRemote}
        onReconnectSaved={handleReconnectSavedProfile}
        onDisconnect={handleDisconnectRemote}
        onDeleteProfile={handleDeleteRemoteProfile}
        onShutdownRemoteKernel={handleShutdownRemoteKernel}
        onRefreshInspection={() => {
          void handleRefreshRemoteInspection();
        }}
      />

      <RemoteSyncPanel
        isOpen={syncPanelOpen}
        workspaceRoot={workspaceRoot}
        profileId={activeRemoteProfileId}
        isConnected={remoteStatus === "connected"}
        runtimeInfo={remoteRuntimeInfo}
        syncConfig={syncConfig}
        transferProgress={transferProgress}
        onSyncConfigChange={setSyncConfig}
        onClose={() => setSyncPanelOpen(false)}
        onNotify={onNotify}
      />

      <RemoteApprovalDialog
        pendingResult={pendingApproval}
        onApprove={(decision) => {
          setPendingApproval(null);
          approvalResolverRef.current?.(decision);
          approvalResolverRef.current = null;
        }}
        onCancel={() => {
          setPendingApproval(null);
          approvalResolverRef.current?.(null);
          approvalResolverRef.current = null;
        }}
      />
    </section>
  );
}
export default NotebookEditor;

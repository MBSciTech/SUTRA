import {
  AlertTriangle,
  ArrowUp,
  CheckCircle2,
  Download,
  File as FileIcon,
  Folder,
  Pause,
  Play,
  RefreshCw,
  ShieldAlert,
  Upload,
  X,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type {
  ArtifactDownloadResult,
  ConflictPolicy,
  RemoteFileEntry,
  RemoteRuntimeInfo,
  RemoteSyncConfig,
  RemoteTransferProgressEvent,
  SyncExecutionResult,
  SyncPlanResult,
} from "@/features/notebook/runtime/remoteConnectionTypes";
import {
  cancelRemoteTransfer,
  downloadRemoteArtifacts,
  listRemoteFiles,
  planRemoteSync,
  runRemoteSync,
  saveRemoteSyncConfig,
} from "@/features/notebook/runtime/runtimeService";
import { listDirectory } from "@/services/workspace/workspaceService";
import type { WorkspaceEntry } from "@/services/workspace/workspaceTypes";

interface RemoteSyncPanelProps {
  isOpen: boolean;
  workspaceRoot: string | null;
  profileId: string | null;
  isConnected: boolean;
  runtimeInfo: RemoteRuntimeInfo | null;
  syncConfig: RemoteSyncConfig | null;
  transferProgress: RemoteTransferProgressEvent | null;
  onSyncConfigChange: (next: RemoteSyncConfig) => void;
  onClose: () => void;
  onNotify?: (tone: "error" | "info", message: string) => void;
}

function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "0 B";
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function RemoteSyncPanel({
  isOpen,
  workspaceRoot,
  profileId,
  isConnected,
  runtimeInfo,
  syncConfig,
  transferProgress,
  onSyncConfigChange,
  onClose,
  onNotify,
}: RemoteSyncPanelProps) {
  const [tab, setTab] = useState<"upload" | "download">("upload");
  const [localEntries, setLocalEntries] = useState<WorkspaceEntry[]>([]);
  const [customRelPath, setCustomRelPath] = useState("");
  const [exclusionsDraft, setExclusionsDraft] = useState("");
  const [plan, setPlan] = useState<SyncPlanResult | null>(null);
  const [lastSyncResult, setLastSyncResult] =
    useState<SyncExecutionResult | null>(null);
  const [isPlanning, setIsPlanning] = useState(false);
  const [isSyncing, setIsSyncing] = useState(false);

  // Artifact browser state
  const [remoteDir, setRemoteDir] = useState("");
  const [remoteEntries, setRemoteEntries] = useState<RemoteFileEntry[]>([]);
  const [selectedRemotePaths, setSelectedRemotePaths] = useState<Set<string>>(
    () => new Set(),
  );
  const [destDir, setDestDir] = useState("");
  const [conflictPolicy, setConflictPolicy] =
    useState<ConflictPolicy>("keep-both");
  const [preserveStructure, setPreserveStructure] = useState(true);
  const [isBrowsingRemote, setIsBrowsingRemote] = useState(false);
  const [isDownloading, setIsDownloading] = useState(false);
  const [lastDownloadResult, setLastDownloadResult] =
    useState<ArtifactDownloadResult | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    if (workspaceRoot && !destDir) {
      const normalized = workspaceRoot.replace(/[\\/]+$/, "");
      setDestDir(`${normalized}/outputs`);
    }
    if (syncConfig) {
      setExclusionsDraft(syncConfig.exclusions.join(", "));
    }
  }, [isOpen, workspaceRoot, syncConfig, destDir]);

  useEffect(() => {
    if (!isOpen || !workspaceRoot) return;
    listDirectory(workspaceRoot, workspaceRoot, false)
      .then(setLocalEntries)
      .catch(() => {});
  }, [isOpen, workspaceRoot]);

  const loadRemoteDir = useCallback(
    async (targetDir: string) => {
      if (!profileId || !isConnected) return;
      setIsBrowsingRemote(true);
      try {
        const list = await listRemoteFiles(profileId, targetDir);
        setRemoteDir(targetDir);
        setRemoteEntries(list);
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed listing remote directory.",
        );
      } finally {
        setIsBrowsingRemote(false);
      }
    },
    [isConnected, onNotify, profileId],
  );

  useEffect(() => {
    if (isOpen && tab === "download" && isConnected && profileId) {
      void loadRemoteDir(remoteDir);
    }
  }, [isOpen, tab, isConnected, profileId, remoteDir, loadRemoteDir]);

  useEffect(() => {
    if (!isOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, onClose]);

  if (!isOpen) return null;

  const updateConfigAndSave = (next: RemoteSyncConfig) => {
    onSyncConfigChange(next);
    void saveRemoteSyncConfig(next).catch(() => {});
  };

  const toggleSelectedPath = (rel: string) => {
    if (!syncConfig) return;
    const exists = syncConfig.selectedPaths.includes(rel);
    const nextPaths = exists
      ? syncConfig.selectedPaths.filter((p) => p !== rel)
      : [...syncConfig.selectedPaths, rel];
    updateConfigAndSave({ ...syncConfig, selectedPaths: nextPaths });
  };

  const addCustomPath = () => {
    if (!syncConfig) return;
    const cleaned = customRelPath.trim().replace(/\\/g, "/");
    if (!cleaned) return;
    if (!syncConfig.selectedPaths.includes(cleaned)) {
      updateConfigAndSave({
        ...syncConfig,
        selectedPaths: [...syncConfig.selectedPaths, cleaned],
      });
    }
    setCustomRelPath("");
  };

  const toggleSensitiveApproval = (rel: string) => {
    if (!syncConfig) return;
    const exists = syncConfig.allowSensitivePaths.includes(rel);
    const next = exists
      ? syncConfig.allowSensitivePaths.filter((p) => p !== rel)
      : [...syncConfig.allowSensitivePaths, rel];
    updateConfigAndSave({ ...syncConfig, allowSensitivePaths: next });
  };

  const applyExclusionsDraft = (): RemoteSyncConfig | null => {
    if (!syncConfig) return null;
    const parsed = exclusionsDraft
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const updated = { ...syncConfig, exclusions: parsed };
    updateConfigAndSave(updated);
    return updated;
  };

  const handlePlan = async () => {
    if (!workspaceRoot || !syncConfig) return;
    const latest = applyExclusionsDraft() ?? syncConfig;
    setIsPlanning(true);
    try {
      const p = await planRemoteSync(workspaceRoot, latest);
      setPlan(p);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed computing sync plan.",
      );
    } finally {
      setIsPlanning(false);
    }
  };

  const handleRunSync = async () => {
    if (!workspaceRoot || !syncConfig || !isConnected || !profileId) return;
    const latest = applyExclusionsDraft() ?? syncConfig;
    setIsSyncing(true);
    try {
      const p = await planRemoteSync(workspaceRoot, latest);
      setPlan(p);
      const [res, savedCfg] = await runRemoteSync(workspaceRoot, {
        ...latest,
        profileId,
      });
      setLastSyncResult(res);
      onSyncConfigChange(savedCfg);
      if (res.failedFiles.length > 0) {
        onNotify?.(
          "error",
          `Sync finished with ${res.failedFiles.length} failed file(s).`,
        );
      } else if (res.cancelled) {
        onNotify?.("info", "Synchronization cancelled.");
      } else {
        onNotify?.(
          "info",
          `Synced ${res.uploadedFiles.length} file(s) (${res.skippedUnchanged} unchanged skipped).`,
        );
      }
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "File synchronization failed.",
      );
    } finally {
      setIsSyncing(false);
    }
  };

  const handleDownload = async (retryPaths?: string[]) => {
    if (!profileId || !isConnected || !destDir.trim()) return;
    const targets = retryPaths ?? Array.from(selectedRemotePaths);
    if (targets.length === 0) return;
    setIsDownloading(true);
    try {
      const res = await downloadRemoteArtifacts({
        profileId,
        remotePaths: targets,
        localDestinationDir: destDir.trim(),
        conflictPolicy,
        preserveStructure,
        remoteBaseStrip: remoteDir || null,
      });
      setLastDownloadResult(res);
      if (res.failed.length > 0) {
        onNotify?.(
          "error",
          `Downloaded ${res.items.length} file(s) with ${res.failed.length} failure(s).`,
        );
      } else {
        onNotify?.(
          "info",
          `Downloaded ${res.items.length} artifact(s) (${formatBytes(res.totalBytesDownloaded)}).`,
        );
      }
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Artifact download failed.",
      );
    } finally {
      setIsDownloading(false);
    }
  };

  const parentRemoteDir = () => {
    if (!remoteDir) return;
    const idx = remoteDir.lastIndexOf("/");
    void loadRemoteDir(idx >= 0 ? remoteDir.slice(0, idx) : "");
  };

  return (
    <div
      className="sutra-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Remote Synchronization and Artifacts"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="sutra-modal sutra-modal--wide sutra-remote-modal">
        <div className="sutra-lsp-modal-head">
          <div className="sutra-lsp-modal-title">
            <Upload size={15} strokeWidth={1.85} />
            <span>Project Sync &amp; Remote Artifacts</span>
          </div>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            aria-label="Close synchronization panel"
          >
            <X size={14} strokeWidth={1.8} />
          </button>
        </div>

        <div className="sutra-remote-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={tab === "upload"}
            className={`sutra-explorer-tab ${tab === "upload" ? "is-active" : ""}`}
            onClick={() => setTab("upload")}
          >
            <Upload size={12} />
            <span>Local → Remote Sync</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "download"}
            className={`sutra-explorer-tab ${tab === "download" ? "is-active" : ""}`}
            onClick={() => setTab("download")}
          >
            <Download size={12} />
            <span>Remote → Local Artifacts</span>
          </button>
        </div>

        <div className="sutra-remote-modal-body">
          {transferProgress && transferProgress.status === "running" ? (
            <div className="sutra-remote-progress-box">
              <div className="sutra-remote-progress-row">
                <span>
                  {transferProgress.direction === "upload"
                    ? "Uploading"
                    : "Downloading"}
                  : {transferProgress.currentFile ?? "..."} (
                  {transferProgress.completedFiles}/
                  {transferProgress.totalFiles})
                </span>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                  onClick={() => {
                    void cancelRemoteTransfer(transferProgress.transferId);
                  }}
                >
                  Cancel
                </button>
              </div>
              <div className="sutra-remote-progress-track">
                <div
                  className="sutra-remote-progress-fill"
                  style={{
                    width: `${
                      transferProgress.totalBytes > 0
                        ? Math.min(
                            100,
                            Math.round(
                              (transferProgress.bytesTransferred /
                                transferProgress.totalBytes) *
                                100,
                            ),
                          )
                        : 40
                    }%`,
                  }}
                />
              </div>
            </div>
          ) : null}

          {tab === "upload" ? (
            !workspaceRoot || !syncConfig ? (
              <div className="sutra-remote-empty-card">
                <p>
                  Open a workspace folder first to synchronize project files and
                  datasets to Kaggle.
                </p>
              </div>
            ) : (
              <div className="sutra-remote-sync-section">
                <div className="sutra-remote-mapping-bar">
                  <div>
                    <span className="sutra-remote-muted">Local Workspace: </span>
                    <span className="is-mono">{workspaceRoot}</span>
                  </div>
                  <div>
                    <span className="sutra-remote-muted">Remote Folder: </span>
                    <span className="is-mono">
                      {syncConfig.remoteWorkingDir}
                    </span>
                  </div>
                </div>

                <div className="sutra-remote-form-grid">
                  <label className="sutra-remote-field">
                    <span>Remote Destination Folder</span>
                    <input
                      type="text"
                      className="sutra-sc-commit-input"
                      value={syncConfig.remoteWorkingDir}
                      onChange={(e) =>
                        updateConfigAndSave({
                          ...syncConfig,
                          remoteWorkingDir: e.target.value,
                        })
                      }
                    />
                  </label>
                  <label className="sutra-remote-field">
                    <span>Max Single File Size (MB)</span>
                    <input
                      type="number"
                      min={1}
                      max={2048}
                      className="sutra-sc-commit-input"
                      value={syncConfig.maxFileSizeMb}
                      onChange={(e) =>
                        updateConfigAndSave({
                          ...syncConfig,
                          maxFileSizeMb: Math.max(
                            1,
                            Number(e.target.value) || 100,
                          ),
                        })
                      }
                    />
                  </label>
                </div>

                <div className="sutra-remote-controls-row">
                  <label className="sutra-remote-checkbox">
                    <input
                      type="checkbox"
                      checked={syncConfig.autoSyncNotebook}
                      onChange={(e) =>
                        updateConfigAndSave({
                          ...syncConfig,
                          autoSyncNotebook: e.target.checked,
                        })
                      }
                    />
                    <span>Auto-sync `.ipynb` before remote execution</span>
                  </label>

                  <button
                    type="button"
                    className="sutra-btn sutra-btn--secondary sutra-btn--xs"
                    onClick={() =>
                      updateConfigAndSave({
                        ...syncConfig,
                        paused: !syncConfig.paused,
                      })
                    }
                  >
                    {syncConfig.paused ? (
                      <>
                        <Play size={11} />
                        <span>Resume Sync</span>
                      </>
                    ) : (
                      <>
                        <Pause size={11} />
                        <span>Pause Sync</span>
                      </>
                    )}
                  </button>
                </div>

                <div className="sutra-remote-picker-box">
                  <div className="sutra-remote-section-label">
                    Select Files / Folders to Sync
                  </div>
                  <div className="sutra-remote-entry-chips">
                    {localEntries.map((entry) => {
                      const rel = entry.name;
                      const selected = syncConfig.selectedPaths.includes(rel);
                      return (
                        <button
                          key={entry.path}
                          type="button"
                          className={`sutra-remote-chip ${selected ? "is-selected" : ""}`}
                          onClick={() => toggleSelectedPath(rel)}
                        >
                          {entry.isDir ? (
                            <Folder size={12} />
                          ) : (
                            <FileIcon size={12} />
                          )}
                          <span>{entry.name}</span>
                        </button>
                      );
                    })}
                  </div>
                  <div className="sutra-remote-add-row">
                    <input
                      type="text"
                      className="sutra-sc-commit-input"
                      placeholder="Add relative path (e.g. src/models, data/train.csv)"
                      value={customRelPath}
                      onChange={(e) => setCustomRelPath(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") {
                          e.preventDefault();
                          addCustomPath();
                        }
                      }}
                    />
                    <button
                      type="button"
                      className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                      onClick={addCustomPath}
                    >
                      Add Path
                    </button>
                  </div>
                </div>

                <label className="sutra-remote-field">
                  <span>Exclusions (comma-separated)</span>
                  <input
                    type="text"
                    className="sutra-sc-commit-input"
                    value={exclusionsDraft}
                    onChange={(e) => setExclusionsDraft(e.target.value)}
                    onBlur={applyExclusionsDraft}
                  />
                </label>

                {runtimeInfo && runtimeInfo.readOnlyInputs.length > 0 ? (
                  <div className="sutra-remote-security-note">
                    <span>
                      Tip: {runtimeInfo.readOnlyInputs.length} Kaggle input
                      dataset(s) are already mounted read-only at{" "}
                      <code>/kaggle/input</code> — no upload needed.
                    </span>
                  </div>
                ) : null}

                {plan ? (
                  <div className="sutra-remote-plan-box">
                    <div className="sutra-remote-plan-summary">
                      <span>
                        Plan: <strong>{plan.uploadCount}</strong> to upload (
                        {formatBytes(plan.uploadBytes)}) ·{" "}
                        {plan.unchangedCount} unchanged · {plan.excludedCount}{" "}
                        excluded
                      </span>
                    </div>

                    {plan.sensitiveWarnings.length > 0 ? (
                      <div className="sutra-remote-warn-box" role="alert">
                        <div className="sutra-remote-warn-head">
                          <ShieldAlert size={13} />
                          <span>
                            Sensitive files blocked by default (check to allow
                            explicitly):
                          </span>
                        </div>
                        {plan.sensitiveWarnings.map((w) => (
                          <label
                            key={w.relativePath}
                            className="sutra-remote-checkbox"
                          >
                            <input
                              type="checkbox"
                              checked={syncConfig.allowSensitivePaths.includes(
                                w.relativePath,
                              )}
                              onChange={() =>
                                toggleSensitiveApproval(w.relativePath)
                              }
                            />
                            <span className="is-mono">{w.relativePath}</span>
                          </label>
                        ))}
                      </div>
                    ) : null}

                    {plan.oversizedItems.length > 0 ? (
                      <div className="sutra-remote-warn-box">
                        <div className="sutra-remote-warn-head">
                          <AlertTriangle size={13} />
                          <span>
                            Skipped exceeding {syncConfig.maxFileSizeMb} MB
                            limit:
                          </span>
                        </div>
                        {plan.oversizedItems.map((o) => (
                          <div key={o.relativePath} className="is-mono">
                            {o.relativePath} ({formatBytes(o.sizeBytes)})
                          </div>
                        ))}
                      </div>
                    ) : null}
                  </div>
                ) : null}

                {lastSyncResult ? (
                  <div className="sutra-remote-test-ok" role="status">
                    <CheckCircle2 size={14} />
                    <span>
                      Uploaded {lastSyncResult.uploadedFiles.length} file(s) (
                      {formatBytes(lastSyncResult.totalBytesUploaded)}), skipped{" "}
                      {lastSyncResult.skippedUnchanged} unchanged.
                      {lastSyncResult.failedFiles.length > 0
                        ? ` Failed: ${lastSyncResult.failedFiles.map((f) => f.relativePath).join(", ")}`
                        : ""}
                    </span>
                  </div>
                ) : null}

                <div className="sutra-remote-action-bar">
                  <span className="sutra-remote-muted">
                    {syncConfig.lastSyncedAt
                      ? `Last synced: ${new Date(syncConfig.lastSyncedAt * 1000).toLocaleTimeString()}`
                      : "Not yet synced"}
                  </span>
                  <div className="sutra-remote-action-right">
                    <button
                      type="button"
                      className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                      disabled={isPlanning || isSyncing}
                      onClick={() => {
                        void handlePlan();
                      }}
                    >
                      {isPlanning ? "Scanning..." : "Preview Sync Plan"}
                    </button>
                    <button
                      type="button"
                      className="sutra-btn sutra-btn--primary sutra-btn--sm"
                      disabled={
                        !isConnected ||
                        isSyncing ||
                        syncConfig.paused ||
                        syncConfig.selectedPaths.length === 0
                      }
                      onClick={() => {
                        void handleRunSync();
                      }}
                    >
                      <Upload size={12} />
                      <span>{isSyncing ? "Syncing..." : "Sync Now"}</span>
                    </button>
                  </div>
                </div>
              </div>
            )
          ) : !isConnected ? (
            <div className="sutra-remote-empty-card">
              <p>Connect to Kaggle first to browse and download remote files.</p>
            </div>
          ) : (
            <div className="sutra-remote-sync-section">
              <div className="sutra-remote-browser-bar">
                <button
                  type="button"
                  className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                  disabled={!remoteDir || isBrowsingRemote}
                  onClick={parentRemoteDir}
                >
                  <ArrowUp size={12} />
                  <span>Up</span>
                </button>
                <span className="is-mono sutra-remote-path-crumb">
                  /{remoteDir}
                </span>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  disabled={isBrowsingRemote}
                  onClick={() => {
                    void loadRemoteDir(remoteDir);
                  }}
                  title="Refresh Remote Files"
                  aria-label="Refresh remote files"
                >
                  <RefreshCw
                    size={13}
                    className={isBrowsingRemote ? "is-spinning" : ""}
                  />
                </button>
              </div>

              <div className="sutra-remote-file-list" role="list">
                {remoteEntries.length === 0 ? (
                  <div className="sutra-remote-empty-row">
                    {isBrowsingRemote
                      ? "Loading remote files..."
                      : "This remote folder is empty."}
                  </div>
                ) : (
                  remoteEntries.map((entry) => {
                    const checked = selectedRemotePaths.has(entry.path);
                    return (
                      <div
                        key={entry.path}
                        className="sutra-remote-file-row"
                        role="listitem"
                      >
                        <input
                          type="checkbox"
                          checked={checked}
                          aria-label={`Select ${entry.name}`}
                          onChange={() => {
                            setSelectedRemotePaths((prev) => {
                              const next = new Set(prev);
                              if (next.has(entry.path)) next.delete(entry.path);
                              else next.add(entry.path);
                              return next;
                            });
                          }}
                        />
                        <button
                          type="button"
                          className="sutra-remote-file-name-btn"
                          onClick={() => {
                            if (entry.kind === "directory") {
                              void loadRemoteDir(entry.path);
                            } else {
                              setSelectedRemotePaths((prev) => {
                                const next = new Set(prev);
                                if (next.has(entry.path))
                                  next.delete(entry.path);
                                else next.add(entry.path);
                                return next;
                              });
                            }
                          }}
                        >
                          {entry.kind === "directory" ? (
                            <Folder size={13} />
                          ) : (
                            <FileIcon size={13} />
                          )}
                          <span>{entry.name}</span>
                        </button>
                        <span className="sutra-remote-file-meta">
                          {entry.isKaggleInput ? (
                            <span className="sutra-remote-ro-tag">
                              Read-Only
                            </span>
                          ) : null}
                          {entry.size !== null ? formatBytes(entry.size) : ""}
                        </span>
                      </div>
                    );
                  })
                )}
              </div>

              <div className="sutra-remote-form-grid">
                <label className="sutra-remote-field">
                  <span>Local Destination Folder</span>
                  <input
                    type="text"
                    className="sutra-sc-commit-input"
                    value={destDir}
                    onChange={(e) => setDestDir(e.target.value)}
                    placeholder="workspace/outputs"
                  />
                </label>

                <label className="sutra-remote-field">
                  <span>File Conflict Handling</span>
                  <select
                    className="sutra-status-select"
                    value={conflictPolicy}
                    onChange={(e) =>
                      setConflictPolicy(e.target.value as ConflictPolicy)
                    }
                  >
                    <option value="keep-both">Keep Both (suffix)</option>
                    <option value="replace">Replace Existing</option>
                    <option value="skip">Skip Existing</option>
                  </select>
                </label>
              </div>

              <label className="sutra-remote-checkbox">
                <input
                  type="checkbox"
                  checked={preserveStructure}
                  onChange={(e) => setPreserveStructure(e.target.checked)}
                />
                <span>Preserve folder structure when downloading</span>
              </label>

              {lastDownloadResult ? (
                <div className="sutra-remote-test-ok" role="status">
                  <CheckCircle2 size={14} />
                  <span>
                    Downloaded {lastDownloadResult.items.length} file(s) (
                    {formatBytes(lastDownloadResult.totalBytesDownloaded)}).
                    {lastDownloadResult.failed.length > 0 ? (
                      <button
                        type="button"
                        className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                        onClick={() => {
                          void handleDownload(
                            lastDownloadResult.failed.map(
                              (f) => f.relativePath,
                            ),
                          );
                        }}
                      >
                        Retry Failed
                      </button>
                    ) : null}
                  </span>
                </div>
              ) : null}

              <div className="sutra-remote-action-bar">
                <span className="sutra-remote-muted">
                  {selectedRemotePaths.size} remote item(s) selected
                </span>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--primary sutra-btn--sm"
                  disabled={
                    isDownloading ||
                    selectedRemotePaths.size === 0 ||
                    !destDir.trim()
                  }
                  onClick={() => {
                    void handleDownload();
                  }}
                >
                  <Download size={12} />
                  <span>
                    {isDownloading
                      ? "Downloading..."
                      : "Download All Selected"}
                  </span>
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

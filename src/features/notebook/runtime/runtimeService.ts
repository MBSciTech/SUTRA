import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ArtifactDownloadRequest,
  ArtifactDownloadResult,
  AutoArtifactRetrievalResult,
  PersistedNotebookBinding,
  PreparedExecutionRequest,
  PreparedExecutionResult,
  RemoteArtifactSnapshotEntry,
  RemoteAutoSyncPreferences,
  RemoteAutoSyncStatusEvent,
  RemoteConnectRequest,
  RemoteConnectionStatusEvent,
  RemoteConnectionTestResult,
  RemoteFileEntry,
  RemotePathMapping,
  RemoteProfileSummary,
  RemoteProviderId,
  RemoteRuntimeInfo,
  RemoteSyncConfig,
  RemoteTransferProgressEvent,
  SyncExecutionResult,
  SyncPlanResult,
  TrustedLocalRoot,
} from "@/features/notebook/runtime/remoteConnectionTypes";

export function listRemoteProfiles(): Promise<RemoteProfileSummary[]> {
  return invoke<RemoteProfileSummary[]>("remote_list_profiles");
}

export function deleteRemoteProfile(profileId: string): Promise<void> {
  return invoke<void>("remote_delete_profile", { profileId });
}

export function testRemoteConnection(
  providerId: RemoteProviderId,
  connectionUrl: string,
  authToken?: string,
): Promise<RemoteConnectionTestResult> {
  return invoke<RemoteConnectionTestResult>("remote_test_connection", {
    providerId,
    connectionUrl,
    authToken: authToken?.trim() ? authToken.trim() : null,
  });
}

export function connectRemoteProfile(
  request: RemoteConnectRequest,
): Promise<RemoteRuntimeInfo> {
  return invoke<RemoteRuntimeInfo>("remote_connect", { request });
}

export function disconnectRemoteProfile(profileId: string): Promise<void> {
  return invoke<void>("remote_disconnect", { profileId });
}

export function getRemoteRuntimeInfo(
  profileId: string,
): Promise<RemoteRuntimeInfo> {
  return invoke<RemoteRuntimeInfo>("remote_get_runtime_info", { profileId });
}

export function listRemoteKernels(
  profileId: string,
): Promise<RemoteConnectionTestResult> {
  return invoke<RemoteConnectionTestResult>("remote_list_kernels", {
    profileId,
  });
}

export function startRemoteKernel(
  profileId: string,
  sessionKey: string,
  kernelName?: string,
  reuseKernelId?: string | null,
): Promise<RemoteRuntimeInfo> {
  return invoke<RemoteRuntimeInfo>("remote_start_kernel", {
    profileId,
    sessionKey,
    kernelName: kernelName ?? null,
    reuseKernelId: reuseKernelId ?? null,
  });
}

export function inspectRemoteRuntime(
  profileId: string,
  sessionKey: string,
): Promise<RemoteRuntimeInfo> {
  return invoke<RemoteRuntimeInfo>("remote_inspect_runtime", {
    profileId,
    sessionKey,
  });
}

export function executeRemoteCell(
  profileId: string,
  sessionKey: string,
  requestId: string,
  cellId: string,
  code: string,
): Promise<void> {
  return invoke<void>("remote_execute_cell", {
    profileId,
    sessionKey,
    requestId,
    cellId,
    code,
  });
}

export function interruptRemoteKernel(
  profileId: string,
  sessionKey: string,
): Promise<void> {
  return invoke<void>("remote_interrupt_kernel", { profileId, sessionKey });
}

export function restartRemoteKernel(
  profileId: string,
  sessionKey: string,
): Promise<void> {
  return invoke<void>("remote_restart_kernel", { profileId, sessionKey });
}

export function shutdownRemoteKernel(
  profileId: string,
  sessionKey: string,
): Promise<void> {
  return invoke<void>("remote_shutdown_kernel", { profileId, sessionKey });
}

export function getRemoteSyncConfig(
  scopeKey: string,
  profileId?: string,
  remoteWorkingDir?: string,
): Promise<RemoteSyncConfig> {
  return invoke<RemoteSyncConfig>("remote_get_sync_config", {
    scopeKey,
    profileId: profileId ?? null,
    remoteWorkingDir: remoteWorkingDir ?? null,
  });
}

export function saveRemoteSyncConfig(config: RemoteSyncConfig): Promise<void> {
  return invoke<void>("remote_save_sync_config", { config });
}

export function planRemoteSync(
  workspaceRoot: string,
  config: RemoteSyncConfig,
): Promise<SyncPlanResult> {
  return invoke<SyncPlanResult>("remote_plan_sync", {
    workspaceRoot,
    config,
  });
}

export function runRemoteSync(
  workspaceRoot: string,
  config: RemoteSyncConfig,
): Promise<[SyncExecutionResult, RemoteSyncConfig]> {
  return invoke<[SyncExecutionResult, RemoteSyncConfig]>("remote_run_sync", {
    workspaceRoot,
    config,
  });
}

export function syncSingleNotebookFile(
  profileId: string,
  localNotebookPath: string,
  remoteWorkingDir: string,
): Promise<string> {
  return invoke<string>("remote_sync_notebook_file", {
    profileId,
    localNotebookPath,
    remoteWorkingDir,
  });
}

export function listRemoteFiles(
  profileId: string,
  remoteDir: string,
): Promise<RemoteFileEntry[]> {
  return invoke<RemoteFileEntry[]>("remote_list_files", {
    profileId,
    remoteDir,
  });
}

export function downloadRemoteArtifacts(
  request: ArtifactDownloadRequest,
): Promise<ArtifactDownloadResult> {
  return invoke<ArtifactDownloadResult>("remote_download_artifacts", {
    request,
  });
}

export function cancelRemoteTransfer(transferId: string): Promise<boolean> {
  return invoke<boolean>("remote_cancel_transfer", { transferId });
}

export function getNotebookBinding(
  notebookKey: string,
): Promise<PersistedNotebookBinding | null> {
  return invoke<PersistedNotebookBinding | null>(
    "remote_get_notebook_binding",
    { notebookKey },
  );
}

export function saveNotebookBinding(
  binding: PersistedNotebookBinding,
): Promise<void> {
  return invoke<void>("remote_save_notebook_binding", { binding });
}

export function onRemoteConnectionStatus(
  handler: (event: RemoteConnectionStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<RemoteConnectionStatusEvent>(
    "remote://connection-status",
    (ev) => {
      handler(ev.payload);
    },
  );
}

export function onRemoteTransferProgress(
  handler: (event: RemoteTransferProgressEvent) => void,
): Promise<UnlistenFn> {
  return listen<RemoteTransferProgressEvent>(
    "remote://transfer-progress",
    (ev) => {
      handler(ev.payload);
    },
  );
}

export function onRemoteAutoSyncStatus(
  handler: (event: RemoteAutoSyncStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<RemoteAutoSyncStatusEvent>(
    "remote://auto-sync-status",
    (ev) => {
      handler(ev.payload);
    },
  );
}

export function listTrustedRoots(): Promise<TrustedLocalRoot[]> {
  return invoke<TrustedLocalRoot[]>("remote_list_trusted_roots");
}

export function addTrustedRoot(
  rootPath: string,
  label?: string,
): Promise<TrustedLocalRoot> {
  return invoke<TrustedLocalRoot>("remote_add_trusted_root", {
    rootPath,
    label: label ?? null,
  });
}

export function removeTrustedRoot(rootId: string): Promise<void> {
  return invoke<void>("remote_remove_trusted_root", { rootId });
}

export function getAutoSyncPrefs(): Promise<RemoteAutoSyncPreferences> {
  return invoke<RemoteAutoSyncPreferences>("remote_get_auto_sync_prefs");
}

export function saveAutoSyncPrefs(
  prefs: RemoteAutoSyncPreferences,
): Promise<void> {
  return invoke<void>("remote_save_auto_sync_prefs", { prefs });
}

export function listRemotePathMappings(
  profileId: string,
  scopeKey: string,
): Promise<RemotePathMapping[]> {
  return invoke<RemotePathMapping[]>("remote_list_path_mappings", {
    profileId,
    scopeKey,
  });
}

export function prepareRemoteCellExecution(
  request: PreparedExecutionRequest,
): Promise<PreparedExecutionResult> {
  return invoke<PreparedExecutionResult>("remote_prepare_cell_execution", {
    request,
  });
}

export function snapshotRemoteArtifacts(
  profileId: string,
  remoteWorkingDir: string,
): Promise<RemoteArtifactSnapshotEntry[]> {
  return invoke<RemoteArtifactSnapshotEntry[]>("remote_snapshot_artifacts", {
    profileId,
    remoteWorkingDir,
  });
}

export function collectGeneratedRemoteArtifacts(params: {
  profileId: string;
  remoteWorkingDir: string;
  workspaceRoot: string | null;
  beforeSnapshot: RemoteArtifactSnapshotEntry[];
  ignoredContentsPaths: string[];
}): Promise<AutoArtifactRetrievalResult> {
  return invoke<AutoArtifactRetrievalResult>(
    "remote_collect_generated_artifacts",
    {
      profileId: params.profileId,
      remoteWorkingDir: params.remoteWorkingDir,
      workspaceRoot: params.workspaceRoot,
      beforeSnapshot: params.beforeSnapshot,
      ignoredContentsPaths: params.ignoredContentsPaths,
    },
  );
}

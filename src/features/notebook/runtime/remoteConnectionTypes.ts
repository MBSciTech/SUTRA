export type RemoteProviderId = "kaggle" | "jupyter";

export type RemoteConnectionStatus =
  | "disconnected"
  | "connecting"
  | "connected"
  | "reconnecting"
  | "expired"
  | "error";

export interface RemoteConnectRequest {
  profileId?: string;
  providerId: RemoteProviderId;
  profileName: string;
  connectionUrl?: string;
  authToken?: string;
  remoteWorkingDir?: string;
  useSavedCredentials: boolean;
}

export interface RemoteProfileSummary {
  id: string;
  providerId: RemoteProviderId;
  profileName: string;
  sanitizedEndpoint: string;
  credentialKey: string;
  hasSavedCredential: boolean;
  remoteWorkingDir: string;
  lastConnectedAt: number | null;
  lastRuntimeSummary: string | null;
  lastStatus: string;
}

export interface RemoteKernelSpec {
  name: string;
  displayName: string;
  language: string;
}

export interface RemoteRunningKernel {
  id: string;
  name: string;
  executionState: string;
  lastActivity: string | null;
}

export interface RemoteConnectionTestResult {
  reachable: boolean;
  providerId: RemoteProviderId;
  sanitizedEndpoint: string;
  serverVersion: string | null;
  kernelspecs: RemoteKernelSpec[];
  runningKernels: RemoteRunningKernel[];
  detectedWorkingDir: string | null;
  readOnlyInputs: string[];
  message: string;
}

export interface RemoteGpuInfo {
  index: number;
  name: string;
  totalMemoryMb: number | null;
  freeMemoryMb: number | null;
}

export interface RemoteRuntimeInfo {
  profileId: string;
  providerId: RemoteProviderId;
  connectionStatus: RemoteConnectionStatus;
  sanitizedEndpoint: string;
  serverVersion: string | null;
  kernelId: string | null;
  kernelName: string | null;
  pythonVersion: string | null;
  pythonExecutable: string | null;
  platformInfo: string | null;
  gpuAvailable: boolean;
  gpuCount: number;
  gpus: RemoteGpuInfo[];
  cudaAvailable: boolean;
  cudaVersion: string | null;
  torchVersion: string | null;
  systemMemoryTotalMb: number | null;
  systemMemoryAvailableMb: number | null;
  remoteWorkingDir: string;
  remoteCwd: string | null;
  readOnlyInputs: string[];
  sessionStatus: string;
  lastError: string | null;
}

export interface RemoteConnectionStatusEvent {
  profileId: string;
  providerId: RemoteProviderId;
  status: RemoteConnectionStatus;
  message: string | null;
  runtime: RemoteRuntimeInfo | null;
}

export interface SyncManifestEntry {
  relativePath: string;
  remotePath: string;
  sha256: string;
  sizeBytes: number;
  syncedAt: number;
}

export interface RemoteSyncConfig {
  scopeKey: string;
  profileId: string;
  remoteWorkingDir: string;
  selectedPaths: string[];
  exclusions: string[];
  maxFileSizeMb: number;
  autoSyncNotebook: boolean;
  paused: boolean;
  allowSensitivePaths: string[];
  lastSyncedAt: number | null;
  manifest: Record<string, SyncManifestEntry>;
}

export type SyncItemDisposition =
  | "upload"
  | "skip-unchanged"
  | "excluded"
  | "sensitive-blocked"
  | "too-large";

export interface SyncPlanItem {
  relativePath: string;
  localPath: string;
  remotePath: string;
  sizeBytes: number;
  sha256: string | null;
  disposition: SyncItemDisposition;
  reason: string;
}

export interface SyncPlanResult {
  totalFiles: number;
  uploadCount: number;
  uploadBytes: number;
  unchangedCount: number;
  excludedCount: number;
  sensitiveWarnings: SyncPlanItem[];
  oversizedItems: SyncPlanItem[];
  items: SyncPlanItem[];
}

export interface SyncFailureItem {
  relativePath: string;
  error: string;
}

export interface SyncExecutionResult {
  transferId: string;
  uploadedFiles: string[];
  skippedUnchanged: number;
  failedFiles: SyncFailureItem[];
  cancelled: boolean;
  totalBytesUploaded: number;
  completedAt: number;
}

export interface RemoteFileEntry {
  name: string;
  path: string;
  kind: "file" | "directory" | "notebook" | string;
  size: number | null;
  lastModified: string | null;
  writable: boolean;
  isKaggleInput: boolean;
}

export type ConflictPolicy = "keep-both" | "replace" | "skip";

export interface ArtifactDownloadRequest {
  profileId: string;
  remotePaths: string[];
  localDestinationDir: string;
  conflictPolicy: ConflictPolicy;
  preserveStructure: boolean;
  remoteBaseStrip: string | null;
}

export interface DownloadedArtifactItem {
  remotePath: string;
  localPath: string;
  sizeBytes: number;
  sha256: string;
  resolution: "written" | "replaced" | "kept-both" | "skipped" | string;
}

export interface ArtifactDownloadResult {
  transferId: string;
  items: DownloadedArtifactItem[];
  failed: SyncFailureItem[];
  cancelled: boolean;
  totalBytesDownloaded: number;
}

export interface RemoteTransferProgressEvent {
  transferId: string;
  direction: "upload" | "download" | string;
  status: "running" | "completed" | "failed" | "cancelled" | string;
  currentFile: string | null;
  completedFiles: number;
  totalFiles: number;
  bytesTransferred: number;
  totalBytes: number;
  message: string | null;
}

export interface PersistedNotebookBinding {
  notebookKey: string;
  runtimeMode: "local" | "remote";
  profileId: string | null;
  remoteKernelId: string | null;
  remoteKernelName: string | null;
}

export interface TrustedLocalRoot {
  id: string;
  rootPath: string;
  label: string;
  remoteSubdir: string;
  addedAt: number;
}

export interface RemotePathMapping {
  profileId: string;
  scopeKey: string;
  localPath: string;
  remotePath: string;
  kind: string;
  sha256: string;
  sizeBytes: number;
  lastSyncedAt: number;
}

export interface RemoteAutoSyncPreferences {
  autoSyncEnabled: boolean;
  largeFileConfirmMb: number;
  exclusions: string[];
  autoRetrieveOutputs: boolean;
  outputDestinationDir: string | null;
  conflictPolicy: ConflictPolicy;
}

export type PathReferenceStatus =
  | "ready"
  | "uploaded"
  | "cached"
  | "needs-trust"
  | "needs-sensitive-approval"
  | "needs-large-approval"
  | "missing"
  | "failed";

export interface DetectedPathReference {
  originalText: string;
  localPath: string;
  remotePath: string;
  remoteContentsPath: string;
  kind: "file" | "directory" | string;
  sizeBytes: number;
  sha256: string | null;
  status: PathReferenceStatus;
  changeState: string;
  lastSyncedAt: number | null;
  lineNumber: number;
  error: string | null;
}

export interface TrustApprovalPrompt {
  suggestedRoot: string;
  label: string;
  referencedPaths: string[];
  reason: string;
}

export interface LargeFileApprovalPrompt {
  localPath: string;
  remotePath: string;
  sizeBytes: number;
  fileCount: number;
}

export interface PreparedExecutionRequest {
  profileId: string;
  sessionKey: string;
  cellId: string;
  scopeKey: string;
  workspaceRoot: string | null;
  notebookDir: string | null;
  remoteWorkingDir: string;
  code: string;
  sessionApprovedRoots: string[];
  approvedSensitivePaths: string[];
  approvedLargePaths: string[];
}

export interface PreparedExecutionResult {
  ready: boolean;
  transformedCode: string;
  originalCodePreserved: boolean;
  statusLabel: string;
  references: DetectedPathReference[];
  uploadedCount: number;
  reusedCount: number;
  totalUploadedBytes: number;
  needsTrustRoots: TrustApprovalPrompt[];
  needsSensitivePaths: DetectedPathReference[];
  needsLargeConfirm: LargeFileApprovalPrompt[];
  warnings: string[];
  errorMessage: string | null;
}

export interface RemoteAutoSyncStatusEvent {
  sessionKey: string;
  cellId: string;
  phase: string;
  label: string;
  completedFiles: number;
  totalFiles: number;
  message: string | null;
}

export interface RemoteArtifactSnapshotEntry {
  path: string;
  kind: string;
  size: number | null;
  lastModified: string | null;
}

export interface AutoArtifactRetrievalResult {
  detectedCount: number;
  downloaded: DownloadedArtifactItem[];
  failed: SyncFailureItem[];
  pendingManual: RemoteFileEntry[];
  message: string | null;
}

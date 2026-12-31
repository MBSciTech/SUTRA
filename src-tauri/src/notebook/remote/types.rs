use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RemoteProviderId {
    Kaggle,
    Jupyter,
}

impl RemoteProviderId {
    pub fn as_str(self) -> &'static str {
        match self {
            RemoteProviderId::Kaggle => "kaggle",
            RemoteProviderId::Jupyter => "jupyter",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum RemoteConnectionStatus {
    Disconnected,
    Connecting,
    Connected,
    Reconnecting,
    Expired,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConnectRequest {
    pub profile_id: Option<String>,
    pub provider_id: RemoteProviderId,
    pub profile_name: String,
    pub connection_url: Option<String>,
    pub auth_token: Option<String>,
    pub remote_working_dir: Option<String>,
    pub use_saved_credentials: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteProfileSummary {
    pub id: String,
    pub provider_id: RemoteProviderId,
    pub profile_name: String,
    pub sanitized_endpoint: String,
    pub credential_key: String,
    pub has_saved_credential: bool,
    pub remote_working_dir: String,
    pub last_connected_at: Option<i64>,
    pub last_runtime_summary: Option<String>,
    pub last_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteKernelSpec {
    pub name: String,
    pub display_name: String,
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRunningKernel {
    pub id: String,
    pub name: String,
    pub execution_state: String,
    pub last_activity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConnectionTestResult {
    pub reachable: bool,
    pub provider_id: RemoteProviderId,
    pub sanitized_endpoint: String,
    pub server_version: Option<String>,
    pub kernelspecs: Vec<RemoteKernelSpec>,
    pub running_kernels: Vec<RemoteRunningKernel>,
    pub detected_working_dir: Option<String>,
    pub read_only_inputs: Vec<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteGpuInfo {
    pub index: usize,
    pub name: String,
    pub total_memory_mb: Option<u64>,
    pub free_memory_mb: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRuntimeInfo {
    pub profile_id: String,
    pub provider_id: RemoteProviderId,
    pub connection_status: RemoteConnectionStatus,
    pub sanitized_endpoint: String,
    pub server_version: Option<String>,
    pub kernel_id: Option<String>,
    pub kernel_name: Option<String>,
    pub python_version: Option<String>,
    pub python_executable: Option<String>,
    pub platform_info: Option<String>,
    pub gpu_available: bool,
    pub gpu_count: usize,
    pub gpus: Vec<RemoteGpuInfo>,
    pub cuda_available: bool,
    pub cuda_version: Option<String>,
    pub torch_version: Option<String>,
    pub system_memory_total_mb: Option<u64>,
    pub system_memory_available_mb: Option<u64>,
    pub remote_working_dir: String,
    pub remote_cwd: Option<String>,
    pub read_only_inputs: Vec<String>,
    pub session_status: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteConnectionStatusEvent {
    pub profile_id: String,
    pub provider_id: RemoteProviderId,
    pub status: RemoteConnectionStatus,
    pub message: Option<String>,
    pub runtime: Option<RemoteRuntimeInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncManifestEntry {
    pub relative_path: String,
    pub remote_path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub synced_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSyncConfig {
    pub scope_key: String,
    pub profile_id: String,
    pub remote_working_dir: String,
    pub selected_paths: Vec<String>,
    pub exclusions: Vec<String>,
    pub max_file_size_mb: u64,
    pub auto_sync_notebook: bool,
    pub paused: bool,
    pub allow_sensitive_paths: Vec<String>,
    pub last_synced_at: Option<i64>,
    pub manifest: HashMap<String, SyncManifestEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SyncItemDisposition {
    Upload,
    SkipUnchanged,
    Excluded,
    SensitiveBlocked,
    TooLarge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlanItem {
    pub relative_path: String,
    pub local_path: String,
    pub remote_path: String,
    pub size_bytes: u64,
    pub sha256: Option<String>,
    pub disposition: SyncItemDisposition,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlanResult {
    pub total_files: usize,
    pub upload_count: usize,
    pub upload_bytes: u64,
    pub unchanged_count: usize,
    pub excluded_count: usize,
    pub sensitive_warnings: Vec<SyncPlanItem>,
    pub oversized_items: Vec<SyncPlanItem>,
    pub items: Vec<SyncPlanItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncExecutionResult {
    pub transfer_id: String,
    pub uploaded_files: Vec<String>,
    pub skipped_unchanged: usize,
    pub failed_files: Vec<SyncFailureItem>,
    pub cancelled: bool,
    pub total_bytes_uploaded: u64,
    pub completed_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncFailureItem {
    pub relative_path: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteFileEntry {
    pub name: String,
    pub path: String,
    pub kind: String, // "file" | "directory" | "notebook"
    pub size: Option<u64>,
    pub last_modified: Option<String>,
    pub writable: bool,
    pub is_kaggle_input: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictPolicy {
    KeepBoth,
    Replace,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDownloadRequest {
    pub profile_id: String,
    pub remote_paths: Vec<String>,
    pub local_destination_dir: String,
    pub conflict_policy: ConflictPolicy,
    pub preserve_structure: bool,
    pub remote_base_strip: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedArtifactItem {
    pub remote_path: String,
    pub local_path: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub resolution: String, // "written" | "replaced" | "kept-both" | "skipped"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactDownloadResult {
    pub transfer_id: String,
    pub items: Vec<DownloadedArtifactItem>,
    pub failed: Vec<SyncFailureItem>,
    pub cancelled: bool,
    pub total_bytes_downloaded: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteTransferProgressEvent {
    pub transfer_id: String,
    pub direction: String, // "upload" | "download"
    pub status: String,    // "running" | "completed" | "failed" | "cancelled"
    pub current_file: Option<String>,
    pub completed_files: usize,
    pub total_files: usize,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TrustedLocalRoot {
    pub id: String,
    pub root_path: String,
    pub label: String,
    pub remote_subdir: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemotePathMapping {
    pub profile_id: String,
    pub scope_key: String,
    pub local_path: String,
    pub remote_path: String,
    pub kind: String, // "file" | "directory"
    pub sha256: String,
    pub size_bytes: u64,
    pub last_synced_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAutoSyncPreferences {
    pub auto_sync_enabled: bool,
    pub large_file_confirm_mb: u64,
    pub exclusions: Vec<String>,
    pub auto_retrieve_outputs: bool,
    pub output_destination_dir: Option<String>,
    pub conflict_policy: ConflictPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PathReferenceStatus {
    Ready,
    Uploaded,
    Cached,
    NeedsTrust,
    NeedsSensitiveApproval,
    NeedsLargeApproval,
    Missing,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedPathReference {
    pub original_text: String,
    pub local_path: String,
    pub remote_path: String,
    pub remote_contents_path: String,
    pub kind: String, // "file" | "directory"
    pub size_bytes: u64,
    pub sha256: Option<String>,
    pub status: PathReferenceStatus,
    pub change_state: String, // "new" | "modified" | "unchanged" | "directory" | "blocked" | "missing"
    pub last_synced_at: Option<i64>,
    pub line_number: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustApprovalPrompt {
    pub suggested_root: String,
    pub label: String,
    pub referenced_paths: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LargeFileApprovalPrompt {
    pub local_path: String,
    pub remote_path: String,
    pub size_bytes: u64,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedExecutionRequest {
    pub profile_id: String,
    pub session_key: String,
    pub cell_id: String,
    pub scope_key: String,
    pub workspace_root: Option<String>,
    pub notebook_dir: Option<String>,
    pub remote_working_dir: String,
    pub code: String,
    #[serde(default)]
    pub session_approved_roots: Vec<String>,
    #[serde(default)]
    pub approved_sensitive_paths: Vec<String>,
    #[serde(default)]
    pub approved_large_paths: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedExecutionResult {
    pub ready: bool,
    pub transformed_code: String,
    pub original_code_preserved: bool,
    pub status_label: String, // "Files ready" | "Sync complete" | "Path not found" | "Upload failed" | ...
    pub references: Vec<DetectedPathReference>,
    pub uploaded_count: usize,
    pub reused_count: usize,
    pub total_uploaded_bytes: u64,
    pub needs_trust_roots: Vec<TrustApprovalPrompt>,
    pub needs_sensitive_paths: Vec<DetectedPathReference>,
    pub needs_large_confirm: Vec<LargeFileApprovalPrompt>,
    pub warnings: Vec<String>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAutoSyncStatusEvent {
    pub session_key: String,
    pub cell_id: String,
    pub phase: String, // "resolving" | "uploading" | "verifying" | "ready" | "error" | "retrieving" | "retrieved"
    pub label: String,
    pub completed_files: usize,
    pub total_files: usize,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteArtifactSnapshotEntry {
    pub path: String,
    pub kind: String,
    pub size: Option<u64>,
    pub last_modified: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoArtifactRetrievalResult {
    pub detected_count: usize,
    pub downloaded: Vec<DownloadedArtifactItem>,
    pub failed: Vec<SyncFailureItem>,
    pub pending_manual: Vec<RemoteFileEntry>,
    pub message: Option<String>,
}

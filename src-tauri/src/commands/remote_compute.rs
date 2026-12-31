use crate::filesystem::path_guard::canonicalize_clean;
use crate::notebook::remote::client::{test_remote_endpoint, RemoteEventSink};
use crate::notebook::remote::credentials::RemoteCredentialStore;
use crate::notebook::remote::manager::{
    default_sync_config, emit_transfer_progress, RemoteComputeManagerState,
};
use crate::notebook::remote::path_resolver::{compute_unique_remote_subdir, sanitize_slug};
use crate::notebook::remote::sync::default_exclusions_vec;
use crate::notebook::remote::types::{
    ArtifactDownloadRequest, ArtifactDownloadResult, AutoArtifactRetrievalResult, ConflictPolicy,
    PreparedExecutionRequest, PreparedExecutionResult, RemoteArtifactSnapshotEntry,
    RemoteAutoSyncPreferences, RemoteConnectRequest, RemoteConnectionTestResult, RemoteFileEntry,
    RemotePathMapping, RemoteProfileSummary, RemoteProviderId, RemoteRuntimeInfo, RemoteSyncConfig,
    SyncExecutionResult, SyncManifestEntry, SyncPlanResult, TrustedLocalRoot,
};
use crate::storage::db::{
    DatabaseState, PersistedNotebookBindingRecord, PersistedPathMappingRecord,
    PersistedRemoteProfileRecord, PersistedRemoteSyncConfigRecord, PersistedTrustedRootRecord,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::AppHandle;
use uuid::Uuid;

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[tauri::command]
pub fn remote_list_profiles(
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
) -> Result<Vec<RemoteProfileSummary>, String> {
    let rows = db.list_remote_profiles()?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let provider_id = if r.provider_id.eq_ignore_ascii_case("jupyter") {
                RemoteProviderId::Jupyter
            } else {
                RemoteProviderId::Kaggle
            };
            let live_status = remote
                .get_runtime_info(&r.id)
                .map(|rt| {
                    serde_json::to_value(rt.connection_status)
                        .ok()
                        .and_then(|v| v.as_str().map(ToString::to_string))
                        .unwrap_or_else(|| r.last_status.clone())
                })
                .unwrap_or(r.last_status);
            RemoteProfileSummary {
                has_saved_credential: remote.credentials.has_secret(&r.credential_key),
                id: r.id,
                provider_id,
                profile_name: r.profile_name,
                sanitized_endpoint: r.sanitized_endpoint,
                credential_key: r.credential_key,
                remote_working_dir: r.remote_working_dir,
                last_connected_at: r.last_connected_at,
                last_runtime_summary: r.last_runtime_summary,
                last_status: live_status,
            }
        })
        .collect())
}

#[tauri::command]
pub async fn remote_delete_profile(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
) -> Result<(), String> {
    let sink = RemoteEventSink::Tauri(app);
    remote.disconnect_profile_async(&sink, &profile_id).await;
    let cred_key = RemoteCredentialStore::credential_key_for_profile(&profile_id);
    remote.credentials.delete_secret(&cred_key);
    db.delete_remote_profile(&profile_id)
}

#[tauri::command]
pub async fn remote_test_connection(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    provider_id: RemoteProviderId,
    connection_url: String,
    auth_token: Option<String>,
) -> Result<RemoteConnectionTestResult, String> {
    remote
        .test_connection_async(provider_id, &connection_url, auth_token.as_deref())
        .await
}

#[tauri::command]
pub async fn remote_connect(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    request: RemoteConnectRequest,
) -> Result<RemoteRuntimeInfo, String> {
    let sink = RemoteEventSink::Tauri(app);
    let (profile_id, runtime_info, test_res, _saved_in_os) =
        remote.connect_profile_async(sink, &request).await?;

    let cred_key = RemoteCredentialStore::credential_key_for_profile(&profile_id);
    let summary = format!(
        "Jupyter {} · {} kernelspec(s)",
        test_res.server_version.as_deref().unwrap_or("remote"),
        test_res.kernelspecs.len()
    );
    db.save_remote_profile(&PersistedRemoteProfileRecord {
        id: profile_id,
        provider_id: request.provider_id.as_str().to_string(),
        profile_name: if request.profile_name.trim().is_empty() {
            "Kaggle GPU Session".to_string()
        } else {
            request.profile_name.trim().to_string()
        },
        sanitized_endpoint: runtime_info.sanitized_endpoint.clone(),
        credential_key: cred_key,
        remote_working_dir: runtime_info.remote_working_dir.clone(),
        last_connected_at: Some(unix_now()),
        last_runtime_summary: Some(summary),
        last_status: "connected".to_string(),
    })?;

    Ok(runtime_info)
}

#[tauri::command]
pub async fn remote_disconnect(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
) -> Result<(), String> {
    let sink = RemoteEventSink::Tauri(app);
    remote.disconnect_profile_async(&sink, &profile_id).await;
    if let Ok(profiles) = db.list_remote_profiles() {
        if let Some(mut existing) = profiles.into_iter().find(|p| p.id == profile_id) {
            existing.last_status = "disconnected".to_string();
            let _ = db.save_remote_profile(&existing);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn remote_get_runtime_info(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
) -> Result<RemoteRuntimeInfo, String> {
    remote.get_runtime_info_async(&profile_id).await
}

#[tauri::command]
pub async fn remote_list_kernels(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
) -> Result<RemoteConnectionTestResult, String> {
    let sess = remote.get_session(&profile_id)?;
    test_remote_endpoint(remote.http_client(), &sess.endpoint).await
}

#[tauri::command]
pub async fn remote_start_kernel(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    session_key: String,
    kernel_name: Option<String>,
    reuse_kernel_id: Option<String>,
) -> Result<RemoteRuntimeInfo, String> {
    let sink = RemoteEventSink::Tauri(app);
    let rt = remote
        .start_remote_kernel_async(
            sink,
            &profile_id,
            &session_key,
            kernel_name.as_deref(),
            reuse_kernel_id.as_deref(),
        )
        .await?;

    if let Ok(profiles) = db.list_remote_profiles() {
        if let Some(mut existing) = profiles.into_iter().find(|p| p.id == profile_id) {
            let gpu_label = if rt.gpu_available {
                rt.gpus
                    .first()
                    .map(|g| g.name.clone())
                    .unwrap_or_else(|| "GPU".to_string())
            } else {
                "CPU".to_string()
            };
            existing.last_runtime_summary = Some(format!(
                "Python {} · {}",
                rt.python_version.as_deref().unwrap_or("?"),
                gpu_label
            ));
            let _ = db.save_remote_profile(&existing);
        }
    }
    Ok(rt)
}

#[tauri::command]
pub async fn remote_inspect_runtime(
    app: AppHandle,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    session_key: String,
) -> Result<RemoteRuntimeInfo, String> {
    let sink = RemoteEventSink::Tauri(app);
    remote
        .inspect_runtime_async(sink, &profile_id, &session_key)
        .await
}

#[tauri::command]
pub async fn remote_execute_cell(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    session_key: String,
    request_id: String,
    cell_id: String,
    code: String,
) -> Result<(), String> {
    remote
        .execute_remote_cell_async(&profile_id, &session_key, &request_id, &cell_id, &code)
        .await
}

#[tauri::command]
pub async fn remote_interrupt_kernel(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    session_key: String,
) -> Result<(), String> {
    remote
        .interrupt_remote_kernel_async(&profile_id, &session_key)
        .await
}

#[tauri::command]
pub async fn remote_restart_kernel(
    app: AppHandle,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    session_key: String,
) -> Result<(), String> {
    let sink = RemoteEventSink::Tauri(app);
    remote
        .restart_remote_kernel_async(sink, &profile_id, &session_key)
        .await
}

#[tauri::command]
pub async fn remote_shutdown_kernel(
    app: AppHandle,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    session_key: String,
) -> Result<(), String> {
    let sink = RemoteEventSink::Tauri(app);
    remote
        .shutdown_remote_kernel_async(&sink, &profile_id, &session_key)
        .await
}

#[tauri::command]
pub fn remote_get_sync_config(
    db: tauri::State<'_, DatabaseState>,
    scope_key: String,
    profile_id: Option<String>,
    remote_working_dir: Option<String>,
) -> Result<RemoteSyncConfig, String> {
    if let Some(rec) = db.load_remote_sync_config(&scope_key)? {
        let selected_paths =
            serde_json::from_str::<Vec<String>>(&rec.selected_paths_json).unwrap_or_default();
        let exclusions =
            serde_json::from_str::<Vec<String>>(&rec.exclusions_json).unwrap_or_default();
        let manifest =
            serde_json::from_str::<HashMap<String, SyncManifestEntry>>(&rec.synced_manifest_json)
                .unwrap_or_default();
        return Ok(RemoteSyncConfig {
            scope_key: rec.scope_key,
            profile_id: rec.profile_id,
            remote_working_dir: rec.remote_working_dir,
            selected_paths,
            exclusions,
            max_file_size_mb: rec.max_file_size_mb.max(1) as u64,
            auto_sync_notebook: rec.auto_sync_notebook,
            paused: rec.paused,
            allow_sensitive_paths: Vec::new(),
            last_synced_at: rec.last_synced_at,
            manifest,
        });
    }

    Ok(default_sync_config(
        &scope_key,
        profile_id.as_deref().unwrap_or("kaggle:default"),
        remote_working_dir.as_deref().unwrap_or("sutra-project"),
    ))
}

#[tauri::command]
pub fn remote_save_sync_config(
    db: tauri::State<'_, DatabaseState>,
    config: RemoteSyncConfig,
) -> Result<(), String> {
    db.save_remote_sync_config(&PersistedRemoteSyncConfigRecord {
        scope_key: config.scope_key,
        profile_id: config.profile_id,
        remote_working_dir: config.remote_working_dir,
        selected_paths_json: serde_json::to_string(&config.selected_paths)
            .unwrap_or_else(|_| "[]".to_string()),
        exclusions_json: serde_json::to_string(&config.exclusions)
            .unwrap_or_else(|_| "[]".to_string()),
        max_file_size_mb: config.max_file_size_mb as i64,
        auto_sync_notebook: config.auto_sync_notebook,
        paused: config.paused,
        last_synced_at: config.last_synced_at,
        synced_manifest_json: serde_json::to_string(&config.manifest)
            .unwrap_or_else(|_| "{}".to_string()),
    })
}

#[tauri::command]
pub async fn remote_plan_sync(
    workspace_root: String,
    config: RemoteSyncConfig,
) -> Result<SyncPlanResult, String> {
    tauri::async_runtime::spawn_blocking(move || build_sync_plan_cmd(&workspace_root, &config))
        .await
        .map_err(|err| format!("Sync plan task failed: {err}"))?
}

fn build_sync_plan_cmd(
    workspace_root: &str,
    config: &RemoteSyncConfig,
) -> Result<SyncPlanResult, String> {
    crate::notebook::remote::sync::build_sync_plan(workspace_root, config)
}

#[tauri::command]
pub async fn remote_run_sync(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    workspace_root: String,
    mut config: RemoteSyncConfig,
) -> Result<(SyncExecutionResult, RemoteSyncConfig), String> {
    let transfer_id = format!("sync-{}", Uuid::new_v4());
    let (res, next_manifest) = remote
        .run_sync_async(
            &config.profile_id,
            &workspace_root,
            &config,
            &transfer_id,
            |ev| emit_transfer_progress(&app, ev),
        )
        .await?;
    config.manifest = next_manifest;
    if !res.uploaded_files.is_empty() || res.skipped_unchanged > 0 {
        config.last_synced_at = Some(res.completed_at);
    }
    let _ = remote_save_sync_config(db, config.clone());
    Ok((res, config))
}

#[tauri::command]
pub async fn remote_sync_notebook_file(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    local_notebook_path: String,
    remote_working_dir: String,
) -> Result<String, String> {
    remote
        .sync_single_notebook_file_async(&profile_id, &local_notebook_path, &remote_working_dir)
        .await
}

#[tauri::command]
pub async fn remote_list_files(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    remote_dir: String,
) -> Result<Vec<RemoteFileEntry>, String> {
    remote
        .list_remote_files_async(&profile_id, &remote_dir)
        .await
}

#[tauri::command]
pub async fn remote_download_artifacts(
    app: AppHandle,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    request: ArtifactDownloadRequest,
) -> Result<ArtifactDownloadResult, String> {
    let transfer_id = format!("dl-{}", Uuid::new_v4());
    remote
        .download_remote_artifacts_async(&request.profile_id, &request, &transfer_id, |ev| {
            emit_transfer_progress(&app, ev)
        })
        .await
}

#[tauri::command]
pub fn remote_cancel_transfer(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    transfer_id: String,
) -> bool {
    remote.cancel_transfer(&transfer_id)
}

#[tauri::command]
pub fn remote_get_notebook_binding(
    db: tauri::State<'_, DatabaseState>,
    notebook_key: String,
) -> Result<Option<PersistedNotebookBindingRecord>, String> {
    db.load_notebook_binding(&notebook_key)
}

#[tauri::command]
pub fn remote_save_notebook_binding(
    db: tauri::State<'_, DatabaseState>,
    binding: PersistedNotebookBindingRecord,
) -> Result<(), String> {
    db.save_notebook_binding(&binding)
}

const AUTO_SYNC_PREFS_KEY: &str = "remote_auto_sync_prefs";

fn default_auto_sync_prefs() -> RemoteAutoSyncPreferences {
    RemoteAutoSyncPreferences {
        auto_sync_enabled: true,
        large_file_confirm_mb: 250,
        exclusions: default_exclusions_vec(),
        auto_retrieve_outputs: true,
        output_destination_dir: None,
        conflict_policy: ConflictPolicy::KeepBoth,
    }
}

#[tauri::command]
pub fn remote_list_trusted_roots(
    db: tauri::State<'_, DatabaseState>,
) -> Result<Vec<TrustedLocalRoot>, String> {
    let rows = db.list_trusted_roots()?;
    Ok(rows
        .into_iter()
        .map(|r| TrustedLocalRoot {
            id: r.id,
            root_path: r.root_path,
            label: r.label,
            remote_subdir: r.remote_subdir,
            added_at: r.added_at,
        })
        .collect())
}

#[tauri::command]
pub fn remote_add_trusted_root(
    db: tauri::State<'_, DatabaseState>,
    root_path: String,
    label: Option<String>,
) -> Result<TrustedLocalRoot, String> {
    let trimmed = root_path.trim();
    if trimmed.is_empty() {
        return Err("Trusted folder path must not be empty.".to_string());
    }
    let raw_path = Path::new(trimmed);
    if !raw_path.exists() {
        return Err(format!("Folder does not exist locally: {trimmed}"));
    }
    let target_dir = if raw_path.is_dir() {
        raw_path.to_path_buf()
    } else {
        raw_path
            .parent()
            .ok_or_else(|| "Unable to determine containing directory.".to_string())?
            .to_path_buf()
    };
    let canonical = canonicalize_clean(&target_dir)?;
    if canonical.components().count() <= 2 {
        return Err(
            "Refusing to trust an entire drive or top-level system root. Select a specific project folder instead."
                .to_string(),
        );
    }

    let existing = db.list_trusted_roots()?;
    let canon_str = canonical.to_string_lossy().into_owned();
    if let Some(found) = existing
        .iter()
        .find(|r| r.root_path.eq_ignore_ascii_case(&canon_str))
    {
        return Ok(TrustedLocalRoot {
            id: found.id.clone(),
            root_path: found.root_path.clone(),
            label: found.label.clone(),
            remote_subdir: found.remote_subdir.clone(),
            added_at: found.added_at,
        });
    }

    let used_subdirs: HashSet<String> = existing.iter().map(|r| r.remote_subdir.clone()).collect();
    let remote_subdir = compute_unique_remote_subdir(&canonical, &used_subdirs);
    let clean_label = label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            canonical
                .file_name()
                .and_then(|n| n.to_str())
                .map(sanitize_slug)
                .unwrap_or_else(|| "Trusted Folder".to_string())
        });
    let record = PersistedTrustedRootRecord {
        id: format!("root-{}", Uuid::new_v4()),
        root_path: canon_str,
        label: clean_label,
        remote_subdir,
        added_at: unix_now(),
    };
    db.save_trusted_root(&record)?;
    Ok(TrustedLocalRoot {
        id: record.id,
        root_path: record.root_path,
        label: record.label,
        remote_subdir: record.remote_subdir,
        added_at: record.added_at,
    })
}

#[tauri::command]
pub fn remote_remove_trusted_root(
    db: tauri::State<'_, DatabaseState>,
    root_id: String,
) -> Result<(), String> {
    db.remove_trusted_root(&root_id)
}

#[tauri::command]
pub fn remote_get_auto_sync_prefs(
    db: tauri::State<'_, DatabaseState>,
) -> Result<RemoteAutoSyncPreferences, String> {
    if let Some(raw) = db.get_preference(AUTO_SYNC_PREFS_KEY)? {
        if let Ok(parsed) = serde_json::from_str::<RemoteAutoSyncPreferences>(&raw) {
            return Ok(parsed);
        }
    }
    Ok(default_auto_sync_prefs())
}

#[tauri::command]
pub fn remote_save_auto_sync_prefs(
    db: tauri::State<'_, DatabaseState>,
    prefs: RemoteAutoSyncPreferences,
) -> Result<(), String> {
    let serialized = serde_json::to_string(&prefs)
        .map_err(|err| format!("Failed serializing auto-sync preferences: {err}"))?;
    db.set_preference(AUTO_SYNC_PREFS_KEY, &serialized)
}

#[tauri::command]
pub fn remote_list_path_mappings(
    db: tauri::State<'_, DatabaseState>,
    profile_id: String,
    scope_key: String,
) -> Result<Vec<RemotePathMapping>, String> {
    let rows = db.list_remote_path_mappings(&profile_id, &scope_key)?;
    Ok(rows
        .into_iter()
        .map(|r| RemotePathMapping {
            profile_id: r.profile_id,
            scope_key: r.scope_key,
            local_path: r.local_path,
            remote_path: r.remote_path,
            kind: r.kind,
            sha256: r.sha256,
            size_bytes: r.size_bytes.max(0) as u64,
            last_synced_at: r.last_synced_at,
        })
        .collect())
}

#[tauri::command]
pub async fn remote_prepare_cell_execution(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    request: PreparedExecutionRequest,
) -> Result<PreparedExecutionResult, String> {
    let trusted_roots = remote_list_trusted_roots(db.clone())?;
    let existing_mappings = remote_list_path_mappings(
        db.clone(),
        request.profile_id.clone(),
        request.scope_key.clone(),
    )?;
    let sync_cfg = remote_get_sync_config(
        db.clone(),
        request.scope_key.clone(),
        Some(request.profile_id.clone()),
        Some(request.remote_working_dir.clone()),
    )?;
    let prefs = remote_get_auto_sync_prefs(db.clone())?;

    let sink = RemoteEventSink::Tauri(app.clone());
    let (res, new_mappings) = remote
        .prepare_and_sync_cell_async(
            &sink,
            &request,
            &trusted_roots,
            &existing_mappings,
            &sync_cfg.manifest,
            &prefs,
            |ev| emit_transfer_progress(&app, ev),
        )
        .await?;

    for m in &new_mappings {
        let _ = db.save_remote_path_mapping(&PersistedPathMappingRecord {
            profile_id: m.profile_id.clone(),
            scope_key: m.scope_key.clone(),
            local_path: m.local_path.clone(),
            remote_path: m.remote_path.clone(),
            kind: m.kind.clone(),
            sha256: m.sha256.clone(),
            size_bytes: m.size_bytes as i64,
            last_synced_at: m.last_synced_at,
        });
    }

    Ok(res)
}

#[tauri::command]
pub async fn remote_snapshot_artifacts(
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    remote_working_dir: String,
) -> Result<Vec<RemoteArtifactSnapshotEntry>, String> {
    remote
        .snapshot_remote_workspace_async(&profile_id, &remote_working_dir)
        .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn remote_collect_generated_artifacts(
    app: AppHandle,
    db: tauri::State<'_, DatabaseState>,
    remote: tauri::State<'_, RemoteComputeManagerState>,
    profile_id: String,
    remote_working_dir: String,
    workspace_root: Option<String>,
    before_snapshot: Vec<RemoteArtifactSnapshotEntry>,
    ignored_contents_paths: Vec<String>,
) -> Result<AutoArtifactRetrievalResult, String> {
    let prefs = remote_get_auto_sync_prefs(db)?;
    if !prefs.auto_retrieve_outputs {
        return Ok(AutoArtifactRetrievalResult {
            detected_count: 0,
            downloaded: Vec::new(),
            failed: Vec::new(),
            pending_manual: Vec::new(),
            message: None,
        });
    }

    let dest_dir = prefs
        .output_destination_dir
        .clone()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            workspace_root.as_deref().map(|ws| {
                PathBuf::from(ws)
                    .join("outputs")
                    .to_string_lossy()
                    .into_owned()
            })
        });

    let Some(target_dir) = dest_dir else {
        return Ok(AutoArtifactRetrievalResult {
            detected_count: 0,
            downloaded: Vec::new(),
            failed: Vec::new(),
            pending_manual: Vec::new(),
            message: Some(
                "Configure a workspace or output destination directory in Settings to auto-download generated artifacts."
                    .to_string(),
            ),
        });
    };

    remote
        .collect_new_remote_artifacts_async(
            &profile_id,
            &remote_working_dir,
            &before_snapshot,
            &ignored_contents_paths,
            &target_dir,
            prefs.conflict_policy,
            prefs.large_file_confirm_mb,
            |ev| emit_transfer_progress(&app, ev),
        )
        .await
}

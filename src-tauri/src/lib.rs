mod ai;
mod commands;
mod debugging;
mod extensions;
mod filesystem;
mod git;
mod language;
mod notebook;
mod storage;
mod terminal;
mod workspace;

use crate::ai::orchestrator::AiAgentManagerState;
use crate::debugging::manager::DapManagerState;
use crate::extensions::manager::ExtensionManagerState;
use crate::git::coordinator::GitCoordinatorState;
use crate::language::manager::LspManagerState;
use crate::notebook::manager::NotebookManagerState;
use crate::notebook::remote::manager::RemoteComputeManagerState;
use crate::storage::db::DatabaseState;
use crate::terminal::pty::TerminalManagerState;
use crate::workspace::watcher::WorkspaceWatcherState;
use tauri::Manager;

/// Configures and launches the SUTRA Tauri runtime.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|err| format!("Failed to resolve SUTRA app data directory: {err}"))?;
            let db = DatabaseState::open(&data_dir.join("sutra.db"))?;
            app.manage(db);
            app.manage(WorkspaceWatcherState::new());
            app.manage(TerminalManagerState::new());
            app.manage(GitCoordinatorState::new());
            app.manage(NotebookManagerState::new());
            app.manage(RemoteComputeManagerState::new());
            app.manage(LspManagerState::new());
            app.manage(AiAgentManagerState::new());
            app.manage(DapManagerState::new());
            app.manage(ExtensionManagerState::new(data_dir.join("extensions")));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::files::open_file,
            commands::files::read_file,
            commands::files::save_file,
            commands::files::save_file_as,
            commands::workspace::pick_workspace_folder,
            commands::workspace::open_workspace,
            commands::workspace::close_workspace,
            commands::workspace::get_startup_workspace_state,
            commands::workspace::list_recent_workspaces,
            commands::workspace::remove_recent_workspace,
            commands::workspace::list_directory,
            commands::workspace::create_workspace_file_cmd,
            commands::workspace::create_workspace_folder_cmd,
            commands::workspace::rename_workspace_entry_cmd,
            commands::workspace::delete_workspace_entry_cmd,
            commands::workspace::reveal_workspace_entry_cmd,
            commands::workspace::save_workspace_session,
            commands::workspace::set_app_preference,
            commands::workspace::get_app_preference,
            commands::workspace::workspace_search_files,
            commands::workspace::workspace_search_text,
            commands::workspace::workspace_replace_in_files,
            commands::terminal::list_available_shells,
            commands::terminal::create_terminal_session,
            commands::terminal::write_terminal_input,
            commands::terminal::resize_terminal_session,
            commands::terminal::rename_terminal_session,
            commands::terminal::close_terminal_session,
            commands::terminal::restart_terminal_session,
            commands::terminal::save_panel_layout,
            commands::terminal::load_panel_layout,
            commands::terminal::save_terminal_workspace_state,
            commands::terminal::load_terminal_workspace_state,
            commands::git::git_discover_installation,
            commands::git::git_get_status,
            commands::git::git_init_repository,
            commands::git::git_stage_file,
            commands::git::git_unstage_file,
            commands::git::git_stage_all,
            commands::git::git_unstage_all,
            commands::git::git_discard_file,
            commands::git::git_get_file_diff,
            commands::git::git_apply_hunk,
            commands::git::git_commit,
            commands::git::git_list_branches,
            commands::git::git_create_branch,
            commands::git::git_switch_branch,
            commands::git::git_delete_branch,
            commands::git::git_merge_branch,
            commands::git::git_load_conflict_file,
            commands::git::git_save_conflict_resolution,
            commands::git::git_abort_merge,
            commands::git::git_get_history,
            commands::git::git_get_commit_details,
            commands::git::git_fetch,
            commands::git::git_pull,
            commands::git::git_push,
            commands::git::git_clone,
            commands::git::git_cancel_operation,
            commands::notebook::notebook_discover_kernels,
            commands::notebook::notebook_start_kernel,
            commands::notebook::notebook_execute_cell,
            commands::notebook::notebook_interrupt_kernel,
            commands::notebook::notebook_restart_kernel,
            commands::notebook::notebook_stop_kernel,
            commands::remote_compute::remote_list_profiles,
            commands::remote_compute::remote_delete_profile,
            commands::remote_compute::remote_test_connection,
            commands::remote_compute::remote_connect,
            commands::remote_compute::remote_disconnect,
            commands::remote_compute::remote_get_runtime_info,
            commands::remote_compute::remote_list_kernels,
            commands::remote_compute::remote_start_kernel,
            commands::remote_compute::remote_inspect_runtime,
            commands::remote_compute::remote_execute_cell,
            commands::remote_compute::remote_interrupt_kernel,
            commands::remote_compute::remote_restart_kernel,
            commands::remote_compute::remote_shutdown_kernel,
            commands::remote_compute::remote_get_sync_config,
            commands::remote_compute::remote_save_sync_config,
            commands::remote_compute::remote_plan_sync,
            commands::remote_compute::remote_run_sync,
            commands::remote_compute::remote_sync_notebook_file,
            commands::remote_compute::remote_list_files,
            commands::remote_compute::remote_download_artifacts,
            commands::remote_compute::remote_cancel_transfer,
            commands::remote_compute::remote_get_notebook_binding,
            commands::remote_compute::remote_save_notebook_binding,
            commands::remote_compute::remote_list_trusted_roots,
            commands::remote_compute::remote_add_trusted_root,
            commands::remote_compute::remote_remove_trusted_root,
            commands::remote_compute::remote_get_auto_sync_prefs,
            commands::remote_compute::remote_save_auto_sync_prefs,
            commands::remote_compute::remote_list_path_mappings,
            commands::remote_compute::remote_prepare_cell_execution,
            commands::remote_compute::remote_snapshot_artifacts,
            commands::remote_compute::remote_collect_generated_artifacts,
            commands::language::lsp_discover_servers,
            commands::language::lsp_update_server_config,
            commands::language::lsp_restart_server,
            commands::language::lsp_stop_workspace_servers,
            commands::language::lsp_did_open,
            commands::language::lsp_did_change,
            commands::language::lsp_did_save,
            commands::language::lsp_did_close,
            commands::language::lsp_completion,
            commands::language::lsp_hover,
            commands::language::lsp_goto,
            commands::language::lsp_references,
            commands::language::lsp_document_symbols,
            commands::language::lsp_workspace_symbols,
            commands::language::lsp_rename,
            commands::language::lsp_code_actions,
            commands::language::lsp_execute_command,
            commands::language::lsp_format_document,
            commands::language::lsp_semantic_tokens,
            commands::language::lsp_cancel_requests,
            commands::language::lsp_apply_unopened_file_edits,
            commands::language::lsp_workspace_key,
            commands::ai::ai_get_api_key_status,
            commands::ai::ai_save_api_key,
            commands::ai::ai_delete_api_key,
            commands::ai::ai_test_connection,
            commands::ai::ai_get_settings,
            commands::ai::ai_save_settings,
            commands::ai::ai_list_conversations,
            commands::ai::ai_create_conversation,
            commands::ai::ai_rename_conversation,
            commands::ai::ai_delete_conversation,
            commands::ai::ai_load_conversation_bundle,
            commands::ai::ai_preview_context,
            commands::ai::ai_send_prompt,
            commands::ai::ai_resolve_approval,
            commands::ai::ai_set_active_workspace,
            commands::ai::ai_resolve_editor_op,
            commands::ai::ai_cancel_task,
            commands::ai::ai_revert_journal_entry,
            commands::ai::ai_list_permission_rules,
            commands::ai::ai_revoke_permission_rule,
            commands::ai::ai_list_workspace_roots,
            commands::ai::ai_add_workspace_root,
            commands::ai::ai_remove_workspace_root,
            commands::ai::ai_get_usage_summary,
            commands::debugging::dap_discover_adapters,
            commands::debugging::dap_update_adapter_config,
            commands::debugging::dap_start_session,
            commands::debugging::dap_stop_session,
            commands::debugging::dap_set_breakpoints,
            commands::debugging::dap_continue,
            commands::debugging::dap_step_over,
            commands::debugging::dap_step_in,
            commands::debugging::dap_step_out,
            commands::debugging::dap_pause,
            commands::debugging::dap_get_threads,
            commands::debugging::dap_get_stack_trace,
            commands::debugging::dap_get_scopes,
            commands::debugging::dap_get_variables,
            commands::debugging::dap_evaluate,
            commands::extensions::ext_discover,
            commands::extensions::ext_pick_folder,
            commands::extensions::ext_install_from_folder,
            commands::extensions::ext_set_enabled,
            commands::extensions::ext_set_permissions,
            commands::extensions::ext_uninstall,
            commands::extensions::ext_scoped_read_file,
        ])
        .build(tauri::generate_context!())
        .expect("error while building SUTRA application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                app_handle.state::<TerminalManagerState>().shutdown_all();
                app_handle.state::<NotebookManagerState>().shutdown_all();
                app_handle
                    .state::<RemoteComputeManagerState>()
                    .shutdown_all();
                app_handle.state::<LspManagerState>().shutdown_all();
                app_handle.state::<AiAgentManagerState>().shutdown_all();
                app_handle.state::<DapManagerState>().shutdown_all();
                app_handle.state::<ExtensionManagerState>().shutdown_all();
            }
        });
}

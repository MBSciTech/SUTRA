mod commands;
mod filesystem;

/// Configures and launches the SUTRA Tauri runtime.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::files::open_file,
            commands::files::read_file,
            commands::files::save_file,
            commands::files::save_file_as,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SUTRA application");
}

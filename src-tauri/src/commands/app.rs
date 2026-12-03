use serde::Serialize;

/// Basic application metadata exposed to the frontend over Tauri IPC.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
}

fn format_platform() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };

    format!("{os} ({})", std::env::consts::ARCH)
}

/// Returns basic SUTRA application identity and host platform details.
#[tauri::command]
pub fn get_app_info(app: tauri::AppHandle) -> AppInfo {
    let package = app.package_info();
    let name = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| package.name.clone());

    AppInfo {
        name,
        version: package.version.to_string(),
        platform: format_platform(),
    }
}

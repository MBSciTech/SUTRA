import { invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "@/types/app";

/**
 * Fetches basic application metadata from the Rust backend over Tauri IPC.
 */
export async function fetchAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("get_app_info");
}

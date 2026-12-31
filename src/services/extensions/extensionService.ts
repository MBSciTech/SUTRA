import { invoke } from "@tauri-apps/api/core";
import type { ExtensionCapability } from "@sutra/plugin-api";
import type { ExtensionDescriptor } from "@/services/extensions/extensionTypes";

export function discoverExtensions(): Promise<ExtensionDescriptor[]> {
  return invoke<ExtensionDescriptor[]>("ext_discover");
}

export function pickExtensionFolder(): Promise<string | null> {
  return invoke<string | null>("ext_pick_folder");
}

export function installExtensionFromFolder(
  sourceFolder: string,
): Promise<ExtensionDescriptor> {
  return invoke<ExtensionDescriptor>("ext_install_from_folder", {
    sourceFolder,
  });
}

export function setExtensionEnabled(
  extensionId: string,
  enabled: boolean,
): Promise<void> {
  return invoke<void>("ext_set_enabled", { extensionId, enabled });
}

export function setExtensionPermissions(
  extensionId: string,
  permissions: ExtensionCapability[],
): Promise<ExtensionCapability[]> {
  return invoke<ExtensionCapability[]>("ext_set_permissions", {
    extensionId,
    permissions,
  });
}

export function uninstallExtension(extensionId: string): Promise<void> {
  return invoke<void>("ext_uninstall", { extensionId });
}

export function scopedExtensionReadFile(
  extensionId: string,
  workspaceRoot: string | null,
  relativePath: string,
): Promise<string> {
  return invoke<string>("ext_scoped_read_file", {
    extensionId,
    workspaceRoot,
    relativePath,
  });
}

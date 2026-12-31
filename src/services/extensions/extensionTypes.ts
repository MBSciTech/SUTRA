import type {
  ExtensionCapability,
  ExtensionPanelRenderModel,
  SutraExtensionManifest,
} from "@sutra/plugin-api";

export interface ExtensionDescriptor {
  manifest: SutraExtensionManifest;
  builtin: boolean;
  enabled: boolean;
  grantedPermissions: ExtensionCapability[];
  installPath: string | null;
  validationError: string | null;
}

export interface RegisteredExtensionCommand {
  extensionId: string;
  commandId: string;
  title: string;
  run: () => Promise<void> | void;
}

export interface ContributedExtensionPanel {
  extensionId: string;
  panelId: string;
  title: string;
  model: ExtensionPanelRenderModel;
}

export type ExtensionRuntimeStatus = "inactive" | "active" | "error";

export interface ExtensionRuntimeState {
  status: ExtensionRuntimeStatus;
  errorMessage: string | null;
}

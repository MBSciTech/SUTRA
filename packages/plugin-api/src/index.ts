export type ExtensionCapability =
  | "workspace:read"
  | "editor:read"
  | "commands:register"
  | "notifications:show"
  | "output:log"
  | "languages:register"
  | "panels:contribute";

export const ALLOWED_EXTENSION_CAPABILITIES: readonly ExtensionCapability[] = [
  "workspace:read",
  "editor:read",
  "commands:register",
  "notifications:show",
  "output:log",
  "languages:register",
  "panels:contribute",
];

export interface ExtensionCommandContribution {
  id: string;
  title: string;
}

export interface ExtensionPanelContribution {
  id: string;
  title: string;
}

export interface ExtensionLanguageContribution {
  id: string;
  label: string;
  extensions: string[];
}

export interface ExtensionContributes {
  commands?: ExtensionCommandContribution[];
  panels?: ExtensionPanelContribution[];
  languages?: ExtensionLanguageContribution[];
}

export interface SutraExtensionManifest {
  id: string;
  name: string;
  version: string;
  description: string;
  publisher: string;
  main: string;
  engines: {
    sutra: string;
  };
  activationEvents?: string[];
  permissions: ExtensionCapability[];
  contributes?: ExtensionContributes;
}

export interface Disposable {
  dispose: () => void;
}

export interface ActiveDocumentSnapshot {
  path: string | null;
  name: string;
  language: string;
  lineCount: number;
  isDirty: boolean;
}

export interface ExtensionPanelMetric {
  label: string;
  value: string;
}

export interface ExtensionPanelRenderModel {
  heading: string;
  summary: string;
  metrics: ExtensionPanelMetric[];
}

export interface ExtensionActivationContext {
  readonly extensionId: string;
  readonly grantedPermissions: readonly ExtensionCapability[];
  readonly subscriptions: Disposable[];
  workspace: {
    getWorkspaceRoot: () => string | null;
    readFile: (relativePath: string) => Promise<string>;
  };
  editor: {
    getActiveDocument: () => ActiveDocumentSnapshot | null;
  };
  commands: {
    registerCommand: (
      commandId: string,
      handler: () => Promise<void> | void,
    ) => Disposable;
  };
  panels: {
    setPanelContent: (
      panelId: string,
      model: ExtensionPanelRenderModel,
    ) => void;
  };
  notifications: {
    showInfo: (message: string) => void;
    showError: (message: string) => void;
  };
  output: {
    appendLine: (line: string) => void;
  };
}

export interface SutraExtensionModule {
  activate: (context: ExtensionActivationContext) => Promise<void> | void;
  deactivate?: () => Promise<void> | void;
}

export class ExtensionPermissionError extends Error {
  readonly extensionId: string;
  readonly capability: ExtensionCapability;

  constructor(extensionId: string, capability: ExtensionCapability) {
    super(
      `Extension '${extensionId}' lacks required permission '${capability}'.`,
    );
    this.name = "ExtensionPermissionError";
    this.extensionId = extensionId;
    this.capability = capability;
  }
}

export function assertExtensionCapability(
  extensionId: string,
  granted: readonly ExtensionCapability[],
  required: ExtensionCapability,
): void {
  if (!granted.includes(required)) {
    throw new ExtensionPermissionError(extensionId, required);
  }
}

const VALID_ID_RE = /^[a-z0-9][a-z0-9.-]{2,63}$/;

export function validateExtensionManifest(
  raw: unknown,
): { ok: true; manifest: SutraExtensionManifest } | { ok: false; error: string } {
  if (!raw || typeof raw !== "object") {
    return { ok: false, error: "Manifest must be a JSON object." };
  }
  const obj = raw as Record<string, unknown>;
  const id = typeof obj.id === "string" ? obj.id.trim() : "";
  if (!VALID_ID_RE.test(id)) {
    return {
      ok: false,
      error: "Manifest 'id' must be 3-64 lowercase alphanumeric/dot/hyphen characters.",
    };
  }
  const name = typeof obj.name === "string" ? obj.name.trim() : "";
  if (!name) {
    return { ok: false, error: "Manifest 'name' is required." };
  }
  const version = typeof obj.version === "string" ? obj.version.trim() : "";
  if (!/^\d+\.\d+\.\d+([-.][A-Za-z0-9.]+)?$/.test(version)) {
    return { ok: false, error: "Manifest 'version' must follow semver (e.g. 0.1.0)." };
  }
  const main = typeof obj.main === "string" ? obj.main.trim() : "";
  if (
    !main ||
    main.startsWith("/") ||
    main.startsWith("\\") ||
    main.includes("..") ||
    /^[A-Za-z]:/.test(main)
  ) {
    return {
      ok: false,
      error: "Manifest 'main' must be a safe relative entry path without '..'.",
    };
  }

  const rawPerms = Array.isArray(obj.permissions) ? obj.permissions : [];
  const permissions: ExtensionCapability[] = [];
  for (const p of rawPerms) {
    if (
      typeof p !== "string" ||
      !(ALLOWED_EXTENSION_CAPABILITIES as readonly string[]).includes(p)
    ) {
      return {
        ok: false,
        error: `Unsupported or unknown extension permission: '${String(p)}'.`,
      };
    }
    if (!permissions.includes(p as ExtensionCapability)) {
      permissions.push(p as ExtensionCapability);
    }
  }

  const enginesObj =
    obj.engines && typeof obj.engines === "object"
      ? (obj.engines as Record<string, unknown>)
      : {};
  const sutraEngine =
    typeof enginesObj.sutra === "string" && enginesObj.sutra.trim()
      ? enginesObj.sutra.trim()
      : "";
  if (!sutraEngine) {
    return { ok: false, error: "Manifest 'engines.sutra' is required." };
  }

  return {
    ok: true,
    manifest: {
      id,
      name,
      version,
      description:
        typeof obj.description === "string" ? obj.description.trim() : "",
      publisher:
        typeof obj.publisher === "string" && obj.publisher.trim()
          ? obj.publisher.trim()
          : "unknown",
      main,
      engines: { sutra: sutraEngine },
      activationEvents: Array.isArray(obj.activationEvents)
        ? obj.activationEvents.filter(
            (e): e is string => typeof e === "string",
          )
        : undefined,
      permissions,
      contributes:
        obj.contributes && typeof obj.contributes === "object"
          ? (obj.contributes as ExtensionContributes)
          : undefined,
    },
  };
}

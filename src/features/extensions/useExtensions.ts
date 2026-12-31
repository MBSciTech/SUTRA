import type {
  ActiveDocumentSnapshot,
  ExtensionCapability,
} from "@sutra/plugin-api";
import { useCallback, useEffect, useRef, useState } from "react";
import { ExtensionHost } from "@/features/extensions/extensionHost";
import {
  discoverExtensions,
  installExtensionFromFolder,
  pickExtensionFolder,
  scopedExtensionReadFile,
  setExtensionEnabled,
  setExtensionPermissions,
  uninstallExtension,
} from "@/services/extensions/extensionService";
import type {
  ContributedExtensionPanel,
  ExtensionDescriptor,
  ExtensionRuntimeState,
  RegisteredExtensionCommand,
} from "@/services/extensions/extensionTypes";

export function useExtensions(params: {
  workspaceRoot: string | null;
  activeDocument: ActiveDocumentSnapshot | null;
  onLog?: (source: string, level: "info" | "warn" | "error", message: string) => void;
  onNotify?: (tone: "info" | "error", message: string) => void;
}) {
  const { workspaceRoot, activeDocument, onLog, onNotify } = params;

  const [extensions, setExtensions] = useState<ExtensionDescriptor[]>([]);
  const [commands, setCommands] = useState<RegisteredExtensionCommand[]>([]);
  const [panels, setPanels] = useState<ContributedExtensionPanel[]>([]);
  const [runtimeStates, setRuntimeStates] = useState<
    Record<string, ExtensionRuntimeState>
  >({});

  const hostRef = useRef<ExtensionHost | null>(null);
  if (!hostRef.current) {
    const host = new ExtensionHost();
    // Register first-party optional reference extension lazily through controlled @sutra/plugin-api
    host.registerModuleLoader("sutra.workspace-stats", async () => {
      const mod = await import("../../../extensions/sutra-workspace-stats/src/index");
      return mod.default;
    });
    hostRef.current = host;
  }

  const wsRef = useRef(workspaceRoot);
  wsRef.current = workspaceRoot;
  const docRef = useRef(activeDocument);
  docRef.current = activeDocument;
  const logRef = useRef(onLog);
  logRef.current = onLog;
  const notifyRef = useRef(onNotify);
  notifyRef.current = onNotify;

  const syncFromHost = useCallback((descriptors: ExtensionDescriptor[]) => {
    const host = hostRef.current!;
    setCommands(host.listCommands());
    setPanels(host.listPanels());
    const st: Record<string, ExtensionRuntimeState> = {};
    for (const d of descriptors) {
      st[d.manifest.id] = host.getState(d.manifest.id);
    }
    setRuntimeStates(st);
  }, []);

  const refreshAndReconcile = useCallback(async () => {
    try {
      const found = await discoverExtensions();
      if (!Array.isArray(found)) return;
      setExtensions(found);
      await hostRef.current!.reconcile(found, {
        getWorkspaceRoot: () => wsRef.current,
        getActiveDocument: () => docRef.current,
        readWorkspaceFile: (extId, relPath) =>
          scopedExtensionReadFile(extId, wsRef.current, relPath),
        showNotification: (tone, message) => notifyRef.current?.(tone, message),
        appendOutput: (line) => logRef.current?.("Extensions", "info", line),
      });
      syncFromHost(found);
    } catch {
      // Extensions subsystem must remain silent/resilient if IPC unavailable
    }
  }, [syncFromHost]);

  useEffect(() => {
    void refreshAndReconcile();
  }, [
    refreshAndReconcile,
    workspaceRoot,
    activeDocument?.path,
    activeDocument?.lineCount,
  ]);

  const toggleEnabled = useCallback(
    async (extensionId: string, enabled: boolean) => {
      try {
        await setExtensionEnabled(extensionId, enabled);
        await refreshAndReconcile();
      } catch (err) {
        notifyRef.current?.(
          "error",
          err instanceof Error ? err.message : "Failed toggling extension.",
        );
      }
    },
    [refreshAndReconcile],
  );

  const togglePermission = useCallback(
    async (
      extensionId: string,
      cap: ExtensionCapability,
      currentlyGranted: readonly ExtensionCapability[],
    ) => {
      const next = currentlyGranted.includes(cap)
        ? currentlyGranted.filter((c) => c !== cap)
        : [...currentlyGranted, cap];
      try {
        await setExtensionPermissions(extensionId, next);
        await refreshAndReconcile();
      } catch (err) {
        notifyRef.current?.(
          "error",
          err instanceof Error ? err.message : "Failed updating extension permissions.",
        );
      }
    },
    [refreshAndReconcile],
  );

  const installFromFolder = useCallback(
    async (explicitFolder?: string) => {
      try {
        const folder = explicitFolder ?? (await pickExtensionFolder());
        if (!folder) return;
        const installed = await installExtensionFromFolder(folder);
        notifyRef.current?.(
          "info",
          `Installed extension '${installed.manifest.name}' (${installed.manifest.version}).`,
        );
        await refreshAndReconcile();
      } catch (err) {
        notifyRef.current?.(
          "error",
          err instanceof Error ? err.message : "Failed installing extension.",
        );
      }
    },
    [refreshAndReconcile],
  );

  const removeExtension = useCallback(
    async (extensionId: string) => {
      try {
        await uninstallExtension(extensionId);
        await refreshAndReconcile();
      } catch (err) {
        notifyRef.current?.(
          "error",
          err instanceof Error ? err.message : "Failed uninstalling extension.",
        );
      }
    },
    [refreshAndReconcile],
  );

  const runCommand = useCallback(
    async (commandId: string) => {
      const cmd = commands.find((c) => c.commandId === commandId);
      if (!cmd) return;
      await cmd.run();
      setPanels(hostRef.current!.listPanels());
    },
    [commands],
  );

  return {
    extensions,
    commands,
    panels,
    runtimeStates,
    activeCount: extensions.filter((e) => e.enabled).length,
    refreshAndReconcile,
    toggleEnabled,
    togglePermission,
    installFromFolder,
    removeExtension,
    runCommand,
  };
}

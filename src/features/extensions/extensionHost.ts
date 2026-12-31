import {
  assertExtensionCapability,
  validateExtensionManifest,
  type ActiveDocumentSnapshot,
  type Disposable,
  type ExtensionActivationContext,
  type ExtensionCapability,
  type ExtensionPanelRenderModel,
  type SutraExtensionModule,
} from "@sutra/plugin-api";
import type {
  ContributedExtensionPanel,
  ExtensionDescriptor,
  ExtensionRuntimeState,
  RegisteredExtensionCommand,
} from "@/services/extensions/extensionTypes";

export interface HostBridgeServices {
  getWorkspaceRoot: () => string | null;
  getActiveDocument: () => ActiveDocumentSnapshot | null;
  readWorkspaceFile: (
    extensionId: string,
    relativePath: string,
  ) => Promise<string>;
  showNotification: (tone: "info" | "error", message: string) => void;
  appendOutput: (line: string) => void;
}

export class ExtensionHost {
  private readonly loaders = new Map<string, () => Promise<SutraExtensionModule>>();
  private readonly activeDisposables = new Map<string, Disposable[]>();
  private readonly activeModules = new Map<string, SutraExtensionModule>();
  private readonly commands = new Map<string, RegisteredExtensionCommand>();
  private readonly panels = new Map<string, ContributedExtensionPanel>();
  private readonly states = new Map<string, ExtensionRuntimeState>();

  registerModuleLoader(
    extensionId: string,
    loader: () => Promise<SutraExtensionModule>,
  ): void {
    this.loaders.set(extensionId, loader);
  }

  getState(extensionId: string): ExtensionRuntimeState {
    return (
      this.states.get(extensionId) ?? {
        status: "inactive",
        errorMessage: null,
      }
    );
  }

  listCommands(): RegisteredExtensionCommand[] {
    return Array.from(this.commands.values());
  }

  listPanels(): ContributedExtensionPanel[] {
    return Array.from(this.panels.values());
  }

  async reconcile(
    descriptors: readonly ExtensionDescriptor[],
    bridge: HostBridgeServices,
  ): Promise<void> {
    const enabledIds = new Set<string>();
    for (const d of descriptors) {
      if (d.enabled && !d.validationError) {
        enabledIds.add(d.manifest.id);
      }
    }

    // Deactivate removed or disabled extensions cleanly first
    for (const activeId of Array.from(this.activeModules.keys())) {
      if (!enabledIds.has(activeId)) {
        await this.deactivateExtension(activeId);
      }
    }

    // Activate enabled extensions
    for (const desc of descriptors) {
      const id = desc.manifest.id;
      if (desc.validationError) {
        this.states.set(id, {
          status: "error",
          errorMessage: desc.validationError,
        });
        continue;
      }
      if (!desc.enabled) {
        this.states.set(id, { status: "inactive", errorMessage: null });
        continue;
      }

      const check = validateExtensionManifest(desc.manifest);
      if (!check.ok) {
        this.states.set(id, { status: "error", errorMessage: check.error });
        continue;
      }

      // Re-activate cleanly when permission grants or context change
      await this.deactivateExtension(id);
      await this.activateExtension(desc, bridge);
    }
  }

  async activateExtension(
    desc: ExtensionDescriptor,
    bridge: HostBridgeServices,
  ): Promise<void> {
    const id = desc.manifest.id;
    const loader = this.loaders.get(id);
    if (!loader) {
      // Metadata-only or external manifest awaiting JS runtime loader
      this.states.set(id, { status: "inactive", errorMessage: null });
      return;
    }

    const granted: readonly ExtensionCapability[] = desc.grantedPermissions;
    const subscriptions: Disposable[] = [];
    const cmdTitles = new Map(
      (desc.manifest.contributes?.commands ?? []).map((c) => [c.id, c.title]),
    );
    const panelTitles = new Map(
      (desc.manifest.contributes?.panels ?? []).map((p) => [p.id, p.title]),
    );

    const ctx: ExtensionActivationContext = {
      extensionId: id,
      grantedPermissions: [...granted],
      subscriptions,
      workspace: {
        getWorkspaceRoot: () => bridge.getWorkspaceRoot(),
        readFile: async (relativePath: string) => {
          assertExtensionCapability(id, granted, "workspace:read");
          return bridge.readWorkspaceFile(id, relativePath);
        },
      },
      editor: {
        getActiveDocument: () => {
          assertExtensionCapability(id, granted, "editor:read");
          return bridge.getActiveDocument();
        },
      },
      commands: {
        registerCommand: (commandId: string, handler) => {
          assertExtensionCapability(id, granted, "commands:register");
          const entry: RegisteredExtensionCommand = {
            extensionId: id,
            commandId,
            title: cmdTitles.get(commandId) ?? commandId,
            run: async () => {
              try {
                await handler();
              } catch (err) {
                const msg =
                  err instanceof Error ? err.message : String(err);
                this.states.set(id, { status: "error", errorMessage: msg });
                bridge.appendOutput(`[${id}] Command '${commandId}' error: ${msg}`);
              }
            },
          };
          this.commands.set(commandId, entry);
          const disp: Disposable = {
            dispose: () => {
              this.commands.delete(commandId);
            },
          };
          subscriptions.push(disp);
          return disp;
        },
      },
      panels: {
        setPanelContent: (panelId: string, model: ExtensionPanelRenderModel) => {
          assertExtensionCapability(id, granted, "panels:contribute");
          this.panels.set(panelId, {
            extensionId: id,
            panelId,
            title: panelTitles.get(panelId) ?? model.heading,
            model,
          });
        },
      },
      notifications: {
        showInfo: (msg: string) => {
          assertExtensionCapability(id, granted, "notifications:show");
          bridge.showNotification("info", msg);
        },
        showError: (msg: string) => {
          assertExtensionCapability(id, granted, "notifications:show");
          bridge.showNotification("error", msg);
        },
      },
      output: {
        appendLine: (line: string) => {
          assertExtensionCapability(id, granted, "output:log");
          bridge.appendOutput(line);
        },
      },
    };

    try {
      const mod = await loader();
      this.activeModules.set(id, mod);
      this.activeDisposables.set(id, subscriptions);
      await mod.activate(ctx);
      this.states.set(id, { status: "active", errorMessage: null });
    } catch (err) {
      await this.deactivateExtension(id);
      const msg = err instanceof Error ? err.message : String(err);
      this.states.set(id, { status: "error", errorMessage: msg });
      bridge.appendOutput(`[${id}] Activation failed: ${msg}`);
    }
  }

  async deactivateExtension(extensionId: string): Promise<void> {
    const mod = this.activeModules.get(extensionId);
    this.activeModules.delete(extensionId);
    if (mod?.deactivate) {
      try {
        await mod.deactivate();
      } catch {
        // Isolate teardown errors
      }
    }

    const subs = this.activeDisposables.get(extensionId) ?? [];
    this.activeDisposables.delete(extensionId);
    for (const d of subs) {
      try {
        d.dispose();
      } catch {
        // Isolate disposable errors
      }
    }

    for (const [cmdId, cmd] of this.commands.entries()) {
      if (cmd.extensionId === extensionId) {
        this.commands.delete(cmdId);
      }
    }
    for (const [panelId, panel] of this.panels.entries()) {
      if (panel.extensionId === extensionId) {
        this.panels.delete(panelId);
      }
    }
  }
}

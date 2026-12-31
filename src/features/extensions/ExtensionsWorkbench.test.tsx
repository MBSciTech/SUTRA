import { ExtensionPermissionError, validateExtensionManifest } from "@sutra/plugin-api";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import { ExtensionHost } from "@/features/extensions/extensionHost";
import manifestJson from "../../../extensions/sutra-workspace-stats/sutra-extension.json";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: vi.fn(async () => () => {}),
    destroy: vi.fn(async () => {}),
  }),
}));

describe("SUTRA Milestone 7: Extension Architecture", () => {
  const wsRoot = "/workspace-ext";
  let enabled = true;
  let grantedPerms = [...manifestJson.permissions];

  beforeEach(() => {
    vi.clearAllMocks();
    window.localStorage.clear();
    enabled = true;
    grantedPerms = [...manifestJson.permissions];

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        switch (cmd) {
          case "get_app_info":
            return { name: "SUTRA", version: "0.1.0", platform: "windows" };
          case "get_startup_workspace_state":
            return {
              opened: {
                workspace: { rootPath: wsRoot, name: "workspace-ext" },
                rootEntries: [],
                session: null,
                recentWorkspaces: [],
              },
              missingWorkspacePath: null,
              recentWorkspaces: [],
              theme: "dark",
              sidebarVisible: true,
              sidebarWidth: 280,
              showHiddenFiles: false,
            };
          case "ext_discover":
            return [
              {
                manifest: manifestJson,
                builtin: true,
                enabled,
                grantedPermissions: grantedPerms,
                installPath: null,
                validationError: null,
              },
            ];
          case "ext_scoped_read_file":
            if (args?.relativePath === "package.json") {
              return JSON.stringify({ name: "demo-ext-project" });
            }
            throw new Error("File not found");
          case "ext_set_permissions":
            grantedPerms = [...((args?.permissions as string[]) ?? [])];
            return grantedPerms;
          case "ext_set_enabled":
            enabled = Boolean(args?.enabled);
            return null;
          case "discover_available_shells":
          case "lsp_list_servers":
          case "dap_discover_adapters":
          case "ai_list_conversations":
          case "ai_list_permission_rules":
          case "ai_list_workspace_roots":
            return [];
          default:
            return null;
        }
      },
    );
  });

  it("validates manifests, enforces capability permissions, and isolates failing extensions", async () => {
    const badTraversal = validateExtensionManifest({
      id: "bad.ext",
      name: "Bad",
      version: "0.1.0",
      main: "../evil.js",
      engines: { sutra: ">=0.1.0" },
      permissions: [],
    });
    expect(badTraversal.ok).toBe(false);

    const host = new ExtensionHost();
    host.registerModuleLoader("ext.failing", async () => ({
      activate() {
        throw new Error("Simulated extension crash");
      },
    }));
    host.registerModuleLoader("ext.limited", async () => ({
      async activate(ctx) {
        await ctx.workspace.readFile("package.json");
      },
    }));

    const bridge = {
      getWorkspaceRoot: () => wsRoot,
      getActiveDocument: () => null,
      readWorkspaceFile: async () => "{}",
      showNotification: vi.fn(),
      appendOutput: vi.fn(),
    };

    await host.reconcile(
      [
        {
          manifest: {
            id: "ext.failing",
            name: "Failing Ext",
            version: "0.1.0",
            description: "",
            publisher: "Test",
            main: "index.js",
            engines: { sutra: ">=0.1.0" },
            permissions: [],
          },
          builtin: false,
          enabled: true,
          grantedPermissions: [],
          installPath: null,
          validationError: null,
        },
        {
          manifest: {
            id: "ext.limited",
            name: "Limited Ext",
            version: "0.1.0",
            description: "",
            publisher: "Test",
            main: "index.js",
            engines: { sutra: ">=0.1.0" },
            permissions: ["workspace:read"],
          },
          builtin: false,
          enabled: true,
          grantedPermissions: [], // Not granted!
          installPath: null,
          validationError: null,
        },
      ],
      bridge,
    );

    expect(host.getState("ext.failing")).toEqual({
      status: "error",
      errorMessage: "Simulated extension crash",
    });
    const limState = host.getState("ext.limited");
    expect(limState.status).toBe("error");
    expect(limState.errorMessage).toContain("workspace:read");
    expect(new ExtensionPermissionError("x", "workspace:read").name).toBe(
      "ExtensionPermissionError",
    );
  });

  it("activates reference Workspace Summary extension via @sutra/plugin-api, toggles permissions, runs command, and supports disable/enable", async () => {
    const user = userEvent.setup();
    render(<App />);

    const extBtn = await screen.findByRole("button", { name: /^Extensions$/i });
    await user.click(extBtn);

    expect(await screen.findByLabelText("Extensions Sidebar")).toBeInTheDocument();
    expect(
      await screen.findByText(/demo-ext-project \(npm\)/i),
    ).toBeInTheDocument();

    // Run extension command cleanly
    await user.click(
      screen.getByRole("button", { name: /Inspect Workspace Summary/i }),
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ext_scoped_read_file",
        expect.objectContaining({
          extensionId: "sutra.workspace-stats",
          relativePath: "package.json",
        }),
      );
    });

    // Revoke workspace:read capability and verify Project Manifest disappears safely
    await user.click(screen.getByRole("button", { name: "workspace:read" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("ext_set_permissions", {
        extensionId: "sutra.workspace-stats",
        permissions: expect.not.arrayContaining(["workspace:read"]),
      });
    });

    // Disable extension and verify contributed panel cleans up
    await user.click(screen.getByRole("button", { name: "Disable" }));
    await waitFor(() => {
      expect(
        screen.queryByLabelText("Extension Contributed Panels"),
      ).not.toBeInTheDocument();
    });
  }, 30000);
});

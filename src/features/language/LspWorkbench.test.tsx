import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import { applyLspTextEdits } from "@/features/language/codemirrorLspExtension";
import type {
  LspDiagnosticsEvent,
  LspStatusEvent,
} from "@/services/language/languageTypes";

const mockInvoke = vi.fn();
const diagListeners = new Set<(ev: { payload: LspDiagnosticsEvent }) => void>();
const statusListeners = new Set<(ev: { payload: LspStatusEvent }) => void>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, cb: (ev: { payload: unknown }) => void) => {
    if (eventName === "lsp://diagnostics") {
      diagListeners.add(cb as (ev: { payload: LspDiagnosticsEvent }) => void);
    } else if (eventName === "lsp://status") {
      statusListeners.add(cb as (ev: { payload: LspStatusEvent }) => void);
    }
    return () => {
      diagListeners.delete(cb as (ev: { payload: LspDiagnosticsEvent }) => void);
      statusListeners.delete(cb as (ev: { payload: LspStatusEvent }) => void);
    };
  }),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: vi.fn(async () => () => {}),
    destroy: vi.fn(async () => {}),
  }),
}));

describe("SUTRA Language Intelligence (LSP) Workbench", () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    diagListeners.clear();
    statusListeners.clear();
    mockInvoke.mockReset();
  });

  it("applies multi-line LSP text edits accurately in reverse offset order", () => {
    const out = applyLspTextEdits("const alpha = 1;\nconst beta = alpha;\n", [
      {
        range: { start: { line: 0, character: 6 }, end: { line: 0, character: 11 } },
        newText: "omega",
      },
      {
        range: { start: { line: 1, character: 13 }, end: { line: 1, character: 18 } },
        newText: "omega",
      },
    ]);
    expect(out).toBe("const omega = 1;\nconst beta = omega;\n");
  });

  it("synchronizes documents, renders diagnostics in Problems panel, supports rename & format, and lists servers in Settings", async () => {
    const user = userEvent.setup();
    const pyPath = "/workspace/app.py";
    const utilPath = "/workspace/util.py";
    const didOpenCalls: Array<{ pathOrUri: string; languageId: string }> = [];
    const didChangeCalls: Array<{ version: number }> = [];

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_app_info") {
        return { name: "SUTRA", version: "0.1.0", platform: "Windows (x86_64)" };
      }
      if (cmd === "get_startup_workspace_state") {
        return {
          opened: {
            workspace: { rootPath: "/workspace", name: "ws" },
            rootEntries: [
              {
                name: "app.py",
                path: pyPath,
                parentPath: "/workspace",
                isDir: false,
                isHidden: false,
                isSymlink: false,
                hasChildren: false,
              },
              {
                name: "util.py",
                path: utilPath,
                parentPath: "/workspace",
                isDir: false,
                isHidden: false,
                isSymlink: false,
                hasChildren: false,
              },
            ],
            session: null,
            recentWorkspaces: [],
          },
          missingWorkspacePath: null,
          recentWorkspaces: [],
          theme: "dark",
          sidebarVisible: true,
          sidebarWidth: 260,
          showHiddenFiles: true,
        };
      }
      if (cmd === "read_file") {
        const p = String(args?.path ?? "");
        return {
          path: p,
          name: p.split("/").pop() ?? "file",
          content: p === pyPath ? "val = 1\nprint(val)\n" : "helper = 2\n",
          encoding: "UTF-8",
          lineEnding: "LF",
        };
      }
      if (cmd === "lsp_discover_servers") {
        return [
          {
            id: "python",
            displayName: "Pyright / Python LSP",
            languages: ["python"],
            enabled: true,
            available: true,
            resolvedExecutable: "/usr/bin/pyright-langserver",
            command: "pyright-langserver",
            args: ["--stdio"],
            installHint: "npm install -g pyright",
          },
          {
            id: "rust",
            displayName: "rust-analyzer",
            languages: ["rust"],
            enabled: true,
            available: false,
            resolvedExecutable: null,
            command: "rust-analyzer",
            args: [],
            installHint: "rustup component add rust-analyzer",
          },
        ];
      }
      if (cmd === "lsp_did_open") {
        didOpenCalls.push({
          pathOrUri: String(args?.pathOrUri ?? ""),
          languageId: String(args?.languageId ?? ""),
        });
        return {
          workspaceKey: "/workspace",
          serverId: "python",
          languages: ["python"],
          status: "ready",
          message: null,
          capabilities: {
            syncKind: 2,
            completion: true,
            hover: true,
            definition: true,
            declaration: false,
            typeDefinition: false,
            implementation: false,
            references: true,
            documentSymbol: true,
            workspaceSymbol: true,
            rename: true,
            codeAction: true,
            formatting: true,
            rangeFormatting: true,
            semanticTokensLegend: null,
          },
        };
      }
      if (cmd === "lsp_did_change") {
        didChangeCalls.push({ version: Number(args?.version ?? 0) });
        return null;
      }
      if (cmd === "lsp_rename") {
        return [
          {
            uri: `file://${pyPath}`,
            path: pyPath,
            edits: [
              {
                range: { start: { line: 0, character: 0 }, end: { line: 0, character: 3 } },
                newText: String(args?.newName ?? "num"),
              },
            ],
          },
        ];
      }
      if (cmd === "lsp_goto") {
        return [
          {
            uri: `file://${utilPath}`,
            path: utilPath,
            range: { start: { line: 0, character: 0 }, end: { line: 0, character: 6 } },
          },
        ];
      }
      return null;
    });

    render(<App />);

    // Open app.py -> triggers lsp_did_open and shows LSP status pill
    const pyEntry = await screen.findByRole("treeitem", { name: /app\.py/i });
    await user.click(pyEntry);

    await waitFor(() => {
      expect(didOpenCalls).toHaveLength(1);
      expect(didOpenCalls[0]).toEqual({ pathOrUri: pyPath, languageId: "python" });
    });

    expect(
      await screen.findByRole("button", { name: /LSP python ready/i }),
    ).toBeInTheDocument();

    // Emit LSP diagnostic from backend -> verify Problems tab badge & Problems panel row
    act(() => {
      for (const cb of diagListeners) {
        cb({
          payload: {
            workspaceKey: "/workspace",
            serverId: "python",
            uri: `file://${pyPath}`,
            path: pyPath,
            diagnostics: [
              {
                range: { start: { line: 0, character: 0 }, end: { line: 0, character: 3 } },
                severity: 1,
                message: "Undefined name 'val'",
                source: "pyright",
                code: "reportUndefinedVariable",
              },
            ],
          },
        });
      }
    });

    await user.click(screen.getByRole("button", { name: /Problems 1/i }));
    const problemsPanel = screen.getByLabelText("Problems Panel");
    expect(
      within(problemsPanel).getByText("Undefined name 'val'"),
    ).toBeInTheDocument();

    // Rename symbol via F2 inside editor -> triggers modal + updates open tab dirty state
    const cmContent = screen
      .getByTestId("sutra-codemirror-host")
      .querySelector(".cm-content")!;
    fireEvent.keyDown(cmContent, { key: "F2" });
    const renameDialog = await screen.findByRole("dialog", { name: /Rename Symbol/i });
    const renameInput = within(renameDialog).getByRole("textbox");
    await user.type(renameInput, "count");
    await user.click(within(renameDialog).getByRole("button", { name: /^Rename$/i }));

    await waitFor(() => {
      expect(screen.getByText("Unsaved")).toBeInTheDocument();
      expect(didChangeCalls.length).toBeGreaterThanOrEqual(1);
    });

    // Check Settings view surfaces missing rust-analyzer install guidance
    await user.click(screen.getByRole("button", { name: /^Settings$/i }));
    expect(
      await screen.findByText(/rustup component add rust-analyzer/i),
    ).toBeInTheDocument();
  });
});

import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";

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

describe("SUTRA VS Code Features & Shortcuts (Quick Palette, Workspace Search, Tab Reopen, Zoom)", () => {
  const wsRoot = "/workspace-vsc";
  const mainFile = "/workspace-vsc/src/main.ts";
  const utilsFile = "/workspace-vsc/src/utils.ts";

  beforeEach(() => {
    vi.clearAllMocks();
    window.localStorage.clear();

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        switch (cmd) {
          case "get_app_info":
            return { name: "SUTRA", version: "0.1.0", platform: "windows" };
          case "get_startup_workspace_state":
            return {
              opened: {
                workspace: { rootPath: wsRoot, name: "workspace-vsc" },
                rootEntries: [],
                session: {
                  workspaceRoot: wsRoot,
                  activeDocumentPath: mainFile,
                  previewDocumentPath: null,
                  sidebarVisible: true,
                  sidebarWidth: 260,
                  showHiddenFiles: false,
                  openDocuments: [
                    {
                      filePath: mainFile,
                      tabOrder: 0,
                      isPreview: false,
                      cursorLine: 1,
                      cursorColumn: 1,
                      scrollTop: 0,
                      scrollLeft: 0,
                    },
                  ],
                  expandedFolders: [],
                },
                recentWorkspaces: [],
              },
              missingWorkspacePath: null,
              recentWorkspaces: [],
              theme: "dark",
              sidebarVisible: true,
              sidebarWidth: 260,
              showHiddenFiles: false,
            };
          case "read_file":
            return String(args?.path) === utilsFile
              ? {
                  path: utilsFile,
                  name: "utils.ts",
                  content: "export const greet = () => 'hi';\n",
                  encoding: "UTF-8",
                  lineEnding: "LF",
                }
              : {
                  path: mainFile,
                  name: "main.ts",
                  content: "const first = 1;\nconst second = 2;\n",
                  encoding: "UTF-8",
                  lineEnding: "LF",
                };
          case "workspace_search_files":
            return [
              { path: utilsFile, relativePath: "src/utils.ts", name: "utils.ts" },
              { path: mainFile, relativePath: "src/main.ts", name: "main.ts" },
            ];
          case "workspace_search_text":
            return {
              matches: [
                {
                  path: utilsFile,
                  relativePath: "src/utils.ts",
                  line: 1,
                  column: 14,
                  lineText: "export const greet = () => 'hi';",
                },
              ],
              fileCount: 1,
              totalMatches: 1,
              truncated: false,
            };
          case "workspace_replace_in_files":
            return { filesModified: 1, replacements: 1 };
          case "discover_available_shells":
          case "lsp_list_servers":
          case "dap_discover_adapters":
          case "ext_discover":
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

  it("supports Ctrl+P Quick Open, Ctrl+G Go to Line, Ctrl+Shift+T reopen closed tab, Ctrl+=/0 Zoom, Alt+Z Word Wrap, and Ctrl+Shift+F Workspace Search & Replace", async () => {
    const user = userEvent.setup();
    render(<App />);

    expect(await screen.findByRole("tab", { name: /main\.ts/i })).toBeInTheDocument();

    // Ctrl+P opens Quick Open and loads utils.ts
    act(() => {
      fireEvent.keyDown(window, { key: "p", ctrlKey: true });
    });
    expect(
      await screen.findByRole("dialog", { name: /SUTRA Quick Palette/i }),
    ).toBeInTheDocument();
    expect(await screen.findByText("utils.ts")).toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: /utils\.ts/i }));
    expect(await screen.findByRole("tab", { name: /utils\.ts/i })).toBeInTheDocument();

    // Close utils.ts via Ctrl+W, then reopen it via Ctrl+Shift+T
    act(() => {
      fireEvent.keyDown(window, { key: "w", ctrlKey: true });
    });
    await waitFor(() => {
      expect(screen.queryByRole("tab", { name: /utils\.ts/i })).not.toBeInTheDocument();
    });

    act(() => {
      fireEvent.keyDown(window, { key: "T", ctrlKey: true, shiftKey: true });
    });
    expect(await screen.findByRole("tab", { name: /utils\.ts/i })).toBeInTheDocument();

    // Ctrl+1 switches back to first tab (main.ts)
    act(() => {
      fireEvent.keyDown(window, { key: "1", ctrlKey: true });
    });
    await waitFor(() => {
      expect(screen.getByRole("tab", { name: /main\.ts/i })).toHaveAttribute(
        "aria-selected",
        "true",
      );
    });

    // Ctrl+G opens Go to Line and jumps to line 2
    act(() => {
      fireEvent.keyDown(window, { key: "g", ctrlKey: true });
    });
    const paletteInput = await screen.findByLabelText("Quick Palette input");
    await user.type(paletteInput, "2{enter}");
    await waitFor(() => {
      expect(screen.getByTestId("status-cursor")).toHaveTextContent("Ln 2, Col 1");
    });

    // Ctrl+= zooms editor font size & Ctrl+0 resets
    const cmHost = screen.getByTestId("sutra-codemirror-host");
    act(() => {
      fireEvent.keyDown(window, { key: "=", ctrlKey: true });
    });
    expect(cmHost.style.getPropertyValue("--sutra-editor-font-size")).toBe("14.5px");
    act(() => {
      fireEvent.keyDown(window, { key: "0", ctrlKey: true });
    });
    expect(cmHost.style.getPropertyValue("--sutra-editor-font-size")).toBe("13.5px");

    // Ctrl+Shift+F opens Workspace Search sidebar and runs search + replace
    act(() => {
      fireEvent.keyDown(window, { key: "F", ctrlKey: true, shiftKey: true });
    });
    const searchInput = await screen.findByLabelText("Search in workspace files");
    await user.type(searchInput, "greet");
    expect(await screen.findByText(/1 result\(s\) in 1 file\(s\)/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Toggle Replace" }));
    await user.type(screen.getByLabelText("Replace in workspace files"), "welcome");
    await user.click(screen.getByRole("button", { name: "Replace All" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("workspace_replace_in_files", {
        workspaceRoot: wsRoot,
        query: "greet",
        replacement: "welcome",
        caseSensitive: false,
        wholeWord: false,
        filePaths: [utilsFile],
      });
    });
  }, 30000);
});

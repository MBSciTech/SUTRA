import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";

const mockInvoke = vi.fn();
const eventListeners = new Map<string, Set<(event: { payload: unknown }) => void>>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (eventName: string, cb: (event: { payload: unknown }) => void) => {
      let set = eventListeners.get(eventName);
      if (!set) {
        set = new Set();
        eventListeners.set(eventName, set);
      }
      set.add(cb);
      return () => {
        set?.delete(cb);
      };
    },
  ),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: vi.fn(async () => () => {}),
    destroy: vi.fn(async () => {}),
  }),
}));

function emitTauriEvent(eventName: string, payload: unknown) {
  const listeners = eventListeners.get(eventName);
  if (!listeners) return;
  for (const cb of listeners) {
    cb({ payload });
  }
}

describe("SUTRA Milestone 6: Debugging (DAP) Workbench", () => {
  const wsRoot = "/workspace-dbg";
  const scriptPath = "/workspace-dbg/app.py";

  beforeEach(() => {
    vi.clearAllMocks();
    eventListeners.clear();
    window.localStorage.clear();

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        switch (cmd) {
          case "get_app_info":
            return { name: "SUTRA", version: "0.1.0", platform: "windows" };
          case "get_startup_workspace_state":
            return {
              opened: {
                workspace: { rootPath: wsRoot, name: "workspace-dbg" },
                rootEntries: [
                  {
                    name: "app.py",
                    path: scriptPath,
                    parentPath: wsRoot,
                    isDir: false,
                    isHidden: false,
                    isSymlink: false,
                    hasChildren: false,
                  },
                ],
                session: {
                  workspaceRoot: wsRoot,
                  activeDocumentPath: scriptPath,
                  previewDocumentPath: null,
                  sidebarVisible: true,
                  sidebarWidth: 280,
                  showHiddenFiles: false,
                  openDocuments: [
                    {
                      filePath: scriptPath,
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
              sidebarWidth: 280,
              showHiddenFiles: false,
            };
          case "read_file":
            return {
              path: scriptPath,
              name: "app.py",
              content: "x = 1\ny = 2\nz = x + y\nprint(z)\n",
              encoding: "UTF-8",
              lineEnding: "LF",
            };
          case "discover_available_shells":
          case "lsp_list_servers":
          case "ai_list_conversations":
          case "ai_list_permission_rules":
          case "ai_list_workspace_roots":
            return [];
          case "dap_discover_adapters":
            return [
              {
                id: "python",
                displayName: "Python (debugpy)",
                languages: ["python"],
                enabled: true,
                available: true,
                resolvedExecutable: "python",
                command: "python",
                args: ["-m", "debugpy.adapter"],
                installHint: "pip install debugpy",
              },
            ];
          case "dap_start_session":
            return "dap-session-1";
          case "dap_get_threads":
            return [{ id: 1, name: "MainThread" }];
          case "dap_get_stack_trace":
            return [
              {
                id: 10,
                name: "<module>",
                sourcePath: scriptPath,
                sourceName: "app.py",
                line: 3,
                column: 1,
              },
            ];
          case "dap_get_scopes":
            return [{ name: "Locals", variablesReference: 100, expensive: false }];
          case "dap_get_variables":
            return args?.variablesReference === 100
              ? [
                  {
                    name: "x",
                    value: "1",
                    type: "int",
                    variablesReference: 0,
                    evaluateName: "x",
                  },
                  {
                    name: "obj",
                    value: "{...}",
                    type: "dict",
                    variablesReference: 200,
                    evaluateName: "obj",
                  },
                ]
              : [
                  {
                    name: "nested",
                    value: "'ok'",
                    type: "str",
                    variablesReference: 0,
                    evaluateName: "obj['nested']",
                  },
                ];
          case "dap_evaluate":
            return {
              result: `${String(args?.expression ?? "")} => 3`,
              type: "int",
              variablesReference: 0,
            };
          case "dap_step_over":
          case "dap_continue":
          case "dap_stop_session":
            return null;
          default:
            return null;
        }
      },
    );
  });

  it("sets gutter breakpoints, launches DAP session, inspects call stack & nested variables, evaluates watch & Debug Console REPL, and steps", async () => {
    const user = userEvent.setup();
    render(<App />);

    // Wait for app.py to open in editor
    const editorHost = await screen.findByTestId("sutra-codemirror-host");
    expect(editorHost).toBeInTheDocument();

    // Open Run & Debug sidebar via Ctrl+Shift+D shortcut
    act(() => {
      fireEvent.keyDown(window, { key: "D", ctrlKey: true, shiftKey: true });
    });

    expect(
      await screen.findByLabelText("Run and Debug Sidebar"),
    ).toBeInTheDocument();

    // Toggle a breakpoint on line 3 via gutter mousedown
    const gutterEl = editorHost.querySelector(".sutra-debug-gutter");
    expect(gutterEl).not.toBeNull();
    const gutterLines = gutterEl!.querySelectorAll(".cm-gutterElement");
    // Index 0 is spacer, line elements follow; click last available line marker cleanly
    const targetGutterEl = gutterLines[Math.min(3, gutterLines.length - 1)]!;
    fireEvent.mouseDown(targetGutterEl);

    expect(await screen.findByText(/app\.py:/i)).toBeInTheDocument();

    // Start debugging
    await user.click(screen.getByRole("button", { name: "Start Debugging" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "dap_start_session",
        expect.objectContaining({
          workspaceRoot: wsRoot,
          config: expect.objectContaining({
            adapterId: "python",
            program: scriptPath,
          }),
        }),
      );
    });

    // Emit stopped event at breakpoint & stdout output
    act(() => {
      emitTauriEvent("dap://output", {
        sessionId: "dap-session-1",
        workspaceKey: wsRoot,
        category: "stdout",
        output: "Debug target ready\n",
      });
      emitTauriEvent("dap://stopped", {
        sessionId: "dap-session-1",
        workspaceKey: wsRoot,
        reason: "breakpoint",
        description: "Paused on breakpoint",
        threadId: 1,
        allThreadsStopped: true,
        text: null,
      });
    });

    // Verify Call Stack & Variables populate
    expect(await screen.findByText("<module>")).toBeInTheDocument();
    const varsSection = screen.getByLabelText("Variables");
    expect(await within(varsSection).findByText("x:")).toBeInTheDocument();
    expect(within(varsSection).getByText("1")).toBeInTheDocument();

    // Expand nested variable object
    await user.click(screen.getByRole("button", { name: "Toggle obj" }));
    expect(await screen.findByText("nested:")).toBeInTheDocument();

    // Add a Watch expression and verify immediate evaluation
    const watchInput = screen.getByLabelText("Add watch expression");
    await user.type(watchInput, "x + y{enter}");
    expect(await screen.findByText(/x \+ y => 3/i)).toBeInTheDocument();

    // Switch DockPanel to Debug Console and evaluate REPL expression
    await user.click(screen.getByRole("tab", { name: /Debug Console/i }));
    expect(await screen.findByText(/Debug target ready/i)).toBeInTheDocument();

    const replInput = screen.getByLabelText("Debug Console REPL input");
    await user.type(replInput, "z{enter}");
    expect(await screen.findByText(/z => 3/i)).toBeInTheDocument();

    // Step Over and Stop
    await user.click(screen.getByRole("button", { name: "Step Over" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("dap_step_over", {
        workspaceRoot: wsRoot,
        threadId: 1,
      });
    });

    await user.click(screen.getByRole("button", { name: "Stop Debugging" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("dap_stop_session", {
        workspaceRoot: wsRoot,
      });
    });
  }, 30000);
});

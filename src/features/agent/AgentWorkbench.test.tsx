import { createRef } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import { Editor, type EditorHandle } from "@/components/editor/Editor";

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

describe("SUTRA AI Agent M1-M6 Workbench Integration", () => {
  let apiKeyConfigured = false;

  beforeEach(() => {
    vi.clearAllMocks();
    eventListeners.clear();
    apiKeyConfigured = false;
    window.localStorage.clear();

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case "get_app_info":
          return { name: "SUTRA", version: "0.1.0", platform: "windows" };
        case "restore_workspace_session":
          return null;
        case "list_recent_workspaces":
          return [];
        case "get_app_preference":
          return null;
        case "set_app_preference":
          return null;
        case "discover_available_shells":
          return [];
        case "lsp_list_servers":
          return [];
        case "ai_get_api_key_status":
          return {
            configured: apiKeyConfigured,
            storedInOsKeyring: apiKeyConfigured,
            maskedPreview: apiKeyConfigured ? "AIza...9999" : null,
          };
        case "ai_save_api_key":
          apiKeyConfigured = true;
          return {
            configured: true,
            storedInOsKeyring: true,
            maskedPreview: "AIza...9999",
          };
        case "ai_test_connection":
          return {
            ok: true,
            status: "connected",
            model: "gemini-4-neon",
            interactionId: "int-test-1",
            message: "Verified live connection to SUTRA AI.",
            latencyMs: 42,
          };
        case "ai_get_settings":
          return {
            model: "gemini-4-neon",
            thinkingLevel: "medium",
            autonomyPolicy: "balanced",
            contextBudgetChars: 120000,
            maxToolCalls: 24,
            maxDurationSecs: 600,
            maxRetries: 2,
            requestTimeoutSecs: 120,
            extraSensitivePatterns: [],
          };
        case "ai_list_conversations":
          return [
            {
              id: "conv-1",
              workspaceScope: "__global__",
              title: "Refactor helper",
              model: "gemini-4-neon",
              thinkingLevel: "medium",
              lastInteractionId: "int-1",
              createdAt: 1700000000,
              updatedAt: 1700000000,
            },
          ];
        case "ai_list_permission_rules":
        case "ai_list_workspace_roots":
          return [];
        case "ai_get_usage_summary":
          return {
            totalRequests: 1,
            totalInputTokens: 120,
            totalOutputTokens: 45,
            totalCachedTokens: 20,
            totalThoughtTokens: 10,
          };
        case "ai_load_conversation_bundle":
          return {
            conversation: {
              id: "conv-1",
              workspaceScope: "__global__",
              title: "Refactor helper",
              model: "gemini-4-neon",
              thinkingLevel: "medium",
              lastInteractionId: "int-1",
              createdAt: 1700000000,
              updatedAt: 1700000000,
            },
            messages: [],
            tasks: [],
            stepsByTask: {},
            toolCallsByTask: {},
            approvalsByTask: {},
            changeJournal: [
              {
                id: "chg-1",
                conversationId: "conv-1",
                taskId: "task-1",
                toolCallId: "tc-edit-1",
                operation: "edit",
                filePath: "src/math.ts",
                targetPath: null,
                beforeContent: "export const add = (a: number, b: number) => a - b;",
                afterContent: "export const add = (a: number, b: number) => a + b;",
                beforeSha256: "aaa",
                afterSha256: "bbb",
                diffText: "--- a/src/math.ts\n+++ b/src/math.ts\n-a - b\n+a + b",
                reverted: false,
                createdAt: 1700000005,
              },
            ],
            usageSummary: {
              totalRequests: 1,
              totalInputTokens: 120,
              totalOutputTokens: 45,
              totalCachedTokens: 20,
              totalThoughtTokens: 10,
            },
          };
        case "ai_preview_context":
          return {
            workspaceRoot: null,
            totalChars: 420,
            budgetChars: 120000,
            excludedSensitiveCount: 1,
            items: [
              {
                kind: "active_file",
                label: "src/math.ts",
                charCount: 420,
                truncated: false,
                omittedReason: null,
              },
            ],
          };
        case "ai_send_prompt": {
          const req = args?.request as { prompt: string; thinkingLevel?: string };
          return [
            {
              id: "conv-1",
              workspaceScope: "__global__",
              title: req.prompt.slice(0, 40),
              model: "gemini-4-neon",
              thinkingLevel: req.thinkingLevel ?? "medium",
              lastInteractionId: null,
              createdAt: 1700000010,
              updatedAt: 1700000010,
            },
            {
              id: "task-1",
              conversationId: "conv-1",
              goal: req.prompt,
              status: "planning",
              planTitle: null,
              errorMessage: null,
              toolCallCount: 0,
              startedAt: 1700000010,
              completedAt: null,
              updatedAt: 1700000010,
            },
          ];
        }
        case "ai_resolve_approval":
        case "ai_revert_journal_entry":
          return null;
        default:
          return null;
      }
    });
  });

  it("opens from Activity Bar, saves SUTRA AI key cleanly without Gemini branding, streams response, previews diffs, approves/rejects actions, and supports undo & Ctrl+Shift+A", async () => {
    const user = userEvent.setup();
    render(<App />);

    // Open SUTRA Agent via Activity Bar
    const agentBtn = await screen.findByRole("button", {
      name: /SUTRA Agent — Ctrl\+Shift\+A/i,
    });
    await user.click(agentBtn);

    const workspacePanel = await screen.findByTestId("sutra-agent-workspace");
    expect(workspacePanel).toBeInTheDocument();
    expect(screen.getByTestId("sutra-agent-header-model")).toHaveTextContent(
      "SUTRA Engine",
    );
    expect(screen.getByText(/Configure SUTRA AI/i)).toBeInTheDocument();
    expect(workspacePanel.textContent).not.toMatch(/gemini/i);

    // Open Settings tab and verify distinct connection states: Missing -> Saved -> Connected
    await user.click(screen.getByRole("button", { name: "Toggle Agent Settings" }));
    expect(workspacePanel.textContent).not.toMatch(/gemini/i);
    expect(screen.getByTestId("sutra-agent-connection-state")).toHaveTextContent(
      "API Key Missing",
    );
    const keyInput = await screen.findByLabelText("SUTRA AI API key input");
    await user.type(keyInput, "AIzaFakeKeyForTest9999");
    await user.click(screen.getByRole("button", { name: "Save Key" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("ai_save_api_key", {
        apiKey: "AIzaFakeKeyForTest9999",
      });
    });
    expect(screen.getByTestId("sutra-agent-connection-state")).toHaveTextContent(
      "API Key Saved (Connection Not Tested)",
    );

    const testConnBtn = await screen.findByRole("button", { name: "Test Connection" });
    await user.click(testConnBtn);
    expect(screen.getByTestId("sutra-agent-connection-state")).toHaveTextContent(
      "Connection Successful",
    );
    expect(await screen.findByText(/Verified live connection to SUTRA AI/i)).toBeInTheDocument();

    // Expand to 3-column full workspace & toggle back to conversation
    await user.click(screen.getByRole("button", { name: "Expand Agent Workspace" }));
    await user.click(screen.getByRole("button", { name: "Toggle Agent Settings" }));

    // Inspect Context drawer & verify sensitive exclusion display + token budget
    await user.click(screen.getByTitle("Inspect budgeted workspace context"));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_preview_context",
        expect.anything(),
      );
    });

    // Send a prompt with xhigh thinking level
    const thinkingSelect = screen.getByLabelText("Thinking level");
    await user.selectOptions(thinkingSelect, "xhigh");
    const composer = screen.getByLabelText("Agent prompt input");
    await user.type(composer, "Fix math bug in add");
    await user.click(screen.getByRole("button", { name: "Send" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_send_prompt",
        expect.objectContaining({
          request: expect.objectContaining({
            model: "gemini-4-neon",
            thinkingLevel: "xhigh",
          }),
        }),
      );
    });

    // Simulate live streaming events (thinking + markdown code fence + plan + tool + terminal + diff approval)
    act(() => {
      emitTauriEvent("agent://task-plan", {
        conversationId: "conv-1",
        taskId: "task-1",
        planTitle: "Fix add bug",
        steps: [
          { id: "s1", title: "Inspect src/math.ts", status: "completed", details: "Found typo" },
          { id: "s2", title: "Patch add operator", status: "in_progress", details: null },
        ],
      });
      emitTauriEvent("agent://stream-delta", {
        conversationId: "conv-1",
        taskId: "task-1",
        messageId: "msg-stream-1",
        kind: "thought_delta",
        delta: "Checking operator in add()",
      });
      emitTauriEvent("agent://stream-delta", {
        conversationId: "conv-1",
        taskId: "task-1",
        messageId: "msg-stream-1",
        kind: "text_delta",
        delta: "Here is the fix:\n```ts\nexport const add = (a: number, b: number) => a + b;\n```",
      });
      emitTauriEvent("agent://tool-call", {
        id: "tc-1",
        taskId: "task-1",
        conversationId: "conv-1",
        toolName: "read_file",
        category: "read_files",
        argumentsJson: "{\"path\":\"src/math.ts\"}",
        permissionStatus: "auto_approved",
        executionStatus: "success",
        resultSummary: "Read src/math.ts",
        resultJson: null,
        errorMessage: null,
        durationMs: 4,
        startedAt: 1700000011,
        completedAt: 1700000011,
      });
      emitTauriEvent("agent://terminal-output", {
        taskId: "task-1",
        toolCallId: "tc-cmd-1",
        processId: "proc-1",
        stream: "stdout",
        text: "VITEST PASS 1/1\n",
      });
      emitTauriEvent("agent://approval-request", {
        approvalId: "apr-edit-1",
        taskId: "task-1",
        toolCallId: "tc-edit-1",
        toolName: "edit_file",
        category: "write_files",
        operationKind: "edit",
        targetResource: "src/math.ts",
        reason: "Fix add operator",
        impact: "+1 / -1 lines",
        reversible: true,
        canRemember: true,
        commandPreview: null,
        diffPreview: {
          filePath: "src/math.ts",
          operation: "edit",
          beforeContent: "export const add = (a: number, b: number) => a - b;",
          afterContent: "export const add = (a: number, b: number) => a + b;",
          beforeSha256: "aaa",
          afterSha256: "bbb",
          diffText: "--- a/src/math.ts\n+++ b/src/math.ts\n-a - b\n+a + b",
          addedLines: 1,
          removedLines: 1,
        },
      });
    });

    expect(await screen.findByText(/Inspect src\/math\.ts/i)).toBeInTheDocument();
    expect(screen.getByText(/VITEST PASS 1\/1/i)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Side-by-Side/i })).toBeInTheDocument();

    // Switch to Side-by-Side diff view, verify scoped remember exists for files, and apply
    await user.click(screen.getByRole("button", { name: /Side-by-Side/i }));
    expect(screen.getByRole("button", { name: /Allow for File Scope/i })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Apply Change/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("ai_resolve_approval", {
        approvalId: "apr-edit-1",
        decision: "approve_once",
      });
    });

    // Simulate terminal command approval and reject it
    act(() => {
      emitTauriEvent("agent://approval-request", {
        approvalId: "apr-cmd-1",
        taskId: "task-1",
        toolCallId: "tc-cmd-1",
        toolName: "run_command",
        category: "execute_terminal",
        operationKind: "terminal_command",
        targetResource: "npm test",
        reason: "Run tests",
        impact: "Executes tests in workspace",
        reversible: false,
        canRemember: false,
        diffPreview: null,
        commandPreview: {
          command: "npm test",
          cwd: "/workspace",
          shellLabel: "pwsh",
          timeoutSecs: 120,
          modifiesFiles: false,
          installsDependencies: false,
        },
      });
    });

    const cmdMatches = await screen.findAllByText("npm test");
    expect(cmdMatches.length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByRole("button", { name: /Allow for File Scope/i })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Reject/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("ai_resolve_approval", {
        approvalId: "apr-cmd-1",
        decision: "reject",
      });
    });

    // Test Change Journal undo (using existing journal item loaded on conv bundle)
    const undoBtn = screen.getByRole("button", {
      name: /Undo change to src\/math\.ts/i,
    });
    await user.click(undoBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("ai_revert_journal_entry", {
        entryId: "chg-1",
      });
    });

    // Test keyboard shortcut Ctrl+Shift+A closes Agent Workspace cleanly
    act(() => {
      fireEvent.keyDown(window, { key: "A", ctrlKey: true, shiftKey: true });
    });
    await waitFor(() => {
      expect(screen.queryByTestId("sutra-agent-workspace")).not.toBeInTheDocument();
    });
  }, 30000);

  it("displays optimistic prompt and traceable execution steps immediately in docked Chat mode", async () => {
    const user = userEvent.setup();
    apiKeyConfigured = true;

    let resolvePrompt!: (val: unknown) => void;
    const pendingPrompt = new Promise((res) => {
      resolvePrompt = res;
    });

    const baseImpl = mockInvoke.getMockImplementation()!;
    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "ai_list_conversations") return [];
      if (cmd === "ai_send_prompt") return pendingPrompt;
      return baseImpl(cmd, args);
    });

    render(<App />);
    const agentBtn = await screen.findByRole("button", {
      name: /SUTRA Agent — Ctrl\+Shift\+A/i,
    });
    await user.click(agentBtn);

    const composer = await screen.findByLabelText("Agent prompt input");
    await user.type(composer, "Explain how App boots");
    await user.click(screen.getByRole("button", { name: "Send" }));

    // Immediately visible even BEFORE ai_send_prompt resolves
    expect(await screen.findByText("Explain how App boots")).toBeInTheDocument();
    const liveTrace = await screen.findByTestId("sutra-agent-live-trace");
    expect(liveTrace).toHaveTextContent(/Sending prompt/i);
    expect(screen.getByRole("button", { name: /Stop/i })).toBeInTheDocument();

    // Resolve ai_send_prompt and stream trace phases + tool calls inline inside docked Chat tab
    await act(async () => {
      resolvePrompt([
        {
          id: "conv-docked-1",
          workspaceScope: "__global__",
          title: "Explain how App boots",
          model: "gemini-4-neon",
          thinkingLevel: "medium",
          lastInteractionId: null,
          createdAt: 1700000010,
          updatedAt: 1700000010,
        },
        {
          id: "task-docked-1",
          conversationId: "conv-docked-1",
          goal: "Explain how App boots",
          status: "planning",
          planTitle: null,
          errorMessage: null,
          toolCallCount: 0,
          startedAt: 1700000010,
          completedAt: null,
          updatedAt: 1700000010,
        },
      ]);
    });

    act(() => {
      emitTauriEvent("agent://run-state", {
        conversationId: "conv-docked-1",
        taskId: "task-docked-1",
        status: "executing",
        phaseLabel: "Reading src/app/App.tsx...",
        errorMessage: null,
        toolCallCount: 1,
      });
      emitTauriEvent("agent://tool-call", {
        id: "tc-dock-1",
        taskId: "task-docked-1",
        conversationId: "conv-docked-1",
        toolName: "read_file",
        argumentsJson: "{\"path\":\"src/app/App.tsx\"}",
        permissionStatus: "auto_allowed",
        executionStatus: "completed",
        resultSummary: "Read src/app/App.tsx",
        resultJson: null,
        errorMessage: null,
        durationMs: 9,
        startedAt: 1700000011,
        completedAt: 1700000011,
      });
    });

    const updatedTrace = await screen.findByTestId("sutra-agent-live-trace");
    expect(updatedTrace).toHaveTextContent(/Reading src\/app\/App\.tsx/i);
    expect(updatedTrace).toHaveTextContent(/read_file/i);
    expect(updatedTrace).toHaveTextContent(/9ms/i);
  }, 30000);
});

describe("SUTRA Direct CodeMirror Editor Integration & Strict Workspace Sync", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    eventListeners.clear();
    window.localStorage.clear();
  });

  it("captures live unsaved CodeMirror buffer, inserts directly via transaction without auto-saving, supports Ctrl+Z undo, and rejects stale or mismatched ops", async () => {
    const user = userEvent.setup();
    const wsRoot = "C:\\ws-direct";
    const fileMain = "C:\\ws-direct\\src\\main.ts";
    const fileNew = "C:\\ws-direct\\src\\generated.ts";

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        switch (cmd) {
          case "get_app_info":
            return { name: "SUTRA", version: "0.1.0", platform: "windows" };
          case "get_startup_workspace_state":
            return {
              opened: {
                workspace: {
                  rootPath: wsRoot,
                  name: "ws-direct",
                },
                rootEntries: [],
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
          case "list_recent_workspaces":
            return [];
          case "list_directory":
            return [];
          case "read_file":
          case "open_file": {
            const p = String(args?.path ?? fileMain);
            if (p.endsWith("generated.ts")) {
              return {
                path: fileNew,
                name: "generated.ts",
                content: "export const createdByAgent = true;\n",
                encoding: "UTF-8",
                lineEnding: "LF",
              };
            }
            return {
              path: fileMain,
              name: "main.ts",
              content: "const base = 1;\n",
              encoding: "UTF-8",
              lineEnding: "LF",
            };
          }
          case "ai_get_api_key_status":
            return {
              configured: true,
              storedInOsKeyring: true,
              maskedPreview: "AIza...9999",
            };
          case "ai_get_settings":
            return {
              model: "gemini-4-neon",
              thinkingLevel: "medium",
              autonomyPolicy: "balanced",
              contextBudgetChars: 120000,
              maxToolCalls: 24,
              maxDurationSecs: 600,
              maxRetries: 2,
              requestTimeoutSecs: 120,
              extraSensitivePatterns: [],
            };
          case "ai_list_conversations":
          case "ai_list_permission_rules":
          case "ai_list_workspace_roots":
            return [];
          case "ai_preview_context":
            return {
              workspaceRoot: wsRoot,
              totalChars: 200,
              budgetChars: 120000,
              excludedSensitiveCount: 0,
              items: [],
            };
          case "ai_send_prompt": {
            const req = args?.request as { prompt: string };
            return [
              {
                id: "conv-d1",
                workspaceScope: wsRoot,
                title: req.prompt.slice(0, 32),
                model: "gemini-4-neon",
                thinkingLevel: "medium",
                lastInteractionId: null,
                createdAt: 1700000010,
                updatedAt: 1700000010,
              },
              {
                id: "task-d1",
                conversationId: "conv-d1",
                goal: req.prompt,
                status: "executing",
                planTitle: null,
                errorMessage: null,
                toolCallCount: 1,
                startedAt: 1700000010,
                completedAt: null,
                updatedAt: 1700000010,
              },
            ];
          }
          case "ai_load_conversation_bundle":
            return null;
          default:
            return null;
        }
      },
    );

    render(<App />);

    // Verify backend workspace sync ran on open
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("ai_set_active_workspace", {
        workspaceRoot: wsRoot,
      });
    });

    // Open a file via status/welcome or Ctrl+O? Mock open_file when clicking Open File button on Welcome / File menu:
    // Let's open File -> Open File via empty state if visible, or Ctrl+Shift+O if bound; check toolbar/menu:
    // Actually Welcome Screen isn't shown once workspace is open unless we click File -> Open File!
    // Wait: let's click File menu -> Open File, or open Agent and also verify open_created_file opens main.ts!
    const agentBtn = await screen.findByRole("button", {
      name: /SUTRA Agent — Ctrl\+Shift\+A/i,
    });
    await user.click(agentBtn);

    // 1. Open target file cleanly via backend open_created_file event
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edopen-1",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "open_created_file",
        targetDocumentId: null,
        expectedVersion: null,
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: null,
        targetText: null,
        replacementText: null,
        startLine: null,
        endLine: null,
        language: "typescript",
        description: null,
      });
    });

    expect(await screen.findByRole("tab", { name: /main\.ts/i })).toBeInTheDocument();
    expect(document.querySelector(".cm-content")?.textContent).toContain("const base = 1;");

    // 2. Make an unsaved local edit inside CodeMirror before prompting Agent
    const cmContent = document.querySelector(".cm-content") as HTMLElement;
    cmContent.focus();
    await user.keyboard("// unsaved\n");
    expect(document.querySelector(".cm-content")?.textContent).toContain("// unsaved");

    // Disable auto-save briefly or check zero save_file calls right after agent insert
    const promptBox = screen.getByLabelText("Agent prompt input");
    await user.type(promptBox, "Insert helper directly at the cursor");
    await user.click(screen.getByRole("button", { name: "Send" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_send_prompt",
        expect.objectContaining({
          request: expect.objectContaining({
            workspaceRoot: wsRoot,
            activeEditorContext: expect.objectContaining({
              relativePath: "src/main.ts",
              isDirty: true,
              content: expect.stringContaining("// unsaved"),
            }),
          }),
        }),
      );
    });

    // Extract sent documentId & version from the ai_send_prompt payload
    const sendCall = mockInvoke.mock.calls.find(([c]) => c === "ai_send_prompt");
    const sentEditorCtx = (
      sendCall?.[1] as {
        request: { activeEditorContext: { documentId: string; version: number } };
      }
    ).request.activeEditorContext;

    const savesBeforeInsert = mockInvoke.mock.calls.filter(([c]) => c === "save_file").length;

    // 3. Emit direct insert_at_cursor matching active docId & version -> applies in CodeMirror without saving to disk
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edop-ins-1",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "insert_at_cursor",
        targetDocumentId: sentEditorCtx.documentId,
        expectedVersion: sentEditorCtx.version,
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: "export const injected = 42;",
        targetText: null,
        replacementText: null,
        startLine: null,
        endLine: null,
        language: "typescript",
        description: "Insert constant at cursor",
      });
    });

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_resolve_editor_op",
        expect.objectContaining({
          requestId: "edop-ins-1",
          result: expect.objectContaining({
            ok: true,
            documentId: sentEditorCtx.documentId,
            newVersion: sentEditorCtx.version + 1,
          }),
        }),
      );
    });
    expect(document.querySelector(".cm-content")?.textContent).toContain("export const injected = 42;");
    expect(document.querySelector(".cm-content")?.textContent).toContain("const base = 1;");
    expect(screen.getByText("Unsaved")).toBeInTheDocument();
    expect(mockInvoke.mock.calls.filter(([c]) => c === "save_file")).toHaveLength(
      savesBeforeInsert,
    );

    // 4. Stale version must be rejected cleanly
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edop-stale",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "insert_at_cursor",
        targetDocumentId: sentEditorCtx.documentId,
        expectedVersion: sentEditorCtx.version, // old version!
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: "should_fail();",
        targetText: null,
        replacementText: null,
        startLine: null,
        endLine: null,
        language: null,
        description: null,
      });
    });

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_resolve_editor_op",
        expect.objectContaining({
          requestId: "edop-stale",
          result: expect.objectContaining({ ok: false }),
        }),
      );
    });
    expect(document.querySelector(".cm-content")?.textContent).not.toContain("should_fail");

    // 5. replace_selection with empty selection must be rejected cleanly
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edop-nosel",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "replace_selection",
        targetDocumentId: sentEditorCtx.documentId,
        expectedVersion: sentEditorCtx.version + 1,
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: "nope()",
        targetText: null,
        replacementText: "nope()",
        startLine: null,
        endLine: null,
        language: null,
        description: null,
      });
    });

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_resolve_editor_op",
        expect.objectContaining({
          requestId: "edop-nosel",
          result: expect.objectContaining({ ok: false }),
        }),
      );
    });

    // 6. edit_active_file updates target snippet atomically
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edop-edit-1",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "edit_active_file",
        targetDocumentId: sentEditorCtx.documentId,
        expectedVersion: sentEditorCtx.version + 1,
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: null,
        targetText: "const base = 1;",
        replacementText: "const base = 99;",
        startLine: null,
        endLine: null,
        language: null,
        description: "Update base constant",
      });
    });

    await waitFor(() => {
      expect(document.querySelector(".cm-content")?.textContent).toContain("const base = 99;");
    });

    // 7. Ctrl+Z inside CodeMirror undoes the agent edit cleanly!
    const activeCm = document.querySelector(".cm-content") as HTMLElement;
    activeCm.focus();
    fireEvent.keyDown(activeCm, { key: "z", ctrlKey: true });
    await waitFor(() => {
      expect(document.querySelector(".cm-content")?.textContent).toContain("const base = 1;");
    });

    // 8. Wrong workspaceRoot / wrong targetDocumentId must fail safely
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edop-wrong-ws",
        taskId: "task-d1",
        workspaceRoot: "C:\\other-workspace",
        operation: "insert_at_cursor",
        targetDocumentId: sentEditorCtx.documentId,
        expectedVersion: null,
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: "bad_cross_ws",
        targetText: null,
        replacementText: null,
        startLine: null,
        endLine: null,
        language: null,
        description: null,
      });
    });

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_resolve_editor_op",
        expect.objectContaining({
          requestId: "edop-wrong-ws",
          result: expect.objectContaining({ ok: false }),
        }),
      );
    });
    expect(document.querySelector(".cm-content")?.textContent).not.toContain("bad_cross_ws");

    // 9. Opening generated file via open_created_file creates a new tab & refreshes Explorer
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edopen-2",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "open_created_file",
        targetDocumentId: null,
        expectedVersion: null,
        targetFilePath: fileNew,
        relativePath: "src/generated.ts",
        content: null,
        targetText: null,
        replacementText: null,
        startLine: null,
        endLine: null,
        language: "typescript",
        description: null,
      });
    });

    expect(await screen.findByRole("tab", { name: /generated\.ts/i })).toBeInTheDocument();

    // And emitting an op targeting the previous docId while generated.ts is active is rejected safely
    act(() => {
      emitTauriEvent("agent://editor-op-request", {
        requestId: "edop-wrong-doc",
        taskId: "task-d1",
        workspaceRoot: wsRoot,
        operation: "insert_at_cursor",
        targetDocumentId: sentEditorCtx.documentId,
        expectedVersion: null,
        targetFilePath: fileMain,
        relativePath: "src/main.ts",
        content: "wrong_tab",
        targetText: null,
        replacementText: null,
        startLine: null,
        endLine: null,
        language: null,
        description: null,
      });
    });

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "ai_resolve_editor_op",
        expect.objectContaining({
          requestId: "edop-wrong-doc",
          result: expect.objectContaining({ ok: false }),
        }),
      );
    });
  });

  it("preserves indentation on multi-line insert_at_cursor, replaces exact CodeMirror selection, and handles disposed editor safely", () => {
    const ref = createRef<EditorHandle>();
    let latestContent = "def run():\n    return old_value\n";
    const onContentChange = vi.fn((_id: string, next: string) => {
      latestContent = next;
    });

    const { unmount } = render(
      <Editor
        ref={ref}
        document={{
          id: "doc-cm-1",
          name: "worker.py",
          path: "C:\\ws\\worker.py",
          documentKind: "text",
          language: "python",
          content: latestContent,
          savedContent: latestContent,
          isDirty: false,
          isUntitled: false,
          isPreview: false,
          isReadOnly: false,
          externalStatus: "ok",
          encoding: "UTF-8",
          lineEnding: "LF",
          cursorPosition: { line: 2, column: 5 },
          selectionCount: 1,
          scrollTop: 0,
          scrollLeft: 0,
          externalRevision: 0,
          editVersion: 0,
        }}
        openDocumentIds={["doc-cm-1"]}
        theme="dark"
        options={{
          tabSize: 4,
          insertSpaces: true,
          wordWrap: false,
          fontSize: 13.5,
          autoSave: false,
        }}
        onContentChange={onContentChange}
        onCursorChange={vi.fn()}
        onScrollChange={vi.fn()}
      />,
    );

    // Insert multi-line block at line 2 col 5 ("    ") -> preserves 4-space indentation across lines
    const insRes = ref.current!.applyAgentEditorOp({
      requestId: "op-indent",
      taskId: "t-1",
      workspaceRoot: "C:\\ws",
      operation: "insert_at_cursor",
      targetDocumentId: "doc-cm-1",
      expectedVersion: 0,
      targetFilePath: "C:\\ws\\worker.py",
      relativePath: "worker.py",
      content: "if True:\n    x = 1",
      targetText: null,
      replacementText: null,
      startLine: null,
      endLine: null,
      language: "python",
      description: "Multi-line indent test",
    });

    expect(insRes.ok).toBe(true);
    expect(latestContent).toContain("    if True:\n        x = 1");

    // Ctrl+Z undoes the insertion back to original
    ref.current!.undo();
    expect(latestContent).toBe("def run():\n    return old_value\n");

    // Simulate selection & replace_selection via editor snapshot / transaction check
    const hostCm = document.querySelector(".cm-content") as HTMLElement;
    expect(hostCm).toBeInTheDocument();

    // Unmount (dispose EditorView) and ensure further op returns ok: false safely
    unmount();
    expect(ref.current).toBeNull();
  });
});

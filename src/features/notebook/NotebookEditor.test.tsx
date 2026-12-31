import { StrictMode } from "react";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import {
  renderNotebookMarkdownHtml,
  sanitizeNotebookHtml,
} from "@/features/notebook/markdownRenderer";
import {
  parseNotebookJson,
  serializeNotebookJson,
} from "@/features/notebook/notebookFormat";
import type {
  KernelStatusEvent,
  NotebookExecutionEvent,
} from "@/services/notebook/notebookTypes";

const mockInvoke = vi.fn();
const kernelStatusListeners = new Set<(ev: { payload: KernelStatusEvent }) => void>();
const execEventListeners = new Set<(ev: { payload: NotebookExecutionEvent }) => void>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, cb: (ev: { payload: unknown }) => void) => {
    if (eventName === "notebook://kernel-status") {
      kernelStatusListeners.add(cb as (ev: { payload: KernelStatusEvent }) => void);
    } else if (eventName === "notebook://execution-event") {
      execEventListeners.add(cb as (ev: { payload: NotebookExecutionEvent }) => void);
    }
    return () => {
      kernelStatusListeners.delete(cb as (ev: { payload: KernelStatusEvent }) => void);
      execEventListeners.delete(cb as (ev: { payload: NotebookExecutionEvent }) => void);
    };
  }),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    onCloseRequested: vi.fn(async () => () => {}),
    destroy: vi.fn(async () => {}),
  }),
}));

const SAMPLE_NOTEBOOK = JSON.stringify(
  {
    nbformat: 4,
    nbformat_minor: 5,
    custom_top_key: { preserve: true },
    metadata: {
      kernelspec: { display_name: "Python 3", language: "python", name: "python3" },
      language_info: { name: "python", version: "3.13.0" },
      authors: [{ name: "SUTRA" }],
    },
    cells: [
      {
        id: "md-1",
        cell_type: "markdown",
        metadata: { tags: ["intro"] },
        source: ["# Notebook Title\n", "\n", "| A | B |\n", "| --- | --- |\n", "| 1 | 2 |"],
      },
      {
        id: "code-1",
        cell_type: "code",
        execution_count: 3,
        metadata: { collapsed: false },
        source: ["print('hello notebook')\n", "1 + 1"],
        outputs: [
          { output_type: "stream", name: "stdout", text: ["hello notebook\n"] },
          {
            output_type: "execute_result",
            execution_count: 3,
            data: {
              "text/plain": ["2"],
              "image/png": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
            },
            metadata: {},
          },
        ],
      },
      {
        id: "raw-1",
        cell_type: "raw",
        metadata: { format: "rst" },
        source: ["Raw metadata block"],
        custom_cell_field: "keep-me",
      },
    ],
  },
  null,
  1,
);

describe("SUTRA Native Jupyter Notebook Editor", () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    kernelStatusListeners.clear();
    execEventListeners.clear();
    mockInvoke.mockReset();
  });

  it("parses and serializes .ipynb faithfully while preserving unknown fields and cell metadata", () => {
    const parsed = parseNotebookJson(SAMPLE_NOTEBOOK);
    expect(parsed.parseError).toBeNull();
    expect(parsed.cells).toHaveLength(3);
    expect(parsed.cells[0]!.cellType).toBe("markdown");
    expect(parsed.cells[1]!.executionCount).toBe(3);
    expect(parsed.cells[2]!.rawExtras).toEqual({ custom_cell_field: "keep-me" });

    const serialized = serializeNotebookJson(parsed);
    const reParsed = JSON.parse(serialized) as Record<string, unknown>;
    expect(reParsed.custom_top_key).toEqual({ preserve: true });
    expect((reParsed.metadata as Record<string, unknown>).authors).toEqual([
      { name: "SUTRA" },
    ]);
    const cells = reParsed.cells as Array<Record<string, unknown>>;
    expect(cells[2]!.custom_cell_field).toBe("keep-me");
    expect(cells[1]!.execution_count).toBe(3);
  });

  it("renders Markdown tables/headings cleanly and sanitizes unsafe HTML", () => {
    const mdHtml = renderNotebookMarkdownHtml(
      "# Heading\n\n- item 1\n\n| Col1 | Col2 |\n| --- | --- |\n| x | y |\n\n[Link](javascript:alert(1))",
    );
    expect(mdHtml).toContain("<h1>Heading</h1>");
    expect(mdHtml).toContain("<li>item 1</li>");
    expect(mdHtml).toContain("<table class=\"sutra-md-table\">");
    expect(mdHtml).toContain('href="#"');

    const safe = sanitizeNotebookHtml(
      '<div><table><tr><th>A</th></tr></table><script>window.pwn=1</script><img src="x" onerror="alert(1)" /></div>',
    );
    expect(safe).toContain("<table>");
    expect(safe).not.toContain("<script");
    expect(safe).not.toContain("onerror");
  });

  it("opens .ipynb files in dedicated NotebookEditor, supports cell ops, runs kernel, and saves without auto-executing", async () => {
    const user = userEvent.setup();
    const nbPath = "/workspace/demo.ipynb";
    const savedWrites: string[] = [];
    const executeCalls: Array<{ code: string; cellId: string }> = [];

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
                name: "demo.ipynb",
                path: nbPath,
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
        return {
          path: nbPath,
          name: "demo.ipynb",
          content: SAMPLE_NOTEBOOK,
          encoding: "UTF-8",
          lineEnding: "LF",
        };
      }
      if (cmd === "notebook_discover_kernels") {
        return {
          kernels: [
            {
              id: "kernelspec:python3",
              name: "python3",
              displayName: "Python 3",
              language: "python",
              pythonExecutable: "python",
              argv: ["python", "-m", "ipykernel_launcher"],
              resourceDir: null,
              source: "kernelspec",
              hasIpykernel: true,
              hasJupyterClient: true,
              isReady: true,
            },
          ],
          bridgePython: "python",
          jupyterReady: true,
          guidance: [],
        };
      }
      if (cmd === "notebook_start_kernel") {
        const sk = String(args?.sessionKey ?? "");
        act(() => {
          for (const cb of kernelStatusListeners) {
            cb({ payload: { sessionKey: sk, status: "idle", kernelName: "python3", message: null } });
          }
        });
        return null;
      }
      if (cmd === "notebook_execute_cell") {
        const sk = String(args?.sessionKey ?? "");
        const reqId = String(args?.requestId ?? "");
        const cellId = String(args?.cellId ?? "");
        const code = String(args?.code ?? "");
        executeCalls.push({ code, cellId });
        act(() => {
          for (const cb of execEventListeners) {
            cb({
              payload: {
                sessionKey: sk,
                kind: "output",
                requestId: reqId,
                cellId,
                output: { output_type: "stream", name: "stdout", text: "LIVE_42\n" },
              },
            });
            cb({
              payload: {
                sessionKey: sk,
                kind: "execute_reply",
                requestId: reqId,
                cellId,
                executionCount: 1,
                status: "ok",
              },
            });
          }
        });
        return null;
      }
      if (cmd === "save_file") {
        savedWrites.push(String(args?.content ?? ""));
        return { path: nbPath, name: "demo.ipynb", lineEnding: "LF" };
      }
      return null;
    });

    render(<App />);

    // Open demo.ipynb from Explorer
    const nbEntry = await screen.findByRole("treeitem", { name: /demo\.ipynb/i });
    await user.click(nbEntry);

    const nbHost = await screen.findByTestId(
      "sutra-notebook-editor",
      {},
      { timeout: 5000 },
    );
    expect(nbHost).toBeInTheDocument();
    // Plain-text CodeMirror document editor should NOT mount for .ipynb
    expect(screen.queryByTestId("sutra-codemirror-host")).not.toBeInTheDocument();

    // Never auto-executes on open
    expect(executeCalls).toHaveLength(0);

    // Markdown rendered, Code output & PNG rendered, Raw block present
    expect(within(nbHost).getByRole("heading", { name: "Notebook Title" })).toBeInTheDocument();
    await waitFor(() => {
      expect(within(nbHost).getAllByText(/hello notebook/).length).toBeGreaterThanOrEqual(2);
    });
    expect(within(nbHost).getByAltText("Notebook cell output")).toBeInTheDocument();

    // Disable Auto Save before asserting manual Unsaved badge & Save button write count
    await user.click(screen.getByRole("button", { name: /Auto Save On/i }));
    expect(
      screen.getByRole("button", { name: /Auto Save Off/i }),
    ).toBeInTheDocument();

    // Add a code cell (marks notebook Unsaved)
    await user.click(within(nbHost).getByRole("button", { name: /^Code$/i }));
    await waitFor(() => {
      expect(screen.getAllByTestId(/nb-cell-/)).toHaveLength(4);
    });
    expect(screen.getByText("Unsaved")).toBeInTheDocument();

    // Execute cell 2 (code-1) using Run button -> real event flow populates LIVE_42 output
    const runBtn = within(nbHost).getByRole("button", { name: /Run cell 3/i });
    await user.click(runBtn);

    await waitFor(() => {
      expect(executeCalls).toHaveLength(1);
      expect(within(nbHost).getByText(/LIVE_42/)).toBeInTheDocument();
    });

    // Save writes valid .ipynb JSON preserving metadata
    await user.click(screen.getByRole("button", { name: /^Save$/i }));
    await waitFor(() => {
      expect(savedWrites).toHaveLength(1);
    });
    const savedJson = JSON.parse(savedWrites[0]!) as Record<string, unknown>;
    expect(savedJson.custom_top_key).toEqual({ preserve: true });
    expect((savedJson.cells as unknown[]).length).toBe(4);
  });

  it("prints cell outputs only once under React StrictMode and unstable parent callbacks across repeated runs", async () => {
    const user = userEvent.setup();
    const nbPath = "/workspace/strict.ipynb";
    const singleCellNb = JSON.stringify({
      nbformat: 4,
      nbformat_minor: 5,
      metadata: {
        kernelspec: { display_name: "Python 3", language: "python", name: "python3" },
        language_info: { name: "python" },
      },
      cells: [
        {
          id: "c1",
          cell_type: "code",
          execution_count: null,
          metadata: {},
          source: ["print('ONCE_ONLY')"],
          outputs: [],
        },
      ],
    });

    let runSeq = 0;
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
                name: "strict.ipynb",
                path: nbPath,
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
        return {
          path: nbPath,
          name: "strict.ipynb",
          content: singleCellNb,
          encoding: "UTF-8",
          lineEnding: "LF",
        };
      }
      if (cmd === "notebook_discover_kernels") {
        return {
          kernels: [
            {
              id: "kernelspec:python3",
              name: "python3",
              displayName: "Python 3",
              language: "python",
              pythonExecutable: "python",
              argv: ["python", "-m", "ipykernel_launcher"],
              resourceDir: null,
              source: "kernelspec",
              hasIpykernel: true,
              hasJupyterClient: true,
              isReady: true,
            },
          ],
          bridgePython: "python",
          jupyterReady: true,
          guidance: [],
        };
      }
      if (cmd === "notebook_start_kernel") {
        const sk = String(args?.sessionKey ?? "");
        act(() => {
          for (const cb of kernelStatusListeners) {
            cb({ payload: { sessionKey: sk, status: "idle", kernelName: "python3", message: null } });
          }
        });
        return null;
      }
      if (cmd === "notebook_execute_cell") {
        runSeq += 1;
        const marker = `ONCE_OUTPUT_RUN_${runSeq}`;
        const sk = String(args?.sessionKey ?? "");
        const reqId = String(args?.requestId ?? "");
        const cellId = String(args?.cellId ?? "");
        act(() => {
          for (const cb of execEventListeners) {
            cb({
              payload: {
                sessionKey: sk,
                kind: "output",
                requestId: reqId,
                cellId,
                output: { output_type: "stream", name: "stdout", text: `${marker}\n` },
              },
            });
            cb({
              payload: {
                sessionKey: sk,
                kind: "execute_reply",
                requestId: reqId,
                cellId,
                executionCount: runSeq,
                status: "ok",
              },
            });
          }
        });
        return null;
      }
      return null;
    });

    // Mount under StrictMode just like src/main.tsx
    render(
      <StrictMode>
        <App />
      </StrictMode>,
    );

    const nbEntry = await screen.findByRole("treeitem", { name: /strict\.ipynb/i });
    await user.click(nbEntry);

    const nbHost = await screen.findByTestId("sutra-notebook-editor", {}, { timeout: 5000 });
    await waitFor(() => {
      // Wait for async listen() promises to settle
      expect(execEventListeners.size).toBe(1);
    });

    const runBtn = within(nbHost).getByRole("button", { name: /Run cell 1/i });
    await user.click(runBtn);

    await waitFor(() => {
      expect(within(nbHost).getAllByText(/ONCE_OUTPUT_RUN_1/)).toHaveLength(1);
    });

    // Run a second time -> previous outputs cleared, new output appears ONCE (never duplicated)
    await user.click(runBtn);

    await waitFor(() => {
      expect(within(nbHost).getAllByText(/ONCE_OUTPUT_RUN_2/)).toHaveLength(1);
    });
    expect(within(nbHost).queryByText(/ONCE_OUTPUT_RUN_1/)).not.toBeInTheDocument();
    expect(execEventListeners.size).toBe(1);
  });
});

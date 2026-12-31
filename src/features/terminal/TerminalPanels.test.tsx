import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { DebugConsolePanel } from "@/components/panels/DebugConsolePanel";
import { DockPanel } from "@/components/panels/DockPanel";
import { OutputPanel } from "@/components/panels/OutputPanel";
import { ProblemsPanel } from "@/components/panels/ProblemsPanel";
import { TerminalPanel } from "@/components/terminal/TerminalPanel";
import { usePanelState } from "@/features/panels/usePanelState";
import { useTerminalSessions } from "@/features/terminal/useTerminalSessions";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

const terminalPasteSpy = vi.fn();

vi.mock("@xterm/xterm", () => {
  class MockTerminal {
    cols = 80;
    rows = 24;
    options: Record<string, unknown> = {};
    private keyHandler: ((ev: KeyboardEvent) => boolean) | null = null;
    private dataCallbacks = new Set<(data: string) => void>();
    private hostEl: HTMLElement | null = null;
    loadAddon() {}
    open(container: HTMLElement) {
      this.hostEl = container;
      container.addEventListener("keydown", (ev) => {
        if (this.keyHandler) {
          this.keyHandler(ev);
        }
      });
    }
    attachCustomKeyEventHandler(fn: (ev: KeyboardEvent) => boolean) {
      this.keyHandler = fn;
    }
    onData(cb: (data: string) => void) {
      this.dataCallbacks.add(cb);
      return {
        dispose: () => {
          this.dataCallbacks.delete(cb);
        },
      };
    }
    onResize() {
      return { dispose: () => {} };
    }
    write() {}
    clear() {}
    focus() {
      this.hostEl?.focus();
    }
    dispose() {
      this.dataCallbacks.clear();
    }
    hasSelection() {
      return false;
    }
    getSelection() {
      return "";
    }
    paste(text: string) {
      terminalPasteSpy(text);
      for (const cb of this.dataCallbacks) {
        cb(text);
      }
    }
    clearSelection() {}
  }
  return { Terminal: MockTerminal };
});

vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit() {}
  },
}));

vi.mock("@xterm/addon-web-links", () => ({
  WebLinksAddon: class {},
}));

function TerminalPanelHarness() {
  const [wsRoot] = useState("/workspace/demo");
  const panel = usePanelState();
  const terminal = useTerminalSessions({
    workspaceRoot: wsRoot,
    panelIsOpen: panel.layout.isOpen,
    activePanelTab: panel.layout.activeTab,
    onLog: panel.appendOutput,
  });

  return (
    <div data-testid="harness" data-placement={panel.layout.placement}>
      <button
        type="button"
        onClick={() => panel.togglePanelTab("terminal")}
      >
        Toggle Terminal
      </button>
      <DockPanel
        layout={panel.layout}
        terminalCount={terminal.sessions.length}
        outputCount={panel.outputEntries.length}
        onSelectTab={panel.openPanelTab}
        onSetPlacement={panel.setPlacement}
        onResize={panel.setSizePx}
        onClose={panel.closePanel}
      >
        <TerminalPanel
          isVisible={panel.layout.activeTab === "terminal"}
          theme="dark"
          shells={terminal.shells}
          preferredShellId={terminal.preferredShellId}
          sessions={terminal.sessions}
          activeSessionId={terminal.activeSessionId}
          onSelectSession={terminal.setActiveSessionId}
          onCreateSession={(shellId) => {
            void terminal.createSession(shellId);
          }}
          onSetPreferredShell={terminal.setPreferredShell}
          onRenameSession={(id, name) => {
            void terminal.renameSession(id, name);
          }}
          onCloseSession={(id) => {
            void terminal.closeSession(id);
          }}
          onRestartSession={(id) => {
            void terminal.restartSession(id);
          }}
          onClearSession={terminal.clearTerminal}
          onInput={terminal.sendInput}
          onResize={terminal.resize}
          registerViewport={terminal.registerViewport}
        />
        <OutputPanel
          isVisible={panel.layout.activeTab === "output"}
          entries={panel.outputEntries}
          onClear={panel.clearOutput}
        />
        <ProblemsPanel isVisible={panel.layout.activeTab === "problems"} />
        <DebugConsolePanel
          isVisible={panel.layout.activeTab === "debug-console"}
        />
      </DockPanel>
    </div>
  );
}

describe("SUTRA Dockable Panel & Integrated Terminal", () => {
  let seq = 1;

  beforeEach(() => {
    seq = 1;
    terminalPasteSpy.mockReset();
    mockInvoke.mockReset();
    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "load_panel_layout") {
          return {
            placement: "bottom",
            sizePx: 250,
            isOpen: true,
            activeTab: "terminal",
          };
        }
        if (cmd === "list_available_shells") {
          return [
            {
              id: "pwsh",
              name: "PowerShell 7",
              executable: "pwsh.exe",
              args: ["-NoLogo"],
              version: "PowerShell 7.4",
              isDefault: true,
            },
            {
              id: "cmd",
              name: "Command Prompt",
              executable: "cmd.exe",
              args: [],
              version: null,
              isDefault: false,
            },
          ];
        }
        if (cmd === "load_terminal_workspace_state") {
          return {
            scopeKey: "/workspace/demo",
            activeTerminalId: "restored-1",
            preferredShellId: "pwsh",
            sessions: [
              {
                id: "restored-1",
                tabOrder: 0,
                name: "Dev Server",
                shellId: "pwsh",
                shellExecutable: "pwsh.exe",
                cwd: "/workspace/demo",
                createdAt: 1700000000,
              },
            ],
          };
        }
        if (cmd === "create_terminal_session") {
          const opts = (args?.options as Record<string, unknown> | undefined) ?? {};
          const id = (opts.id as string | null) ?? `term-new-${seq++}`;
          return {
            id,
            name: (opts.name as string | null) ?? "Command Prompt",
            shellId: (opts.shellId as string | null) ?? "cmd",
            shellName: "Command Prompt",
            shellExecutable: "cmd.exe",
            args: [],
            cwd: (opts.cwd as string | null) ?? "/workspace/demo",
            state: "running",
            createdAt: 1700000100,
            exitCode: null,
            notice: null,
          };
        }
        return null;
      },
    );
  });

  it("restores terminal sessions cleanly, creates/switches/renames/closes independent tabs", async () => {
    const user = userEvent.setup();
    render(<TerminalPanelHarness />);

    const tablist = await screen.findByRole("tablist", {
      name: "Terminal sessions",
    });
    expect(
      await within(tablist).findByRole("tab", { name: /Dev Server/i }),
    ).toBeInTheDocument();

    // Create a second terminal session
    await user.click(screen.getByRole("button", { name: "New Terminal" }));
    expect(
      await within(tablist).findByRole("tab", { name: /Command Prompt/i }),
    ).toBeInTheDocument();

    // Switch back to first tab and rename it
    const devTab = within(tablist).getByRole("tab", { name: /Dev Server/i });
    await user.click(devTab);
    expect(devTab).toHaveAttribute("aria-selected", "true");

    await user.click(screen.getByRole("button", { name: "Rename Terminal" }));
    const renameInput = within(tablist).getByRole("textbox");
    await user.clear(renameInput);
    await user.type(renameInput, "Watcher{Enter}");

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("rename_terminal_session", {
        sessionId: "restored-1",
        name: "Watcher",
      });
    });

    // Closing one session leaves the other active
    await user.click(screen.getByRole("button", { name: "Close Watcher" }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("close_terminal_session", {
        sessionId: "restored-1",
      });
      expect(
        within(tablist).queryByRole("tab", { name: /Watcher/i }),
      ).not.toBeInTheDocument();
      expect(
        within(tablist).getByRole("tab", { name: /Command Prompt/i }),
      ).toBeInTheDocument();
    });
  });

  it("switches panel tabs, changes dock placement, collapses, and persists layout", async () => {
    const user = userEvent.setup();
    render(<TerminalPanelHarness />);

    await screen.findByRole("tablist", { name: "Terminal sessions" });

    await user.click(screen.getByRole("tab", { name: /^Output/i }));
    expect(screen.getByLabelText("SUTRA Output")).toBeVisible();

    await user.click(screen.getByRole("tab", { name: /^Problems/i }));
    expect(screen.getByLabelText("Problems Panel")).toBeVisible();
    expect(
      screen.getByText(/No problems have been detected in open workspace files\./i),
    ).toBeVisible();

    await user.click(screen.getByRole("tab", { name: /^Debug Console/i }));
    expect(screen.getByLabelText("Debug Console Panel")).toBeVisible();

    // Dock Left -> Right -> Bottom and verify SQLite persistence
    await user.click(screen.getByRole("button", { name: "Dock Panel Left" }));
    expect(screen.getByTestId("harness")).toHaveAttribute(
      "data-placement",
      "left",
    );

    await user.click(screen.getByRole("button", { name: "Dock Panel Right" }));
    expect(screen.getByTestId("harness")).toHaveAttribute(
      "data-placement",
      "right",
    );

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_panel_layout",
        expect.objectContaining({
          scopeKey: "__global__",
          layout: expect.objectContaining({
            placement: "right",
            activeTab: "debug-console",
          }),
        }),
      );
    });

    await user.click(screen.getByRole("button", { name: "Close Panel" }));
    expect(
      screen.queryByRole("region", { name: "Workbench Panel" }),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Toggle Terminal" }));
    expect(
      screen.getByRole("region", { name: "Workbench Panel" }),
    ).toBeInTheDocument();
  });

  it("pastes clipboard content once per Ctrl+V, Ctrl+Shift+V, Shift+Insert, contextmenu, or native paste", async () => {
    const readTextMock = vi.fn().mockResolvedValue("echo hello_sutra");
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        readText: readTextMock,
        writeText: vi.fn().mockResolvedValue(undefined),
      },
    });

    render(<TerminalPanelHarness />);
    const viewport = await screen.findByTestId("terminal-viewport-restored-1");
    const host = viewport.querySelector(".sutra-terminal-xterm-host") as HTMLElement;

    // 1) Ctrl+V followed by a native paste event (Chromium/WebView2 race) only pastes once.
    fireEvent.keyDown(host, { key: "v", ctrlKey: true });
    await waitFor(
      () => {
        expect(terminalPasteSpy).toHaveBeenCalledTimes(1);
      },
      { timeout: 3000 },
    );
    const nativePasteAfterCtrlV = new Event("paste", {
      bubbles: true,
      cancelable: true,
    }) as Event & { clipboardData?: { getData: (type: string) => string } };
    nativePasteAfterCtrlV.clipboardData = {
      getData: () => "echo hello_sutra",
    };
    host.dispatchEvent(nativePasteAfterCtrlV);
    expect(terminalPasteSpy).toHaveBeenCalledTimes(1);
    expect(
      mockInvoke.mock.calls.filter(
        ([cmd, payload]) =>
          cmd === "write_terminal_input" &&
          (payload as { data?: string })?.data === "echo hello_sutra",
      ),
    ).toHaveLength(1);

    // 2) Ctrl+Shift+V pastes once.
    await new Promise((r) => setTimeout(r, 260));
    fireEvent.keyDown(host, { key: "V", ctrlKey: true, shiftKey: true });
    await waitFor(() => {
      expect(terminalPasteSpy).toHaveBeenCalledTimes(2);
    });

    // 3) Shift+Insert pastes once.
    await new Promise((r) => setTimeout(r, 260));
    fireEvent.keyDown(host, { key: "Insert", shiftKey: true });
    await waitFor(() => {
      expect(terminalPasteSpy).toHaveBeenCalledTimes(3);
    });

    // 4) Right-click context menu pastes once.
    await new Promise((r) => setTimeout(r, 260));
    fireEvent.contextMenu(viewport);
    await waitFor(() => {
      expect(terminalPasteSpy).toHaveBeenCalledTimes(4);
    });

    // 5) Standalone native paste (e.g. Win+V clipboard history) pastes once.
    await new Promise((r) => setTimeout(r, 260));
    const standalonePaste = new Event("paste", {
      bubbles: true,
      cancelable: true,
    }) as Event & { clipboardData?: { getData: (type: string) => string } };
    standalonePaste.clipboardData = {
      getData: () => "dir /b",
    };
    host.dispatchEvent(standalonePaste);
    expect(terminalPasteSpy).toHaveBeenCalledTimes(5);
    expect(terminalPasteSpy).toHaveBeenLastCalledWith("dir /b");
  });
});

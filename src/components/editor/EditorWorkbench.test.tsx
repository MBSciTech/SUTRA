import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

describe("SUTRA Editor Workbench", () => {
  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    mockInvoke.mockReset();
    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_app_info") {
          return {
            name: "SUTRA",
            version: "0.1.0",
            platform: "Windows (x86_64)",
          };
        }
        if (cmd === "open_file") {
          return {
            path: "C:\\workspace\\demo.py",
            name: "demo.py",
            content: "def greet(name: str) -> str:\n    return f'Hello, {name}'\n",
            encoding: "UTF-8",
            lineEnding: "LF",
          };
        }
        if (cmd === "save_file") {
          return {
            path: String(args?.path ?? "C:\\workspace\\demo.py"),
            name: "demo.py",
            lineEnding: String(args?.lineEnding ?? "LF"),
          };
        }
        return null;
      },
    );
  });

  it("renders empty state with verified backend info and opens a CodeMirror editor on New File", async () => {
    const user = userEvent.setup();
    render(<App />);

    expect(
      await screen.findByText(/Runtime verified: SUTRA v0\.1\.0/i),
    ).toBeInTheDocument();

    const emptyState = screen.getByLabelText("SUTRA Editor Empty State");
    await user.click(within(emptyState).getByRole("button", { name: /New File/i }));

    expect(screen.getByRole("tab", { name: /Untitled-1/i })).toBeInTheDocument();
    expect(screen.getByTestId("sutra-codemirror-host")).toBeInTheDocument();
    expect(document.querySelector(".cm-editor")).toBeInTheDocument();
    expect(screen.getByTestId("status-cursor")).toHaveTextContent("Ln 1, Col 1");
  });

  it("opens a file via Tauri IPC, toggles themes without losing content, and prompts before closing dirty tabs", async () => {
    const user = userEvent.setup();
    render(<App />);

    const emptyState = screen.getByLabelText("SUTRA Editor Empty State");
    await user.click(within(emptyState).getByRole("button", { name: /Open File/i }));

    expect(await screen.findByRole("tab", { name: /demo\.py/i })).toBeInTheDocument();
    expect(screen.getByLabelText("Document language")).toHaveValue("python");
    expect(document.querySelector(".cm-content")?.textContent).toContain("def greet");

    // Switch theme from Dark -> Light and verify content persists without recreating editor.
    const themeBtn = screen.getByRole("button", { name: /Toggle Theme/i });
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    await user.click(themeBtn);
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    expect(document.querySelector(".cm-content")?.textContent).toContain("def greet");

    // Edit content inside CodeMirror and verify dirty status + save prompt on close.
    const cmContent = document.querySelector(".cm-content") as HTMLElement;
    cmContent.focus();
    await user.keyboard("print('ok'){Enter}");

    await waitFor(() => {
      expect(screen.getByText("Unsaved")).toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: /Close demo\.py/i }));
    const dialog = screen.getByRole("dialog");
    expect(dialog).toHaveTextContent(/Save changes to "demo\.py"\?/i);

    await user.click(within(dialog).getByRole("button", { name: /^Save$/i }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "save_file",
        expect.objectContaining({
          path: "C:\\workspace\\demo.py",
        }),
      );
      expect(screen.queryByRole("tab", { name: /demo\.py/i })).not.toBeInTheDocument();
    });
  });

  it("supports Ctrl+N, Ctrl+F search panel, Ctrl+Tab switching, and Ctrl+Shift+P reservation", async () => {
    const user = userEvent.setup();
    render(<App />);

    fireEvent.keyDown(document.body, { key: "n", ctrlKey: true });
    expect(await screen.findByRole("tab", { name: /Untitled-1/i })).toBeInTheDocument();

    const cmContent = document.querySelector(".cm-content") as HTMLElement;
    cmContent.focus();
    await user.keyboard("hello sutra");

    fireEvent.keyDown(document.body, { key: "n", ctrlKey: true });
    expect(await screen.findByRole("tab", { name: /Untitled-2/i })).toBeInTheDocument();
    expect(document.querySelector(".cm-content")?.textContent).not.toContain("hello sutra");

    // Ctrl+Tab switches back to Untitled-1 and preserves its content.
    fireEvent.keyDown(document.body, { key: "Tab", ctrlKey: true });
    await waitFor(() => {
      expect(document.querySelector(".cm-content")?.textContent).toContain("hello sutra");
    });

    // Ctrl+F opens CodeMirror search & replace panel.
    fireEvent.keyDown(document.body, { key: "f", ctrlKey: true });
    expect(await screen.findByPlaceholderText(/Find/i)).toBeInTheDocument();

    // Ctrl+Shift+P displays reserved notice.
    fireEvent.keyDown(document.body, { key: "P", ctrlKey: true, shiftKey: true });
    expect(
      screen.getByText(/Command Palette \(Ctrl\+Shift\+P\) is reserved/i),
    ).toBeInTheDocument();
  });
});

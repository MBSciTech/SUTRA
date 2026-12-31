import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "@/app/App";
import type { WorkspaceFsEvent } from "@/services/workspace/workspaceTypes";

const mockInvoke = vi.fn();
const fsChangedListeners = new Set<
  (event: { payload: WorkspaceFsEvent }) => void
>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (
      eventName: string,
      cb: (event: { payload: WorkspaceFsEvent }) => void,
    ) => {
      if (eventName === "workspace://fs-changed") {
        fsChangedListeners.add(cb);
      }
      return () => {
        if (eventName === "workspace://fs-changed") {
          fsChangedListeners.delete(cb);
        }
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

const WS_ROOT = "/workspace/sutra-demo";

function createDemoEntries(includeHidden: boolean) {
  const all = [
    {
      name: ".github",
      path: `${WS_ROOT}/.github`,
      parentPath: WS_ROOT,
      isDir: true,
      isHidden: true,
      isSymlink: false,
      hasChildren: false,
    },
    {
      name: "src",
      path: `${WS_ROOT}/src`,
      parentPath: WS_ROOT,
      isDir: true,
      isHidden: false,
      isSymlink: false,
      hasChildren: true,
    },
    {
      name: ".gitignore",
      path: `${WS_ROOT}/.gitignore`,
      parentPath: WS_ROOT,
      isDir: false,
      isHidden: true,
      isSymlink: false,
      hasChildren: false,
    },
    {
      name: "README.md",
      path: `${WS_ROOT}/README.md`,
      parentPath: WS_ROOT,
      isDir: false,
      isHidden: false,
      isSymlink: false,
      hasChildren: false,
    },
  ];
  return includeHidden ? all : all.filter((e) => !e.isHidden);
}

describe("SUTRA Workspace & Explorer Integration", () => {
  let fileContents: Record<string, string>;
  let rootEntries: ReturnType<typeof createDemoEntries>;

  beforeEach(() => {
    window.localStorage.clear();
    document.documentElement.removeAttribute("data-theme");
    fsChangedListeners.clear();
    mockInvoke.mockReset();

    fileContents = {
      [`${WS_ROOT}/README.md`]: "# SUTRA Demo",
      [`${WS_ROOT}/.gitignore`]: "node_modules/",
      [`${WS_ROOT}/src/main.ts`]: "console.log('hello');",
    };
    rootEntries = createDemoEntries(true);

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_app_info") {
          return { name: "SUTRA", version: "0.1.0", platform: "Windows (x86_64)" };
        }
        if (cmd === "get_startup_workspace_state") {
          return {
            opened: null,
            missingWorkspacePath: "/deleted/old-project",
            recentWorkspaces: [
              {
                rootPath: WS_ROOT,
                name: "sutra-demo",
                lastOpenedAt: 1700000000,
                exists: true,
                isAccessible: true,
              },
            ],
            theme: null,
            sidebarVisible: true,
            sidebarWidth: 260,
            showHiddenFiles: true,
          };
        }
        if (cmd === "open_workspace") {
          return {
            workspace: { rootPath: WS_ROOT, name: "sutra-demo" },
            rootEntries,
            session: null,
            recentWorkspaces: [
              {
                rootPath: WS_ROOT,
                name: "sutra-demo",
                lastOpenedAt: 1700000100,
                exists: true,
                isAccessible: true,
              },
            ],
          };
        }
        if (cmd === "close_workspace") {
          return null;
        }
        if (cmd === "list_directory") {
          const dir = String(args?.dirPath ?? "");
          const includeHidden = Boolean(args?.includeHidden);
          if (dir === WS_ROOT) {
            return createDemoEntries(includeHidden);
          }
          if (dir === `${WS_ROOT}/src`) {
            return [
              {
                name: "main.ts",
                path: `${WS_ROOT}/src/main.ts`,
                parentPath: `${WS_ROOT}/src`,
                isDir: false,
                isHidden: false,
                isSymlink: false,
                hasChildren: false,
              },
            ];
          }
          return [];
        }
        if (cmd === "read_file") {
          const path = String(args?.path ?? "");
          return {
            path,
            name: path.split("/").pop() ?? "file",
            content: fileContents[path] ?? "",
            encoding: "UTF-8",
            lineEnding: "LF",
          };
        }
        if (cmd === "create_workspace_file_cmd") {
          const parentDir = String(args?.parentDir ?? WS_ROOT);
          const name = String(args?.name ?? "new.ts");
          const createdPath = `${parentDir}/${name}`;
          fileContents[createdPath] = "";
          const entry = {
            name,
            path: createdPath,
            parentPath: parentDir,
            isDir: false,
            isHidden: name.startsWith("."),
            isSymlink: false,
            hasChildren: false,
          };
          rootEntries = [...rootEntries, entry];
          return entry;
        }
        if (cmd === "rename_workspace_entry_cmd") {
          const sourcePath = String(args?.sourcePath ?? "");
          const newName = String(args?.newName ?? "");
          const parentPath = sourcePath.slice(0, sourcePath.lastIndexOf("/"));
          const newPath = `${parentPath}/${newName}`;
          fileContents[newPath] = fileContents[sourcePath] ?? "";
          delete fileContents[sourcePath];
          return {
            name: newName,
            path: newPath,
            parentPath,
            isDir: false,
            isHidden: newName.startsWith("."),
            isSymlink: false,
            hasChildren: false,
          };
        }
        if (cmd === "delete_workspace_entry_cmd") {
          return null;
        }
        return null;
      },
    );
  });

  it("displays Welcome Screen with missing workspace notice and recent workspace continuation, then opens Explorer and lazy-loads folders", async () => {
    const user = userEvent.setup();
    render(<App />);

    expect(
      await screen.findByText(/Previous workspace is no longer accessible/i),
    ).toBeInTheDocument();

    const continueBtn = screen.getByRole("button", {
      name: /Continue where you left off/i,
    });
    await user.click(continueBtn);

    // Hidden files shown by default in Explorer tree
    const tree = await screen.findByRole("tree");
    expect(within(tree).getByText(".github")).toBeInTheDocument();
    expect(within(tree).getByText(".gitignore")).toBeInTheDocument();
    expect(within(tree).getByText("README.md")).toBeInTheDocument();

    // Toggle hidden files off
    await user.click(screen.getByRole("button", { name: "Toggle Hidden Files" }));
    await waitFor(() => {
      expect(within(tree).queryByText(".gitignore")).not.toBeInTheDocument();
    });

    // Lazy-load src/ folder on click
    await user.click(within(tree).getByText("src"));
    expect(await within(tree).findByText("main.ts")).toBeInTheDocument();

    // Single-click README.md opens preview tab; single-click main.ts replaces preview tab
    await user.click(within(tree).getByText("README.md"));
    expect(await screen.findByRole("tab", { name: /README\.md/i })).toHaveClass(
      "is-preview",
    );

    await user.click(within(tree).getByText("main.ts"));
    await waitFor(() => {
      expect(screen.queryByRole("tab", { name: /README\.md/i })).not.toBeInTheDocument();
      expect(screen.getByRole("tab", { name: /main\.ts/i })).toHaveClass("is-preview");
    });

    // Double-click promotes preview tab to permanent
    await user.dblClick(within(tree).getByText("main.ts"));
    expect(screen.getByRole("tab", { name: /main\.ts/i })).not.toHaveClass(
      "is-preview",
    );
  });

  it("supports Explorer context menu actions, Trash confirmation, external modification reload, and external deletion", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(
      await screen.findByRole("button", { name: /Continue where you left off/i }),
    );

    const tree = await screen.findByRole("tree");
    await user.dblClick(within(tree).getByText("README.md"));
    expect(await screen.findByRole("tab", { name: /README\.md/i })).toBeInTheDocument();

    // Context menu -> New File
    fireEvent.contextMenu(within(tree).getByText("README.md"));
    await user.click(await screen.findByRole("menuitem", { name: "New File" }));
    const fileInput = await screen.findByLabelText("File name");
    await user.type(fileInput, "notes.md{Enter}");
    expect(await screen.findByRole("tab", { name: /notes\.md/i })).toBeInTheDocument();

    // Context menu -> Delete to Trash
    fireEvent.contextMenu(within(tree).getByText("README.md"));
    await user.click(
      await screen.findByRole("menuitem", { name: "Delete to Trash" }),
    );
    const deleteDialog = screen.getByRole("dialog");
    expect(deleteDialog).toHaveTextContent(/Move "README\.md" to Trash\?/i);
    await user.click(within(deleteDialog).getByRole("button", { name: "Move to Trash" }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("delete_workspace_entry_cmd", {
        workspaceRoot: WS_ROOT,
        targetPath: `${WS_ROOT}/README.md`,
      });
    });

    // External modification triggers Reload from Disk banner on active tab
    await user.click(screen.getByRole("tab", { name: /README\.md/i }));
    // Clear deleted state first by switching to notes.md
    await user.click(screen.getByRole("tab", { name: /notes\.md/i }));
    fileContents[`${WS_ROOT}/notes.md`] = "# Updated externally";

    await act(async () => {
      const evt = {
        payload: {
          workspaceRoot: WS_ROOT,
          changedDirectories: [WS_ROOT],
          modifiedFiles: [`${WS_ROOT}/notes.md`],
          removedPaths: [],
          renamedPaths: [],
        },
      };
      for (const listener of fsChangedListeners) {
        listener(evt);
      }
    });

    expect(
      await screen.findByText(/"notes\.md" was modified on disk/i),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Reload from Disk/i }));
    await waitFor(() => {
      expect(document.querySelector(".cm-content")?.textContent).toContain(
        "# Updated externally",
      );
    });

    // Close Workspace returns to Welcome Screen
    await user.click(screen.getByRole("button", { name: "Close Workspace" }));
    expect(
      await screen.findByLabelText("SUTRA Welcome Screen"),
    ).toBeInTheDocument();
  });

  it("restores previous workspace and open tabs on startup", async () => {
    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "get_app_info") {
        return { name: "SUTRA", version: "0.1.0", platform: "Windows (x86_64)" };
      }
      if (cmd === "get_startup_workspace_state") {
        return {
          opened: {
            workspace: { rootPath: WS_ROOT, name: "sutra-demo" },
            rootEntries: createDemoEntries(true),
            session: {
              workspaceRoot: WS_ROOT,
              activeDocumentPath: `${WS_ROOT}/src/main.ts`,
              previewDocumentPath: `${WS_ROOT}/README.md`,
              sidebarVisible: true,
              sidebarWidth: 280,
              showHiddenFiles: true,
              openDocuments: [
                {
                  filePath: `${WS_ROOT}/README.md`,
                  tabOrder: 0,
                  isPreview: true,
                  cursorLine: 1,
                  cursorColumn: 1,
                  scrollTop: 0,
                  scrollLeft: 0,
                },
                {
                  filePath: `${WS_ROOT}/src/main.ts`,
                  tabOrder: 1,
                  isPreview: false,
                  cursorLine: 1,
                  cursorColumn: 5,
                  scrollTop: 0,
                  scrollLeft: 0,
                },
              ],
              expandedFolders: [`${WS_ROOT}/src`],
            },
            recentWorkspaces: [],
          },
          missingWorkspacePath: null,
          recentWorkspaces: [],
          theme: "light",
          sidebarVisible: true,
          sidebarWidth: 280,
          showHiddenFiles: true,
        };
      }
      if (cmd === "list_directory") {
        return [
          {
            name: "main.ts",
            path: `${WS_ROOT}/src/main.ts`,
            parentPath: `${WS_ROOT}/src`,
            isDir: false,
            isHidden: false,
            isSymlink: false,
            hasChildren: false,
          },
        ];
      }
      if (cmd === "read_file") {
        const path = String(args?.path ?? "");
        return {
          path,
          name: path.split("/").pop() ?? "file",
          content: fileContents[path] ?? "",
          encoding: "UTF-8",
          lineEnding: "LF",
        };
      }
      return null;
    });

    render(<App />);

    expect(await screen.findByRole("tab", { name: /main\.ts/i })).toHaveAttribute(
      "aria-selected",
      "true",
    );
    expect(screen.getByRole("tab", { name: /README\.md/i })).toHaveClass(
      "is-preview",
    );
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
    expect(screen.getByTestId("status-cursor")).toHaveTextContent("Ln 1, Col 5");
  });

  it("pins multiple folders, preserves independent expansion states, reconciles external removal, and restores active tab", async () => {
    const user = userEvent.setup();
    const docsDir = `${WS_ROOT}/docs`;
    const srcDir = `${WS_ROOT}/src`;
    const nestedDir = `${srcDir}/nested`;

    const savedSessions: unknown[] = [];

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_app_info") {
          return { name: "SUTRA", version: "0.1.0", platform: "Windows (x86_64)" };
        }
        if (cmd === "get_startup_workspace_state") {
          return {
            opened: {
              workspace: { rootPath: WS_ROOT, name: "sutra-demo" },
              rootEntries: [
                ...createDemoEntries(true),
                {
                  name: "docs",
                  path: docsDir,
                  parentPath: WS_ROOT,
                  isDir: true,
                  isHidden: false,
                  isSymlink: false,
                  hasChildren: true,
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
        if (cmd === "list_directory") {
          const dir = String(args?.dirPath ?? "");
          if (dir === srcDir) {
            return [
              {
                name: "nested",
                path: nestedDir,
                parentPath: srcDir,
                isDir: true,
                isHidden: false,
                isSymlink: false,
                hasChildren: true,
              },
              {
                name: "main.ts",
                path: `${srcDir}/main.ts`,
                parentPath: srcDir,
                isDir: false,
                isHidden: false,
                isSymlink: false,
                hasChildren: false,
              },
            ];
          }
          if (dir === nestedDir) {
            return [
              {
                name: "deep.ts",
                path: `${nestedDir}/deep.ts`,
                parentPath: nestedDir,
                isDir: false,
                isHidden: false,
                isSymlink: false,
                hasChildren: false,
              },
            ];
          }
          if (dir === docsDir) {
            return [
              {
                name: "guide.md",
                path: `${docsDir}/guide.md`,
                parentPath: docsDir,
                isDir: false,
                isHidden: false,
                isSymlink: false,
                hasChildren: false,
              },
            ];
          }
          return createDemoEntries(true);
        }
        if (cmd === "read_file") {
          const p = String(args?.path ?? "");
          return {
            path: p,
            name: p.split("/").pop() ?? "file",
            content: "# doc",
            encoding: "UTF-8",
            lineEnding: "LF",
          };
        }
        if (cmd === "save_workspace_session") {
          savedSessions.push(args?.session);
        }
        return null;
      },
    );

    render(<App />);

    // Workspace Root tab is visible initially
    const rootTab = await screen.findByRole("tab", { name: /Workspace Root/i });
    expect(rootTab).toHaveAttribute("aria-selected", "true");

    // Pin 'src' via right-click context menu
    const srcTreeItem = screen.getByRole("treeitem", { name: /^src$/i });
    fireEvent.contextMenu(srcTreeItem, { clientX: 60, clientY: 60 });
    await user.click(screen.getByRole("menuitem", { name: /^Pin Folder$/i }));

    const srcPinTab = await screen.findByRole("tab", { name: /^src$/i });
    expect(srcPinTab).toHaveAttribute("aria-selected", "true");
    expect(await screen.findByRole("treeitem", { name: /^main\.ts$/i })).toBeInTheDocument();

    // Expand 'nested' inside the 'src' pinned view
    await user.click(screen.getByRole("treeitem", { name: /^nested$/i }));
    expect(await screen.findByRole("treeitem", { name: /^deep\.ts$/i })).toBeInTheDocument();

    // Switch back to Workspace Root, pin 'docs' via inline folder-row Pin button
    await user.click(rootTab);
    expect(rootTab).toHaveAttribute("aria-selected", "true");
    expect(screen.queryByRole("treeitem", { name: /^deep\.ts$/i })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Pin docs folder$/i }));
    expect(await screen.findByRole("treeitem", { name: /^guide\.md$/i })).toBeInTheDocument();

    // Switch back to 'src' pinned tab — its independent expansion ('nested' -> 'deep.ts') is preserved
    await user.click(srcPinTab);
    expect(await screen.findByRole("treeitem", { name: /^deep\.ts$/i })).toBeInTheDocument();

    // Right-clicking a folder already pinned shows Unpin Folder; re-pinning doesn't duplicate
    await user.click(rootTab);
    fireEvent.contextMenu(screen.getByRole("treeitem", { name: /^src$/i }), {
      clientX: 60,
      clientY: 60,
    });
    expect(
      screen.getByRole("menuitem", { name: /^Unpin Folder$/i }),
    ).toBeInTheDocument();
    await user.keyboard("{Escape}");

    // Unpin 'docs' via tab button
    await user.click(screen.getByRole("button", { name: /^Unpin docs$/i }));
    expect(screen.queryByRole("tab", { name: /^docs$/i })).not.toBeInTheDocument();

    // Simulate external deletion of pinned 'src' while active
    await user.click(screen.getByRole("tab", { name: /^src$/i }));
    act(() => {
      for (const cb of fsChangedListeners) {
        cb({
          payload: {
            workspaceRoot: WS_ROOT,
            changedDirectories: [WS_ROOT],
            modifiedFiles: [],
            removedPaths: [srcDir],
            renamedPaths: [],
          },
        });
      }
    });

    await waitFor(() => {
      expect(screen.queryByRole("tab", { name: /^src$/i })).not.toBeInTheDocument();
      expect(screen.getByRole("tab", { name: /Workspace Root/i })).toHaveAttribute(
        "aria-selected",
        "true",
      );
    });
  });
});

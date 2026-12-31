import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { normalizePathKey } from "@/features/editor/state/editorReducer";
import type { WorkspaceEntry } from "@/services/workspace/workspaceTypes";

export interface ExplorerContextMenuState {
  entry: WorkspaceEntry | null;
  pinnedTabPath?: string | null;
  x: number;
  y: number;
}

interface ExplorerContextMenuProps {
  menu: ExplorerContextMenuState | null;
  pinnedFolders?: readonly string[];
  onNewFile: (parentDir: string) => void;
  onNewFolder: (parentDir: string) => void;
  onOpenPermanent: (entry: WorkspaceEntry) => void;
  onRename: (entry: WorkspaceEntry) => void;
  onDelete: (entry: WorkspaceEntry) => void;
  onCopyPath: (entry: WorkspaceEntry) => void;
  onCopyRelativePath: (entry: WorkspaceEntry) => void;
  onReveal: (entry: WorkspaceEntry) => void;
  onViewFileHistory?: (entry: WorkspaceEntry) => void;
  onPinFolder?: (folderPath: string) => void;
  onUnpinFolder?: (folderPath: string) => void;
  onRefresh: () => void;
  workspaceRoot: string;
  onDismiss: () => void;
}

export function ExplorerContextMenu({
  menu,
  pinnedFolders = [],
  onNewFile,
  onNewFolder,
  onOpenPermanent,
  onRename,
  onDelete,
  onCopyPath,
  onCopyRelativePath,
  onReveal,
  onViewFileHistory,
  onPinFolder,
  onUnpinFolder,
  onRefresh,
  workspaceRoot,
  onDismiss,
}: ExplorerContextMenuProps) {
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [coords, setCoords] = useState<{ left: number; top: number } | null>(null);

  useLayoutEffect(() => {
    if (!menu) {
      setCoords(null);
      return;
    }
    const el = menuRef.current;
    if (!el) {
      setCoords({ left: menu.x, top: menu.y });
      return;
    }
    const rect = el.getBoundingClientRect();
    const maxLeft = Math.max(8, window.innerWidth - rect.width - 8);
    const maxTop = Math.max(8, window.innerHeight - rect.height - 8);
    setCoords({
      left: Math.max(8, Math.min(menu.x, maxLeft)),
      top: Math.max(8, Math.min(menu.y, maxTop)),
    });
  }, [menu]);

  useEffect(() => {
    if (!menu) return;

    const handlePointerDown = (event: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(event.target as Node)) {
        onDismiss();
      }
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onDismiss();
      }
    };

    window.addEventListener("mousedown", handlePointerDown);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("mousedown", handlePointerDown);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [menu, onDismiss]);

  if (!menu) return null;

  if (menu.pinnedTabPath) {
    return (
      <div
        ref={menuRef}
        className="sutra-context-menu"
        style={{ left: coords?.left ?? menu.x, top: coords?.top ?? menu.y }}
        role="menu"
        aria-label="Pinned folder actions"
      >
        {onUnpinFolder ? (
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onUnpinFolder(menu.pinnedTabPath!);
              onDismiss();
            }}
          >
            Unpin Folder
          </button>
        ) : null}
      </div>
    );
  }

  const entry = menu.entry;
  const isEntryPinned =
    entry &&
    entry.isDir &&
    pinnedFolders.some(
      (pin) => normalizePathKey(pin) === normalizePathKey(entry.path),
    );
  const targetParentDir = entry
    ? entry.isDir
      ? entry.path
      : entry.parentPath
    : workspaceRoot;

  return (
    <div
      ref={menuRef}
      className="sutra-context-menu"
      style={{ left: coords?.left ?? menu.x, top: coords?.top ?? menu.y }}
      role="menu"
      aria-label="Explorer actions"
    >
      {entry && entry.isDir && (onPinFolder || onUnpinFolder) ? (
        <>
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              if (isEntryPinned) {
                onUnpinFolder?.(entry.path);
              } else {
                onPinFolder?.(entry.path);
              }
              onDismiss();
            }}
          >
            {isEntryPinned ? "Unpin Folder" : "Pin Folder"}
          </button>
          <div className="sutra-context-menu-divider" />
        </>
      ) : null}

      {entry && !entry.isDir ? (
        <>
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onOpenPermanent(entry);
              onDismiss();
            }}
          >
            Open in Permanent Tab
          </button>
          <div className="sutra-context-menu-divider" />
        </>
      ) : null}

      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        onClick={() => {
          onNewFile(targetParentDir);
          onDismiss();
        }}
      >
        New File
      </button>
      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        onClick={() => {
          onNewFolder(targetParentDir);
          onDismiss();
        }}
      >
        New Folder
      </button>

      {entry ? (
        <>
          <div className="sutra-context-menu-divider" />
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onRename(entry);
              onDismiss();
            }}
          >
            Rename
          </button>
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onDelete(entry);
              onDismiss();
            }}
          >
            Delete to Trash
          </button>
          <div className="sutra-context-menu-divider" />
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onCopyPath(entry);
              onDismiss();
            }}
          >
            Copy Path
          </button>
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onCopyRelativePath(entry);
              onDismiss();
            }}
          >
            Copy Relative Path
          </button>
          <button
            type="button"
            role="menuitem"
            className="sutra-context-menu-item"
            onClick={() => {
              onReveal(entry);
              onDismiss();
            }}
          >
            Reveal in File Manager
          </button>
          {!entry.isDir && onViewFileHistory ? (
            <button
              type="button"
              role="menuitem"
              className="sutra-context-menu-item"
              onClick={() => {
                onViewFileHistory(entry);
                onDismiss();
              }}
            >
              View File History
            </button>
          ) : null}
        </>
      ) : null}

      <div className="sutra-context-menu-divider" />
      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        onClick={() => {
          onRefresh();
          onDismiss();
        }}
      >
        Refresh
      </button>
    </div>
  );
}

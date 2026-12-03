import { useEffect, useRef } from "react";

export interface TabContextMenuState {
  documentId: string;
  x: number;
  y: number;
}

interface EditorContextMenuProps {
  menu: TabContextMenuState | null;
  hasOtherTabs: boolean;
  hasSavedTabs: boolean;
  onCloseTab: (id: string) => void;
  onCloseOthers: (id: string) => void;
  onCloseSaved: () => void;
  onCloseAll: () => void;
  onDismiss: () => void;
}

export function EditorContextMenu({
  menu,
  hasOtherTabs,
  hasSavedTabs,
  onCloseTab,
  onCloseOthers,
  onCloseSaved,
  onCloseAll,
  onDismiss,
}: EditorContextMenuProps) {
  const menuRef = useRef<HTMLDivElement | null>(null);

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

  return (
    <div
      ref={menuRef}
      className="sutra-context-menu"
      style={{ left: menu.x, top: menu.y }}
      role="menu"
      aria-label="Tab actions"
    >
      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        onClick={() => {
          onCloseTab(menu.documentId);
          onDismiss();
        }}
      >
        Close
      </button>
      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        disabled={!hasOtherTabs}
        onClick={() => {
          onCloseOthers(menu.documentId);
          onDismiss();
        }}
      >
        Close Others
      </button>
      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        disabled={!hasSavedTabs}
        onClick={() => {
          onCloseSaved();
          onDismiss();
        }}
      >
        Close Saved
      </button>
      <div className="sutra-context-menu-divider" />
      <button
        type="button"
        role="menuitem"
        className="sutra-context-menu-item"
        onClick={() => {
          onCloseAll();
          onDismiss();
        }}
      >
        Close All
      </button>
    </div>
  );
}

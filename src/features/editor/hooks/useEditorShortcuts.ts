import { useEffect } from "react";

export interface EditorShortcutHandlers {
  onNewFile: () => void;
  onOpenFile: () => void;
  onSave: () => void;
  onSaveAs: () => void;
  onCloseTab: () => void;
  onFind: () => void;
  onReplace: () => void;
  onCycleTab: (direction: 1 | -1) => void;
  onReservedCommandPalette: () => void;
}

/**
 * Registers application-level keyboard shortcuts in capture phase so WebView
 * defaults (Ctrl+N/O/S/W/F/H/P) do not hijack editor commands.
 */
export function useEditorShortcuts(handlers: EditorShortcutHandlers): void {
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();

      if (event.ctrlKey && event.key === "Tab") {
        event.preventDefault();
        event.stopPropagation();
        handlers.onCycleTab(event.shiftKey ? -1 : 1);
        return;
      }

      if (!mod || event.altKey) {
        return;
      }

      if (key === "n" && !event.shiftKey) {
        event.preventDefault();
        handlers.onNewFile();
        return;
      }

      if (key === "o" && !event.shiftKey) {
        event.preventDefault();
        handlers.onOpenFile();
        return;
      }

      if (key === "s" && event.shiftKey) {
        event.preventDefault();
        handlers.onSaveAs();
        return;
      }

      if (key === "s" && !event.shiftKey) {
        event.preventDefault();
        handlers.onSave();
        return;
      }

      if (key === "w" && !event.shiftKey) {
        event.preventDefault();
        handlers.onCloseTab();
        return;
      }

      if (key === "f" && !event.shiftKey) {
        event.preventDefault();
        handlers.onFind();
        return;
      }

      if (key === "h" && !event.shiftKey) {
        event.preventDefault();
        handlers.onReplace();
        return;
      }

      if (key === "p" && event.shiftKey) {
        event.preventDefault();
        handlers.onReservedCommandPalette();
      }
    };

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    return () => {
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
    };
  }, [handlers]);
}

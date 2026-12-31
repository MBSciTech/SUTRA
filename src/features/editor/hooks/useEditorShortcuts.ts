import { useEffect } from "react";

export interface EditorShortcutHandlers {
  onNewFile: () => void;
  onOpenFile: () => void;
  onSave: () => void;
  onSaveAs: () => void;
  onSaveAll?: () => void;
  onCloseTab: () => void;
  onReopenClosedTab?: () => void;
  onFind: () => void;
  onReplace: () => void;
  onCycleTab: (direction: 1 | -1) => void;
  onSelectTabIndex?: (zeroBasedIndex: number) => void;
  onToggleSidebar: () => void;
  onToggleTerminal?: () => void;
  onNewTerminal?: () => void;
  onToggleDebug?: () => void;
  onToggleAgent?: () => void;
  onQuickOpen?: () => void;
  onCommandPalette?: () => void;
  onGoToLine?: () => void;
  onOpenWorkspaceSearch?: () => void;
  onOpenExplorer?: () => void;
  onOpenSourceControl?: () => void;
  onOpenExtensions?: () => void;
  onOpenProblems?: () => void;
  onOpenSettings?: () => void;
  onToggleWordWrap?: () => void;
  onZoomIn?: () => void;
  onZoomOut?: () => void;
  onZoomReset?: () => void;
  onDebugContinueOrStart?: () => void;
  onDebugStop?: () => void;
  onDebugStepOver?: () => void;
  onDebugStepIn?: () => void;
  onDebugStepOut?: () => void;
}

/**
 * Registers application-level VS Code-compatible keyboard shortcuts in capture
 * phase so WebView defaults do not hijack editor or workbench actions.
 */
export function useEditorShortcuts(handlers: EditorShortcutHandlers): void {
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      const mod = event.ctrlKey || event.metaKey;
      const key = event.key.toLowerCase();

      // F-keys (VS Code F1 Command Palette & F5/F10/F11 Debug transport)
      if (!mod && !event.altKey) {
        if (event.key === "F1") {
          event.preventDefault();
          event.stopPropagation();
          handlers.onCommandPalette?.();
          return;
        }
        if (event.key === "F5") {
          event.preventDefault();
          if (event.shiftKey) {
            handlers.onDebugStop?.();
          } else {
            handlers.onDebugContinueOrStart?.();
          }
          return;
        }
        if (event.key === "F10" && !event.shiftKey) {
          event.preventDefault();
          handlers.onDebugStepOver?.();
          return;
        }
        if (event.key === "F11") {
          event.preventDefault();
          if (event.shiftKey) {
            handlers.onDebugStepOut?.();
          } else {
            handlers.onDebugStepIn?.();
          }
          return;
        }
      }

      // Alt+Z: Toggle Word Wrap
      if (event.altKey && !mod && !event.shiftKey && key === "z") {
        event.preventDefault();
        handlers.onToggleWordWrap?.();
        return;
      }

      if (event.ctrlKey && event.key === "Tab") {
        event.preventDefault();
        event.stopPropagation();
        handlers.onCycleTab(event.shiftKey ? -1 : 1);
        return;
      }

      if (!mod || event.altKey) {
        return;
      }

      // Ctrl+1..Ctrl+9: Jump directly to Nth open tab
      if (!event.shiftKey && /^[1-9]$/.test(event.key)) {
        event.preventDefault();
        handlers.onSelectTabIndex?.(Number(event.key) - 1);
        return;
      }

      // Ctrl+= / Ctrl++ / Ctrl+- / Ctrl+0: Editor Zoom
      if ((event.key === "=" || event.key === "+") && !event.shiftKey) {
        event.preventDefault();
        handlers.onZoomIn?.();
        return;
      }
      if (event.key === "-" && !event.shiftKey) {
        event.preventDefault();
        handlers.onZoomOut?.();
        return;
      }
      if (event.key === "0" && !event.shiftKey) {
        event.preventDefault();
        handlers.onZoomReset?.();
        return;
      }

      // Ctrl+,: Settings
      if (event.key === "," && !event.shiftKey) {
        event.preventDefault();
        handlers.onOpenSettings?.();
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

      if (key === "t" && event.shiftKey) {
        event.preventDefault();
        handlers.onReopenClosedTab?.();
        return;
      }

      if (key === "f" && event.shiftKey) {
        event.preventDefault();
        handlers.onOpenWorkspaceSearch?.();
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

      if (key === "g" && !event.shiftKey) {
        event.preventDefault();
        handlers.onGoToLine?.();
        return;
      }

      if (key === "g" && event.shiftKey) {
        event.preventDefault();
        handlers.onOpenSourceControl?.();
        return;
      }

      if (key === "e" && event.shiftKey) {
        event.preventDefault();
        handlers.onOpenExplorer?.();
        return;
      }

      if (key === "x" && event.shiftKey) {
        event.preventDefault();
        handlers.onOpenExtensions?.();
        return;
      }

      if (key === "m" && event.shiftKey) {
        event.preventDefault();
        handlers.onOpenProblems?.();
        return;
      }

      if (key === "b" && !event.shiftKey) {
        event.preventDefault();
        handlers.onToggleSidebar();
        return;
      }

      if (key === "`" && event.shiftKey) {
        event.preventDefault();
        handlers.onNewTerminal?.();
        return;
      }

      if (key === "`" && !event.shiftKey) {
        event.preventDefault();
        handlers.onToggleTerminal?.();
        return;
      }

      if (key === "a" && event.shiftKey) {
        event.preventDefault();
        handlers.onToggleAgent?.();
        return;
      }

      if (key === "d" && event.shiftKey) {
        event.preventDefault();
        handlers.onToggleDebug?.();
        return;
      }

      if (key === "p" && event.shiftKey) {
        event.preventDefault();
        handlers.onCommandPalette?.();
        return;
      }

      if (key === "p" && !event.shiftKey) {
        event.preventDefault();
        handlers.onQuickOpen?.();
      }
    };

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    return () => {
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
    };
  }, [handlers]);
}

import { FitAddon } from "@xterm/addon-fit";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { Terminal, type ITheme } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef } from "react";
import type { TerminalViewportHandle } from "@/features/terminal/useTerminalSessions";
import type { SutraTheme } from "@/services/settings/themeService";

interface TerminalViewportProps {
  sessionId: string;
  isActive: boolean;
  theme: SutraTheme;
  onInput: (sessionId: string, data: string) => void;
  onResize: (sessionId: string, cols: number, rows: number) => void;
  registerViewport: (
    sessionId: string,
    handle: TerminalViewportHandle | null,
  ) => void;
}

export function getSutraTerminalTheme(theme: SutraTheme): ITheme {
  if (theme === "light") {
    return {
      background: "#ffffff",
      foreground: "#1a1e26",
      cursor: "#4f46e5",
      cursorAccent: "#ffffff",
      selectionBackground: "rgba(79, 70, 229, 0.2)",
      black: "#1a1e26",
      red: "#be123c",
      green: "#15803d",
      yellow: "#b45309",
      blue: "#1d4ed8",
      magenta: "#6d28d9",
      cyan: "#0f766e",
      white: "#f4f4f1",
      brightBlack: "#6b7280",
      brightRed: "#dc2626",
      brightGreen: "#16a34a",
      brightYellow: "#d97706",
      brightBlue: "#2563eb",
      brightMagenta: "#7c3aed",
      brightCyan: "#0d9488",
      brightWhite: "#111827",
    };
  }

  return {
    background: "#151920",
    foreground: "#e5e9f0",
    cursor: "#e09f5a",
    cursorAccent: "#151920",
    selectionBackground: "rgba(129, 140, 248, 0.28)",
    black: "#1c212b",
    red: "#f2747d",
    green: "#4cc38a",
    yellow: "#e09f5a",
    blue: "#818cf8",
    magenta: "#c4b5fd",
    cyan: "#5eead4",
    white: "#e5e9f0",
    brightBlack: "#667082",
    brightRed: "#fda4af",
    brightGreen: "#6ee7b7",
    brightYellow: "#fbbf24",
    brightBlue: "#93c5fd",
    brightMagenta: "#a5b4fc",
    brightCyan: "#7dd3fc",
    brightWhite: "#ffffff",
  };
}

export function TerminalViewport({
  sessionId,
  isActive,
  theme,
  onInput,
  onResize,
  registerViewport,
}: TerminalViewportProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const pasteInFlightRef = useRef(false);
  const suppressNativePasteUntilRef = useRef(0);

  const onInputRef = useRef(onInput);
  onInputRef.current = onInput;
  const onResizeRef = useRef(onResize);
  onResizeRef.current = onResize;

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const term = new Terminal({
      fontFamily:
        "'JetBrains Mono', 'IBM Plex Mono', 'Cascadia Code', ui-monospace, SFMono-Regular, Menlo, Consolas, monospace",
      fontSize: 12.5,
      lineHeight: 1.38,
      cursorBlink: true,
      scrollback: 5000,
      allowProposedApi: false,
      theme: getSutraTerminalTheme(theme),
    });

    const fitAddon = new FitAddon();
    const webLinksAddon = new WebLinksAddon((event, uri) => {
      event.preventDefault();
      try {
        const parsed = new URL(uri);
        if (parsed.protocol === "http:" || parsed.protocol === "https:") {
          window.open(parsed.toString(), "_blank", "noopener,noreferrer");
        }
      } catch {
        // Ignore malformed links
      }
    });

    term.loadAddon(fitAddon);
    term.loadAddon(webLinksAddon);
    term.open(container);

    const pasteTextOnce = (text: string) => {
      if (!text) return;
      suppressNativePasteUntilRef.current = performance.now() + 180;
      term.paste(text);
    };

    const pasteFromClipboard = () => {
      if (pasteInFlightRef.current) return;
      pasteInFlightRef.current = true;
      suppressNativePasteUntilRef.current = performance.now() + 250;
      void navigator.clipboard
        .readText()
        .then((text) => {
          if (text) {
            pasteTextOnce(text);
          }
        })
        .catch(() => {})
        .finally(() => {
          pasteInFlightRef.current = false;
        });
    };

    // Intercept native DOM paste events in capture phase so xterm's dual textarea+element
    // listeners cannot double-fire or mutate the hidden textarea.
    const handleNativePaste = (ev: ClipboardEvent) => {
      ev.preventDefault();
      ev.stopPropagation();
      if (performance.now() < suppressNativePasteUntilRef.current) {
        return;
      }
      const text = ev.clipboardData?.getData("text/plain") ?? "";
      pasteTextOnce(text);
    };
    container.addEventListener("paste", handleNativePaste, { capture: true });

    // Handle copy/paste and allow workbench-level shortcuts (`Ctrl+\`` / `Ctrl+B`) to bubble.
    term.attachCustomKeyEventHandler((ev) => {
      const mod = ev.ctrlKey || ev.metaKey;
      const lowerKey = ev.key.toLowerCase();
      const isPasteShortcut =
        (mod && !ev.altKey && lowerKey === "v") ||
        (!ev.ctrlKey && !ev.altKey && !ev.metaKey && ev.shiftKey && ev.key === "Insert");

      if (isPasteShortcut) {
        ev.preventDefault();
        ev.stopPropagation();
        if (ev.type === "keydown" && !ev.repeat) {
          pasteFromClipboard();
        }
        return false;
      }

      if (ev.type !== "keydown") return true;

      if (mod && ev.key === "`") {
        return false;
      }
      if (mod && !ev.shiftKey && lowerKey === "b") {
        return false;
      }
      if (mod && ev.shiftKey && lowerKey === "c") {
        ev.preventDefault();
        ev.stopPropagation();
        const selection = term.getSelection();
        if (selection) {
          void navigator.clipboard.writeText(selection).catch(() => {});
        }
        return false;
      }
      if (
        mod &&
        !ev.shiftKey &&
        lowerKey === "c" &&
        term.hasSelection()
      ) {
        ev.preventDefault();
        ev.stopPropagation();
        const selection = term.getSelection();
        if (selection) {
          void navigator.clipboard.writeText(selection).catch(() => {});
          term.clearSelection();
        }
        return false;
      }
      return true;
    });

    const dataDisposable = term.onData((data) => {
      onInputRef.current(sessionId, data);
    });

    const resizeDisposable = term.onResize(({ cols, rows }) => {
      onResizeRef.current(sessionId, cols, rows);
    });

    terminalRef.current = term;
    fitAddonRef.current = fitAddon;

    const handle: TerminalViewportHandle = {
      write: (data: string) => term.write(data),
      clear: () => term.clear(),
      focus: () => term.focus(),
      getDimensions: () => ({ cols: term.cols, rows: term.rows }),
    };
    registerViewport(sessionId, handle);

    const safeFit = () => {
      if (
        container.offsetWidth > 0 &&
        container.offsetHeight > 0 &&
        fitAddonRef.current
      ) {
        try {
          fitAddonRef.current.fit();
        } catch {
          // Skip fit during transient zero-size layout passes
        }
      }
    };

    const rafId = window.requestAnimationFrame(safeFit);
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      observer = new ResizeObserver(() => {
        safeFit();
      });
      observer.observe(container);
    }

    return () => {
      window.cancelAnimationFrame(rafId);
      observer?.disconnect();
      container.removeEventListener("paste", handleNativePaste, {
        capture: true,
      });
      registerViewport(sessionId, null);
      dataDisposable.dispose();
      resizeDisposable.dispose();
      term.dispose();
      terminalRef.current = null;
      fitAddonRef.current = null;
    };
    // `theme` updates via dedicated effect below without recreating the terminal instance.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sessionId, registerViewport]);

  useEffect(() => {
    if (terminalRef.current) {
      terminalRef.current.options.theme = getSutraTerminalTheme(theme);
    }
  }, [theme]);

  useEffect(() => {
    if (!isActive) return;
    const container = containerRef.current;
    const fitAddon = fitAddonRef.current;
    const term = terminalRef.current;
    if (!container || !fitAddon || !term) return;

    const raf = window.requestAnimationFrame(() => {
      if (container.offsetWidth > 0 && container.offsetHeight > 0) {
        try {
          fitAddon.fit();
        } catch {
          // Ignore transient resize errors
        }
      }
      term.focus();
    });
    return () => window.cancelAnimationFrame(raf);
  }, [isActive]);

  return (
    <div
      className="sutra-terminal-viewport"
      style={{ display: isActive ? "block" : "none" }}
      data-testid={`terminal-viewport-${sessionId}`}
      onContextMenu={(e) => {
        const term = terminalRef.current;
        if (!term) return;
        e.preventDefault();
        e.stopPropagation();
        if (term.hasSelection()) {
          void navigator.clipboard.writeText(term.getSelection()).catch(() => {});
          term.clearSelection();
        } else if (!pasteInFlightRef.current) {
          pasteInFlightRef.current = true;
          suppressNativePasteUntilRef.current = performance.now() + 250;
          void navigator.clipboard
            .readText()
            .then((text) => {
              if (text) {
                suppressNativePasteUntilRef.current = performance.now() + 180;
                term.paste(text);
              }
            })
            .catch(() => {})
            .finally(() => {
              pasteInFlightRef.current = false;
            });
        }
      }}
    >
      <div ref={containerRef} className="sutra-terminal-xterm-host" />
    </div>
  );
}

import { Command, FileText, Hash, Search, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { searchWorkspaceFiles } from "@/services/workspace/workspaceService";
import type { WorkspaceFileMatch } from "@/services/workspace/workspaceTypes";

export type QuickPaletteMode = "commands" | "files" | "line";

export interface QuickPaletteCommand {
  id: string;
  label: string;
  category?: string;
  shortcut?: string;
  run: () => void;
}

interface QuickPaletteModalProps {
  mode: QuickPaletteMode | null;
  workspaceRoot: string | null;
  openDocuments: ReadonlyArray<{
    id: string;
    name: string;
    path: string | null;
  }>;
  activeLineCount: number;
  commands: readonly QuickPaletteCommand[];
  onClose: () => void;
  onOpenFile: (filePath: string) => void;
  onSelectOpenDoc: (docId: string) => void;
  onJumpToLine: (line: number, column: number) => void;
}

export function QuickPaletteModal({
  mode,
  workspaceRoot,
  openDocuments,
  activeLineCount,
  commands,
  onClose,
  onOpenFile,
  onSelectOpenDoc,
  onJumpToLine,
}: QuickPaletteModalProps) {
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [workspaceMatches, setWorkspaceMatches] = useState<WorkspaceFileMatch[]>(
    [],
  );
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!mode) {
      setQuery("");
      setSelectedIndex(0);
      return;
    }
    if (mode === "commands") setQuery(">");
    else if (mode === "line") setQuery(":");
    else setQuery("");
    setSelectedIndex(0);
    window.setTimeout(() => {
      const el = inputRef.current;
      if (el) {
        el.focus();
        el.setSelectionRange(el.value.length, el.value.length);
      }
    }, 10);
  }, [mode]);

  const effectiveMode: QuickPaletteMode = query.startsWith(">")
    ? "commands"
    : query.startsWith(":")
      ? "line"
      : "files";

  const strippedQuery =
    effectiveMode === "commands" || effectiveMode === "line"
      ? query.slice(1).trim()
      : query.trim();

  // Live workspace file search when in files mode
  useEffect(() => {
    if (!mode || effectiveMode !== "files" || !workspaceRoot) {
      setWorkspaceMatches([]);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void searchWorkspaceFiles(workspaceRoot, strippedQuery, 60)
        .then((res) => {
          if (!cancelled && Array.isArray(res)) {
            setWorkspaceMatches(res);
          }
        })
        .catch(() => {
          if (!cancelled) setWorkspaceMatches([]);
        });
    }, 60);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [mode, effectiveMode, workspaceRoot, strippedQuery]);

  const filteredCommands = useMemo(() => {
    if (effectiveMode !== "commands") return [];
    const q = strippedQuery.toLowerCase();
    if (!q) return commands;
    return commands.filter(
      (c) =>
        c.label.toLowerCase().includes(q) ||
        (c.category?.toLowerCase().includes(q) ?? false) ||
        c.id.toLowerCase().includes(q),
    );
  }, [commands, effectiveMode, strippedQuery]);

  type FileItem =
    | { kind: "open-doc"; id: string; label: string; detail: string }
    | { kind: "ws-file"; path: string; label: string; detail: string };

  const filteredFiles = useMemo<FileItem[]>(() => {
    if (effectiveMode !== "files") return [];
    const q = strippedQuery.toLowerCase();
    const seenPaths = new Set<string>();
    const items: FileItem[] = [];

    for (const doc of openDocuments) {
      const label = doc.name;
      const detail = doc.path ?? "Open Tab";
      if (
        !q ||
        label.toLowerCase().includes(q) ||
        detail.toLowerCase().includes(q)
      ) {
        if (doc.path) {
          seenPaths.add(doc.path.replace(/\\/g, "/").toLowerCase());
        }
        items.push({ kind: "open-doc", id: doc.id, label, detail });
      }
    }

    for (const wf of workspaceMatches) {
      const key = wf.path.replace(/\\/g, "/").toLowerCase();
      if (seenPaths.has(key)) continue;
      items.push({
        kind: "ws-file",
        path: wf.path,
        label: wf.name,
        detail: wf.relativePath,
      });
    }
    return items.slice(0, 50);
  }, [effectiveMode, openDocuments, strippedQuery, workspaceMatches]);

  const parsedLineTarget = useMemo(() => {
    if (effectiveMode !== "line") return null;
    const match = strippedQuery.match(/^(\d+)(?::(\d+))?$/);
    if (!match) return null;
    const line = Math.max(1, Math.min(Number(match[1]), Math.max(1, activeLineCount)));
    const column = match[2] ? Math.max(1, Number(match[2])) : 1;
    return { line, column };
  }, [activeLineCount, effectiveMode, strippedQuery]);

  const listLength =
    effectiveMode === "commands"
      ? filteredCommands.length
      : effectiveMode === "files"
        ? filteredFiles.length
        : 1;

  useEffect(() => {
    setSelectedIndex((prev) =>
      listLength === 0 ? 0 : Math.min(prev, listLength - 1),
    );
  }, [listLength]);

  if (!mode) {
    return null;
  }

  const executeSelection = (idx = selectedIndex) => {
    if (effectiveMode === "commands") {
      const cmd = filteredCommands[idx];
      if (!cmd) return;
      onClose();
      cmd.run();
      return;
    }
    if (effectiveMode === "files") {
      const item = filteredFiles[idx];
      if (!item) return;
      onClose();
      if (item.kind === "open-doc") {
        onSelectOpenDoc(item.id);
      } else {
        onOpenFile(item.path);
      }
      return;
    }
    if (effectiveMode === "line" && parsedLineTarget) {
      onClose();
      onJumpToLine(parsedLineTarget.line, parsedLineTarget.column);
    }
  };

  return (
    <div
      className="sutra-palette-backdrop"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="sutra-palette"
        role="dialog"
        aria-modal="true"
        aria-label="SUTRA Quick Palette"
      >
        <div className="sutra-palette-input-row">
          {effectiveMode === "commands" ? (
            <Command size={14} strokeWidth={1.85} className="sutra-palette-icon" />
          ) : effectiveMode === "line" ? (
            <Hash size={14} strokeWidth={1.85} className="sutra-palette-icon" />
          ) : (
            <Search size={14} strokeWidth={1.85} className="sutra-palette-icon" />
          )}
          <input
            ref={inputRef}
            type="text"
            className="sutra-palette-input"
            aria-label="Quick Palette input"
            placeholder="Type a file name, '>' for commands, or ':line' to jump..."
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSelectedIndex(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Escape") {
                e.preventDefault();
                onClose();
              } else if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelectedIndex((i) =>
                  listLength === 0 ? 0 : (i + 1) % listLength,
                );
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelectedIndex((i) =>
                  listLength === 0 ? 0 : (i - 1 + listLength) % listLength,
                );
              } else if (e.key === "Enter") {
                e.preventDefault();
                executeSelection();
              }
            }}
          />
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            aria-label="Close Quick Palette"
          >
            <X size={13} strokeWidth={1.8} />
          </button>
        </div>

        <div className="sutra-palette-results" role="listbox">
          {effectiveMode === "commands" ? (
            filteredCommands.length === 0 ? (
              <div className="sutra-palette-empty">No matching commands.</div>
            ) : (
              filteredCommands.map((cmd, idx) => (
                <button
                  key={cmd.id}
                  type="button"
                  role="option"
                  aria-selected={idx === selectedIndex}
                  className={`sutra-palette-item ${
                    idx === selectedIndex ? "is-selected" : ""
                  }`}
                  onMouseEnter={() => setSelectedIndex(idx)}
                  onClick={() => executeSelection(idx)}
                >
                  <span className="sutra-palette-item-main">
                    {cmd.category ? (
                      <span className="sutra-palette-cat">{cmd.category}: </span>
                    ) : null}
                    <span>{cmd.label}</span>
                  </span>
                  {cmd.shortcut ? <kbd>{cmd.shortcut}</kbd> : null}
                </button>
              ))
            )
          ) : effectiveMode === "files" ? (
            filteredFiles.length === 0 ? (
              <div className="sutra-palette-empty">
                {workspaceRoot
                  ? "No matching workspace files."
                  : "Open a workspace folder or type '>' for commands."}
              </div>
            ) : (
              filteredFiles.map((item, idx) => (
                <button
                  key={item.kind === "open-doc" ? item.id : item.path}
                  type="button"
                  role="option"
                  aria-selected={idx === selectedIndex}
                  className={`sutra-palette-item ${
                    idx === selectedIndex ? "is-selected" : ""
                  }`}
                  onMouseEnter={() => setSelectedIndex(idx)}
                  onClick={() => executeSelection(idx)}
                >
                  <span className="sutra-palette-item-main">
                    <FileText size={13} strokeWidth={1.75} />
                    <span>{item.label}</span>
                    <span className="sutra-palette-detail is-mono">
                      {item.detail}
                    </span>
                  </span>
                  {item.kind === "open-doc" ? (
                    <span className="sutra-dock-badge">Open</span>
                  ) : null}
                </button>
              ))
            )
          ) : (
            <div className="sutra-palette-line-hint">
              {parsedLineTarget
                ? `Press Enter to jump to line ${parsedLineTarget.line}, column ${parsedLineTarget.column} (1–${Math.max(1, activeLineCount)})`
                : `Enter a line number between 1 and ${Math.max(1, activeLineCount)} (e.g. 42 or 42:10).`}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

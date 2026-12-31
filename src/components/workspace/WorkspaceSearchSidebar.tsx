import {
  CaseSensitive,
  ChevronDown,
  ChevronRight,
  ReplaceAll,
  Search,
  WholeWord,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  replaceWorkspaceInFiles,
  searchWorkspaceText,
} from "@/services/workspace/workspaceService";
import type {
  WorkspaceSearchMatch,
  WorkspaceTextSearchResponse,
} from "@/services/workspace/workspaceTypes";

interface WorkspaceSearchSidebarProps {
  workspaceRoot: string | null;
  onJumpToLocation: (filePath: string, line: number, column: number) => void;
  onReloadModifiedFile?: (filePath: string) => void;
  onNotify?: (tone: "info" | "error", message: string) => void;
}

export function WorkspaceSearchSidebar({
  workspaceRoot,
  onJumpToLocation,
  onReloadModifiedFile,
  onNotify,
}: WorkspaceSearchSidebarProps) {
  const [query, setQuery] = useState("");
  const [replaceText, setReplaceText] = useState("");
  const [showReplace, setShowReplace] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [includeFilter, setIncludeFilter] = useState("");
  const [isSearching, setIsSearching] = useState(false);
  const [response, setResponse] = useState<WorkspaceTextSearchResponse | null>(
    null,
  );
  const [collapsedFiles, setCollapsedFiles] = useState<Set<string>>(
    () => new Set(),
  );
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    window.setTimeout(() => inputRef.current?.focus(), 20);
  }, []);

  const runSearch = async () => {
    if (!workspaceRoot || !query.trim()) {
      setResponse(null);
      return;
    }
    setIsSearching(true);
    try {
      const res = await searchWorkspaceText({
        workspaceRoot,
        query,
        caseSensitive,
        wholeWord,
        includeFilter: includeFilter.trim() || null,
        limit: 300,
      });
      setResponse(res);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Workspace search failed.",
      );
    } finally {
      setIsSearching(false);
    }
  };

  useEffect(() => {
    if (!workspaceRoot || !query.trim()) {
      setResponse(null);
      return;
    }
    const timer = window.setTimeout(() => {
      void runSearch();
    }, 180);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workspaceRoot, query, caseSensitive, wholeWord, includeFilter]);

  const grouped = useMemo(() => {
    const map = new Map<
      string,
      { path: string; relativePath: string; items: WorkspaceSearchMatch[] }
    >();
    for (const m of response?.matches ?? []) {
      const existing = map.get(m.path);
      if (existing) {
        existing.items.push(m);
      } else {
        map.set(m.path, {
          path: m.path,
          relativePath: m.relativePath,
          items: [m],
        });
      }
    }
    return Array.from(map.values());
  }, [response]);

  const handleReplaceAll = async () => {
    if (!workspaceRoot || !query || grouped.length === 0) return;
    const filePaths = grouped.map((g) => g.path);
    try {
      const res = await replaceWorkspaceInFiles({
        workspaceRoot,
        query,
        replacement: replaceText,
        caseSensitive,
        wholeWord,
        filePaths,
      });
      onNotify?.(
        "info",
        `Replaced ${res.replacements} occurrence(s) across ${res.filesModified} file(s).`,
      );
      for (const fp of filePaths) {
        onReloadModifiedFile?.(fp);
      }
      await runSearch();
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Workspace replace failed.",
      );
    }
  };

  const toggleGroup = (path: string) => {
    setCollapsedFiles((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  return (
    <div className="sutra-search-sidebar" aria-label="Workspace Search Sidebar">
      <div className="sutra-sidebar-header">
        <div className="sutra-sidebar-title-wrap">
          <span className="sutra-sidebar-kicker">Search</span>
          {response ? (
            <span className="sutra-dock-badge">{response.totalMatches}</span>
          ) : null}
        </div>
        <button
          type="button"
          className={`sutra-icon-btn sutra-icon-btn--compact ${
            showReplace ? "is-active" : ""
          }`}
          onClick={() => setShowReplace((v) => !v)}
          title="Toggle Replace"
          aria-label="Toggle Replace"
        >
          <ReplaceAll size={13} strokeWidth={1.75} />
        </button>
      </div>

      {!workspaceRoot ? (
        <div className="sutra-sidebar-empty">
          <p>Open a workspace folder to search across files.</p>
        </div>
      ) : (
        <>
          <div className="sutra-search-controls">
            <div className="sutra-search-input-row">
              <Search size={12} strokeWidth={1.8} />
              <input
                ref={inputRef}
                type="text"
                className="sutra-lsp-path-input"
                placeholder="Search in files..."
                aria-label="Search in workspace files"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    void runSearch();
                  }
                }}
              />
              <button
                type="button"
                className={`sutra-icon-btn sutra-icon-btn--compact ${
                  caseSensitive ? "is-active" : ""
                }`}
                onClick={() => setCaseSensitive((v) => !v)}
                title="Match Case"
                aria-label="Match Case"
                aria-pressed={caseSensitive}
              >
                <CaseSensitive size={13} strokeWidth={1.8} />
              </button>
              <button
                type="button"
                className={`sutra-icon-btn sutra-icon-btn--compact ${
                  wholeWord ? "is-active" : ""
                }`}
                onClick={() => setWholeWord((v) => !v)}
                title="Match Whole Word"
                aria-label="Match Whole Word"
                aria-pressed={wholeWord}
              >
                <WholeWord size={13} strokeWidth={1.8} />
              </button>
            </div>

            {showReplace ? (
              <div className="sutra-search-input-row">
                <input
                  type="text"
                  className="sutra-lsp-path-input"
                  placeholder="Replace with..."
                  aria-label="Replace in workspace files"
                  value={replaceText}
                  onChange={(e) => setReplaceText(e.target.value)}
                />
                <button
                  type="button"
                  className="sutra-btn sutra-btn--secondary sutra-btn--xs"
                  disabled={!query || grouped.length === 0}
                  onClick={() => {
                    void handleReplaceAll();
                  }}
                >
                  Replace All
                </button>
              </div>
            ) : null}

            <input
              type="text"
              className="sutra-lsp-path-input is-mono"
              placeholder="Filter path (e.g. src/ or .ts)..."
              aria-label="Filter files to include"
              value={includeFilter}
              onChange={(e) => setIncludeFilter(e.target.value)}
            />

            {response ? (
              <div className="sutra-search-summary">
                {isSearching
                  ? "Searching..."
                  : `${response.totalMatches} result(s) in ${response.fileCount} file(s)${
                      response.truncated ? " (truncated)" : ""
                    }`}
              </div>
            ) : null}
          </div>

          <div className="sutra-search-results" role="list">
            {grouped.map((group) => {
              const collapsed = collapsedFiles.has(group.path);
              return (
                <div key={group.path} className="sutra-search-file-group">
                  <button
                    type="button"
                    className="sutra-search-file-head"
                    onClick={() => toggleGroup(group.path)}
                  >
                    {collapsed ? (
                      <ChevronRight size={12} />
                    ) : (
                      <ChevronDown size={12} />
                    )}
                    <span className="sutra-search-file-path is-mono">
                      {group.relativePath}
                    </span>
                    <span className="sutra-dock-badge">{group.items.length}</span>
                  </button>
                  {!collapsed ? (
                    <div className="sutra-search-file-matches">
                      {group.items.map((m, i) => (
                        <button
                          key={`${m.line}-${m.column}-${i}`}
                          type="button"
                          className="sutra-search-match-row"
                          onClick={() =>
                            onJumpToLocation(m.path, m.line, m.column)
                          }
                        >
                          <span className="sutra-search-line-num is-mono">
                            {m.line}:{m.column}
                          </span>
                          <span className="sutra-search-line-text is-mono">
                            {m.lineText.trim()}
                          </span>
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        </>
      )}
    </div>
  );
}

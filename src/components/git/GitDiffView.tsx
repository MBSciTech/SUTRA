import {
  ArrowLeftRight,
  ChevronDown,
  ChevronUp,
  Columns2,
  Minus,
  Plus,
  Rows2,
  X,
} from "lucide-react";
import { useMemo, useRef, useState } from "react";
import {
  CodeMirrorPane,
  type CodeMirrorPaneHandle,
  type HighlightedLineSpec,
} from "@/components/editor/CodeMirrorPane";
import { detectLanguage } from "@/features/editor/languages/languageRegistry";
import type {
  GitDiffMode,
  GitDiffScope,
  GitFileDiffPayload,
} from "@/services/git/gitTypes";
import type { SutraTheme } from "@/services/settings/themeService";

interface GitDiffViewProps {
  diff: GitFileDiffPayload;
  mode: GitDiffMode;
  theme: SutraTheme;
  onChangeMode: (mode: GitDiffMode) => void;
  onChangeScope: (scope: GitDiffScope) => void;
  onApplyHunk: (patch: string, reverse: boolean) => void;
  onBackToHistory?: () => void;
  onClose: () => void;
}

export function GitDiffView({
  diff,
  mode,
  theme,
  onChangeMode,
  onChangeScope,
  onApplyHunk,
  onBackToHistory,
  onClose,
}: GitDiffViewProps) {
  const [activeHunkIndex, setActiveHunkIndex] = useState(0);
  const leftPaneRef = useRef<CodeMirrorPaneHandle | null>(null);
  const rightPaneRef = useRef<CodeMirrorPaneHandle | null>(null);
  const syncingScrollRef = useRef(false);

  const languageId = useMemo(
    () => detectLanguage(diff.filePath).id,
    [diff.filePath],
  );

  const { leftHighlights, rightHighlights } = useMemo(() => {
    const left: HighlightedLineSpec[] = [];
    const right: HighlightedLineSpec[] = [];
    for (const hunk of diff.hunks) {
      for (const line of hunk.lines) {
        if (line.kind === "del" && line.oldLine !== null) {
          left.push({ line: line.oldLine, tone: "del" });
        } else if (line.kind === "add" && line.newLine !== null) {
          right.push({ line: line.newLine, tone: "add" });
        }
      }
    }
    return { leftHighlights: left, rightHighlights: right };
  }, [diff.hunks]);

  const navigateHunk = (direction: -1 | 1) => {
    if (diff.hunks.length === 0) return;
    const nextIdx =
      (activeHunkIndex + direction + diff.hunks.length) % diff.hunks.length;
    setActiveHunkIndex(nextIdx);
    const hunk = diff.hunks[nextIdx];
    if (hunk) {
      leftPaneRef.current?.scrollToLine(Math.max(1, hunk.oldStart));
      rightPaneRef.current?.scrollToLine(Math.max(1, hunk.newStart));
      const inlineCard = document.getElementById(
        `sutra-diff-hunk-${hunk.id}`,
      );
      inlineCard?.scrollIntoView({ block: "center", behavior: "smooth" });
    }
  };

  const syncFromLeft = (top: number, left: number) => {
    if (syncingScrollRef.current) return;
    syncingScrollRef.current = true;
    rightPaneRef.current?.scrollTo(top, left);
    window.requestAnimationFrame(() => {
      syncingScrollRef.current = false;
    });
  };

  const syncFromRight = (top: number, left: number) => {
    if (syncingScrollRef.current) return;
    syncingScrollRef.current = true;
    leftPaneRef.current?.scrollTo(top, left);
    window.requestAnimationFrame(() => {
      syncingScrollRef.current = false;
    });
  };

  const isStagedScope = diff.scope === "staged";

  return (
    <section className="sutra-git-surface" aria-label="Git Diff Viewer">
      <div className="sutra-git-surface-header">
        <div className="sutra-git-surface-title">
          <ArrowLeftRight size={15} strokeWidth={1.75} />
          <span className="sutra-git-surface-path">{diff.filePath}</span>
          {diff.isNew ? (
            <span className="sutra-git-pill is-add">New</span>
          ) : null}
          {diff.isDeleted ? (
            <span className="sutra-git-pill is-del">Deleted</span>
          ) : null}
        </div>

        <div className="sutra-git-surface-actions">
          {diff.scope !== "commit" ? (
            <select
              className="sutra-output-select"
              aria-label="Diff comparison scope"
              value={diff.scope}
              onChange={(e) => onChangeScope(e.target.value as GitDiffScope)}
            >
              <option value="working">Working Tree vs Index</option>
              <option value="staged">Index vs HEAD</option>
              <option value="head">Working Tree vs HEAD</option>
            </select>
          ) : (
            <>
              <span className="sutra-git-pill">Commit Diff</span>
              {onBackToHistory ? (
                <button
                  type="button"
                  className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                  onClick={onBackToHistory}
                >
                  Back to History
                </button>
              ) : null}
            </>
          )}

          <div className="sutra-segmented">
            <button
              type="button"
              className={`sutra-seg-btn ${
                mode === "side-by-side" ? "is-active" : ""
              }`}
              onClick={() => onChangeMode("side-by-side")}
              title="Side-by-Side Diff"
            >
              <Columns2 size={13} strokeWidth={1.75} />
              <span>Side-by-Side</span>
            </button>
            <button
              type="button"
              className={`sutra-seg-btn ${mode === "inline" ? "is-active" : ""}`}
              onClick={() => onChangeMode("inline")}
              title="Inline Diff"
            >
              <Rows2 size={13} strokeWidth={1.75} />
              <span>Inline</span>
            </button>
          </div>

          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => navigateHunk(-1)}
            disabled={diff.hunks.length === 0}
            title="Previous Change"
            aria-label="Previous Change"
          >
            <ChevronUp size={14} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => navigateHunk(1)}
            disabled={diff.hunks.length === 0}
            title="Next Change"
            aria-label="Next Change"
          >
            <ChevronDown size={14} strokeWidth={1.75} />
          </button>

          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            title="Close Diff"
            aria-label="Close Diff"
          >
            <X size={14} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      {diff.unsupportedReason ? (
        <div className="sutra-git-info-bar">{diff.unsupportedReason}</div>
      ) : null}

      {diff.isBinary ? (
        <div className="sutra-panel-placeholder">
          <div className="sutra-panel-placeholder-title">Binary File</div>
          <p className="sutra-panel-placeholder-desc">
            Binary files cannot be displayed or staged line-by-line. Use
            file-level staging in Source Control.
          </p>
        </div>
      ) : mode === "side-by-side" ? (
        <div className="sutra-diff-sbs-layout">
          <div className="sutra-diff-sbs-panes">
            <div className="sutra-diff-pane">
              <div className="sutra-diff-pane-label">
                {diff.scope === "working"
                  ? "Index (Staged Baseline)"
                  : diff.scope === "staged"
                    ? "HEAD"
                    : "Original"}
              </div>
              <div className="sutra-diff-pane-editor">
                <CodeMirrorPane
                  ref={leftPaneRef}
                  value={diff.originalContent}
                  languageId={languageId}
                  theme={theme}
                  readOnly
                  highlightLines={leftHighlights}
                  ariaLabel="Original content"
                  onScroll={syncFromLeft}
                />
              </div>
            </div>
            <div className="sutra-diff-pane">
              <div className="sutra-diff-pane-label">
                {diff.scope === "staged" ? "Index (Staged)" : "Working Tree"}
              </div>
              <div className="sutra-diff-pane-editor">
                <CodeMirrorPane
                  ref={rightPaneRef}
                  value={diff.modifiedContent}
                  languageId={languageId}
                  theme={theme}
                  readOnly
                  highlightLines={rightHighlights}
                  ariaLabel="Modified content"
                  onScroll={syncFromRight}
                />
              </div>
            </div>
          </div>

          {diff.canHunkStage && diff.hunks.length > 0 ? (
            <div className="sutra-diff-hunk-strip">
              <span className="sutra-diff-strip-label">
                Hunks ({diff.hunks.length}):
              </span>
              {diff.hunks.map((hunk, idx) => (
                <button
                  key={hunk.id}
                  type="button"
                  className={`sutra-btn sutra-btn--ghost sutra-btn--xs ${
                    idx === activeHunkIndex ? "is-active" : ""
                  }`}
                  onClick={() => onApplyHunk(hunk.patch, isStagedScope)}
                  title={hunk.header}
                >
                  {isStagedScope ? (
                    <Minus size={11} strokeWidth={2} />
                  ) : (
                    <Plus size={11} strokeWidth={2} />
                  )}
                  <span>
                    {isStagedScope ? "Unstage" : "Stage"} Hunk {idx + 1} (L
                    {hunk.newStart})
                  </span>
                </button>
              ))}
            </div>
          ) : null}
        </div>
      ) : (
        <div className="sutra-diff-inline-scroll">
          {diff.hunks.length === 0 ? (
            <div className="sutra-panel-empty">
              {diff.isNew && diff.modifiedContent
                ? "Untracked file preview:"
                : "No line differences in this comparison."}
              {diff.isNew && diff.modifiedContent ? (
                <div className="sutra-diff-untracked-preview">
                  <CodeMirrorPane
                    value={diff.modifiedContent}
                    languageId={languageId}
                    theme={theme}
                    readOnly
                    ariaLabel="Untracked file preview"
                  />
                </div>
              ) : null}
            </div>
          ) : (
            diff.hunks.map((hunk, idx) => (
              <div
                key={hunk.id}
                id={`sutra-diff-hunk-${hunk.id}`}
                className={`sutra-diff-hunk-card ${
                  idx === activeHunkIndex ? "is-focused" : ""
                }`}
              >
                <div className="sutra-diff-hunk-header">
                  <code>{hunk.header}</code>
                  {diff.canHunkStage ? (
                    <button
                      type="button"
                      className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                      onClick={() => onApplyHunk(hunk.patch, isStagedScope)}
                    >
                      {isStagedScope ? "Unstage Hunk" : "Stage Hunk"}
                    </button>
                  ) : null}
                </div>
                <div className="sutra-diff-hunk-lines">
                  {hunk.lines.map((line, lIdx) => (
                    <div
                      key={`${hunk.id}-${lIdx}`}
                      className={`sutra-diff-line is-${line.kind}`}
                    >
                      <span className="sutra-diff-ln">
                        {line.oldLine ?? ""}
                      </span>
                      <span className="sutra-diff-ln">
                        {line.newLine ?? ""}
                      </span>
                      <span className="sutra-diff-sigil">
                        {line.kind === "add"
                          ? "+"
                          : line.kind === "del"
                            ? "-"
                            : " "}
                      </span>
                      <span className="sutra-diff-code">{line.text}</span>
                    </div>
                  ))}
                </div>
              </div>
            ))
          )}
        </div>
      )}
    </section>
  );
}

import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronUp,
  GitMerge,
  Save,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  CodeMirrorPane,
  type CodeMirrorPaneHandle,
  type HighlightedLineSpec,
} from "@/components/editor/CodeMirrorPane";
import { detectLanguage } from "@/features/editor/languages/languageRegistry";
import type { GitConflictFilePayload } from "@/services/git/gitTypes";
import type { SutraTheme } from "@/services/settings/themeService";

interface GitMergeViewProps {
  conflict: GitConflictFilePayload;
  theme: SutraTheme;
  onSaveResolution: (
    filePath: string,
    content: string,
    lineEnding: "LF" | "CRLF",
    markResolved: boolean,
  ) => Promise<boolean>;
  onClose: () => void;
}

export function countRemainingConflictMarkers(text: string): number {
  let count = 0;
  for (const line of text.split(/\r?\n/)) {
    if (line.startsWith("<<<<<<<")) {
      count += 1;
    }
  }
  return count;
}

export function applyConflictChoice(
  fullText: string,
  rawBlock: string,
  replacement: string,
): { nextText: string; applied: boolean } {
  const normalized = fullText.replace(/\r\n/g, "\n");
  const idx = normalized.indexOf(rawBlock);
  if (idx === -1) {
    return { nextText: fullText, applied: false };
  }
  const updated =
    normalized.slice(0, idx) +
    replacement +
    normalized.slice(idx + rawBlock.length);
  return { nextText: updated, applied: true };
}

export function GitMergeView({
  conflict,
  theme,
  onSaveResolution,
  onClose,
}: GitMergeViewProps) {
  const [resultText, setResultText] = useState(
    conflict.workingContent.replace(/\r\n/g, "\n"),
  );
  const [activeRegionIdx, setActiveRegionIdx] = useState(0);
  const [isSaving, setIsSaving] = useState(false);

  const resultPaneRef = useRef<CodeMirrorPaneHandle | null>(null);

  useEffect(() => {
    setResultText(conflict.workingContent.replace(/\r\n/g, "\n"));
    setActiveRegionIdx(0);
  }, [conflict]);

  const languageId = useMemo(
    () => detectLanguage(conflict.filePath).id,
    [conflict.filePath],
  );

  const remainingMarkers = useMemo(
    () => countRemainingConflictMarkers(resultText),
    [resultText],
  );

  const resultHighlights = useMemo<HighlightedLineSpec[]>(() => {
    const list: HighlightedLineSpec[] = [];
    const lines = resultText.split("\n");
    let inMarker = false;
    lines.forEach((line, idx) => {
      if (line.startsWith("<<<<<<<")) {
        inMarker = true;
        list.push({ line: idx + 1, tone: "conflict" });
      } else if (line.startsWith(">>>>>>>")) {
        list.push({ line: idx + 1, tone: "conflict" });
        inMarker = false;
      } else if (inMarker) {
        list.push({ line: idx + 1, tone: "conflict" });
      }
    });
    return list;
  }, [resultText]);

  const activeRegion = conflict.regions[activeRegionIdx] ?? null;

  const navigateConflict = (dir: -1 | 1) => {
    if (conflict.regions.length === 0) return;
    const nextIdx =
      (activeRegionIdx + dir + conflict.regions.length) %
      conflict.regions.length;
    setActiveRegionIdx(nextIdx);
    const region = conflict.regions[nextIdx];
    if (region) {
      resultPaneRef.current?.scrollToLine(region.startLine);
    }
  };

  const resolveRegion = (choice: "current" | "incoming" | "both") => {
    if (!activeRegion) return;
    const replacement =
      choice === "current"
        ? activeRegion.currentContent
        : choice === "incoming"
          ? activeRegion.incomingContent
          : `${activeRegion.currentContent}\n${activeRegion.incomingContent}`;
    const { nextText, applied } = applyConflictChoice(
      resultText,
      activeRegion.rawBlock,
      replacement,
    );
    if (applied) {
      setResultText(nextText);
    }
  };

  const handleSave = async (markResolved: boolean) => {
    setIsSaving(true);
    try {
      await onSaveResolution(
        conflict.filePath,
        resultText,
        conflict.lineEnding,
        markResolved,
      );
    } finally {
      setIsSaving(false);
    }
  };

  return (
    <section
      className="sutra-git-surface"
      aria-label="Visual Merge Conflict Editor"
    >
      <div className="sutra-git-surface-header">
        <div className="sutra-git-surface-title">
          <GitMerge size={15} strokeWidth={1.75} />
          <span className="sutra-git-surface-path">{conflict.filePath}</span>
          <span
            className={`sutra-git-pill ${
              remainingMarkers > 0 ? "is-warn" : "is-add"
            }`}
            data-testid="merge-unresolved-count"
          >
            {remainingMarkers > 0
              ? `${remainingMarkers} unresolved conflict(s)`
              : "All markers resolved"}
          </span>
        </div>

        <div className="sutra-git-surface-actions">
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => navigateConflict(-1)}
            disabled={conflict.regions.length === 0}
            title="Previous Conflict"
            aria-label="Previous Conflict"
          >
            <ChevronUp size={14} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => navigateConflict(1)}
            disabled={conflict.regions.length === 0}
            title="Next Conflict"
            aria-label="Next Conflict"
          >
            <ChevronDown size={14} strokeWidth={1.75} />
          </button>

          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--xs"
            disabled={isSaving}
            onClick={() => {
              void handleSave(false);
            }}
          >
            <Save size={12} strokeWidth={1.75} />
            <span>Save Draft</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--primary sutra-btn--xs"
            disabled={isSaving || remainingMarkers > 0}
            onClick={() => {
              void handleSave(true);
            }}
            title={
              remainingMarkers > 0
                ? "Resolve all conflict markers before marking resolved"
                : "Save result and stage file as resolved"
            }
          >
            <Check size={12} strokeWidth={2} />
            <span>Mark Resolved</span>
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            title="Close Merge Editor"
            aria-label="Close Merge Editor"
          >
            <X size={14} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      {conflict.tooComplex ? (
        <div className="sutra-git-info-bar is-warn">
          <AlertTriangle size={14} strokeWidth={1.75} />
          <span>
            This file contains nested or non-standard conflict markers. Edit the
            Result pane manually or resolve via Terminal before marking resolved.
          </span>
        </div>
      ) : activeRegion ? (
        <div className="sutra-merge-region-bar">
          <span className="sutra-merge-region-label">
            Conflict {activeRegionIdx + 1} of {conflict.regions.length} (Lines{" "}
            {activeRegion.startLine}–{activeRegion.endLine})
          </span>
          <div className="sutra-merge-region-actions">
            <button
              type="button"
              className="sutra-btn sutra-btn--ghost sutra-btn--xs"
              onClick={() => resolveRegion("current")}
            >
              Accept Current ({activeRegion.currentLabel || "HEAD"})
            </button>
            <button
              type="button"
              className="sutra-btn sutra-btn--ghost sutra-btn--xs"
              onClick={() => resolveRegion("incoming")}
            >
              Accept Incoming ({activeRegion.incomingLabel || "Incoming"})
            </button>
            <button
              type="button"
              className="sutra-btn sutra-btn--ghost sutra-btn--xs"
              onClick={() => resolveRegion("both")}
            >
              Accept Both
            </button>
          </div>
        </div>
      ) : null}

      <div className="sutra-merge-grid">
        <div className="sutra-merge-top-row">
          <div className="sutra-diff-pane">
            <div className="sutra-diff-pane-label">
              Current Change{" "}
              {activeRegion?.currentLabel
                ? `(${activeRegion.currentLabel})`
                : "(Ours)"}
            </div>
            <div className="sutra-diff-pane-editor">
              <CodeMirrorPane
                value={
                  activeRegion
                    ? activeRegion.currentContent
                    : conflict.currentStageContent
                }
                languageId={languageId}
                theme={theme}
                readOnly
                ariaLabel="Current Change"
              />
            </div>
          </div>

          <div className="sutra-diff-pane">
            <div className="sutra-diff-pane-label">
              Incoming Change{" "}
              {activeRegion?.incomingLabel
                ? `(${activeRegion.incomingLabel})`
                : "(Theirs)"}
            </div>
            <div className="sutra-diff-pane-editor">
              <CodeMirrorPane
                value={
                  activeRegion
                    ? activeRegion.incomingContent
                    : conflict.incomingStageContent
                }
                languageId={languageId}
                theme={theme}
                readOnly
                ariaLabel="Incoming Change"
              />
            </div>
          </div>
        </div>

        <div className="sutra-merge-result-pane">
          <div className="sutra-diff-pane-label">
            Result (Editable) — {conflict.lineEnding}
          </div>
          <div className="sutra-diff-pane-editor">
            <CodeMirrorPane
              ref={resultPaneRef}
              value={resultText}
              languageId={languageId}
              theme={theme}
              readOnly={false}
              highlightLines={resultHighlights}
              ariaLabel="Merge Result Editor"
              onChange={setResultText}
            />
          </div>
        </div>
      </div>
    </section>
  );
}

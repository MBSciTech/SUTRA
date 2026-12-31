import {
  ArrowDown,
  ArrowUp,
  Copy,
  Eraser,
  Pencil,
  Play,
  Trash2,
} from "lucide-react";
import type { KeyboardEvent } from "react";
import { CodeMirrorPane } from "@/components/editor/CodeMirrorPane";
import { NotebookOutputRenderer } from "@/components/notebook/NotebookOutputRenderer";
import { renderNotebookMarkdownHtml } from "@/features/notebook/markdownRenderer";
import type {
  NotebookCellModel,
  NotebookCellType,
} from "@/features/notebook/notebookFormat";
import type { SutraTheme } from "@/services/settings/themeService";

interface NotebookCellProps {
  cell: NotebookCellModel;
  index: number;
  totalCells: number;
  isSelected: boolean;
  isRunning: boolean;
  isMarkdownEditing: boolean;
  codeLanguageId: string;
  theme: SutraTheme;
  readOnly: boolean;
  onSelect: () => void;
  onChangeSource: (nextSource: string) => void;
  onChangeType: (nextType: NotebookCellType) => void;
  onToggleMarkdownEdit: (editing: boolean) => void;
  onRunCell: (advanceToNext: boolean) => void;
  onMoveUp: () => void;
  onMoveDown: () => void;
  onDuplicate: () => void;
  onClearOutput: () => void;
  onDelete: () => void;
}

export function NotebookCell({
  cell,
  index,
  totalCells,
  isSelected,
  isRunning,
  isMarkdownEditing,
  codeLanguageId,
  theme,
  readOnly,
  onSelect,
  onChangeSource,
  onChangeType,
  onToggleMarkdownEdit,
  onRunCell,
  onMoveUp,
  onMoveDown,
  onDuplicate,
  onClearOutput,
  onDelete,
}: NotebookCellProps) {
  const handleKeyDownCapture = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Enter" && e.shiftKey) {
      e.preventDefault();
      e.stopPropagation();
      if (cell.cellType === "markdown") {
        onToggleMarkdownEdit(false);
      }
      onRunCell(true);
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      e.stopPropagation();
      if (cell.cellType === "markdown") {
        onToggleMarkdownEdit(false);
      }
      onRunCell(false);
    }
  };

  const countLabel =
    cell.cellType !== "code"
      ? ""
      : isRunning
        ? "[*]"
        : cell.executionCount !== null
          ? `[${cell.executionCount}]`
          : "[ ]";

  const showMarkdownPreview =
    cell.cellType === "markdown" && !isMarkdownEditing;

  return (
    <article
      className={`sutra-nb-cell ${isSelected ? "is-selected" : ""} sutra-nb-cell--${cell.cellType}`}
      data-testid={`nb-cell-${index}`}
      onMouseDown={onSelect}
    >
      <div className="sutra-nb-cell-gutter">
        {cell.cellType === "code" ? (
          <>
            <button
              type="button"
              className="sutra-nb-cell-run-btn"
              onClick={(e) => {
                e.stopPropagation();
                onRunCell(false);
              }}
              disabled={readOnly || isRunning}
              title="Run cell (Ctrl+Enter)"
              aria-label={`Run cell ${index + 1}`}
            >
              <Play size={12} strokeWidth={2} />
            </button>
            <span className="sutra-nb-exec-count">{countLabel}</span>
          </>
        ) : (
          <span className="sutra-nb-cell-kind-tag">
            {cell.cellType === "markdown" ? "MD" : "RAW"}
          </span>
        )}
      </div>

      <div className="sutra-nb-cell-main">
        <div className="sutra-nb-cell-toolbar">
          <div className="sutra-nb-cell-toolbar-left">
            <select
              className="sutra-status-select sutra-nb-type-select"
              value={cell.cellType}
              disabled={readOnly}
              aria-label={`Cell ${index + 1} type`}
              onChange={(e) =>
                onChangeType(e.target.value as NotebookCellType)
              }
            >
              <option value="code">Code</option>
              <option value="markdown">Markdown</option>
              <option value="raw">Raw</option>
            </select>

            {cell.cellType === "markdown" ? (
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost sutra-btn--sm"
                onClick={() => onToggleMarkdownEdit(!isMarkdownEditing)}
              >
                <Pencil size={11} strokeWidth={1.8} />
                <span>{isMarkdownEditing ? "Preview" : "Edit"}</span>
              </button>
            ) : null}
          </div>

          <div className="sutra-nb-cell-actions">
            {cell.cellType === "code" && cell.outputs.length > 0 ? (
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={onClearOutput}
                title="Clear Cell Output"
                aria-label="Clear cell output"
              >
                <Eraser size={13} strokeWidth={1.75} />
              </button>
            ) : null}
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={onMoveUp}
              disabled={readOnly || index === 0}
              title="Move Cell Up"
              aria-label="Move cell up"
            >
              <ArrowUp size={13} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={onMoveDown}
              disabled={readOnly || index >= totalCells - 1}
              title="Move Cell Down"
              aria-label="Move cell down"
            >
              <ArrowDown size={13} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={onDuplicate}
              disabled={readOnly}
              title="Duplicate Cell"
              aria-label="Duplicate cell"
            >
              <Copy size={13} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={onDelete}
              disabled={readOnly || totalCells <= 1}
              title="Delete Cell"
              aria-label="Delete cell"
            >
              <Trash2 size={13} strokeWidth={1.75} />
            </button>
          </div>
        </div>

        {showMarkdownPreview ? (
          <div
            className="sutra-nb-markdown-view"
            onDoubleClick={() => {
              if (!readOnly) onToggleMarkdownEdit(true);
            }}
            dangerouslySetInnerHTML={{
              __html:
                cell.source.trim().length > 0
                  ? renderNotebookMarkdownHtml(cell.source)
                  : '<p class="sutra-nb-md-empty">Empty Markdown cell (double-click or click Edit)</p>',
            }}
          />
        ) : (
          <div
            className="sutra-nb-cell-editor"
            onKeyDownCapture={handleKeyDownCapture}
          >
            <CodeMirrorPane
              value={cell.source}
              languageId={
                cell.cellType === "code"
                  ? codeLanguageId
                  : cell.cellType === "markdown"
                    ? "markdown"
                    : "plaintext"
              }
              theme={theme}
              readOnly={readOnly}
              ariaLabel={`${cell.cellType} cell ${index + 1} source`}
              onChange={onChangeSource}
            />
          </div>
        )}

        {cell.cellType === "code" ? (
          <NotebookOutputRenderer outputs={cell.outputs} />
        ) : null}
      </div>
    </article>
  );
}

import { ChevronDown, ChevronRight, Pin } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import {
  FileTypeIcon,
  resolveFolderIcon,
} from "@/features/editor/icons/fileIconRegistry";
import { normalizePathKey } from "@/features/editor/state/editorReducer";
import type { WorkspaceEntry } from "@/services/workspace/workspaceTypes";

export type InlineTreePrompt =
  | { kind: "new-file"; parentDir: string; depth: number }
  | { kind: "new-folder"; parentDir: string; depth: number }
  | { kind: "rename"; entry: WorkspaceEntry; depth: number };

interface InlineInputRowProps {
  depth: number;
  initialValue: string;
  isDir: boolean;
  onSubmit: (value: string) => void;
  onCancel: () => void;
}

export function InlineInputRow({
  depth,
  initialValue,
  isDir,
  onSubmit,
  onCancel,
}: InlineInputRowProps) {
  const [value, setValue] = useState(initialValue);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const submittedRef = useRef(false);

  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.focus();
    const dotIdx = initialValue.lastIndexOf(".");
    if (!isDir && dotIdx > 0) {
      el.setSelectionRange(0, dotIdx);
    } else {
      el.select();
    }
  }, [initialValue, isDir]);

  const commit = () => {
    if (submittedRef.current) return;
    submittedRef.current = true;
    const trimmed = value.trim();
    if (!trimmed) {
      onCancel();
      return;
    }
    onSubmit(trimmed);
  };

  return (
    <div
      className="sutra-tree-row sutra-tree-inline-row"
      style={{ paddingLeft: `${10 + depth * 14}px` }}
    >
      <span className="sutra-tree-chevron-spacer" />
      <input
        ref={inputRef}
        type="text"
        className="sutra-tree-inline-input"
        value={value}
        aria-label={isDir ? "Folder name" : "File name"}
        onChange={(e) => setValue(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            commit();
          } else if (e.key === "Escape") {
            e.preventDefault();
            submittedRef.current = true;
            onCancel();
          }
        }}
        onBlur={commit}
      />
    </div>
  );
}

export type TreeContextTriggerEvent = Pick<
  MouseEvent<HTMLDivElement>,
  "clientX" | "clientY" | "preventDefault" | "stopPropagation"
>;

interface ExplorerTreeNodeProps {
  entry: WorkspaceEntry;
  depth: number;
  entriesByDir: Record<string, WorkspaceEntry[]>;
  expandedFolders: Set<string>;
  loadingFolders: Set<string>;
  pinnedFolders?: readonly string[];
  selectedPath: string | null;
  activeFilePath: string | null;
  inlinePrompt: InlineTreePrompt | null;
  onToggleFolder: (dirPath: string) => void;
  onPinFolder?: (folderPath: string) => void;
  onUnpinFolder?: (folderPath: string) => void;
  onSelectEntry: (entry: WorkspaceEntry) => void;
  onOpenPreview: (entry: WorkspaceEntry) => void;
  onOpenPermanent: (entry: WorkspaceEntry) => void;
  onContextMenu: (e: TreeContextTriggerEvent, entry: WorkspaceEntry) => void;
  onInlineSubmit: (value: string) => void;
  onInlineCancel: () => void;
  onRequestRename: (entry: WorkspaceEntry) => void;
  onRequestDelete: (entry: WorkspaceEntry) => void;
}

export function ExplorerTreeNode({
  entry,
  depth,
  entriesByDir,
  expandedFolders,
  loadingFolders,
  pinnedFolders = [],
  selectedPath,
  activeFilePath,
  inlinePrompt,
  onToggleFolder,
  onPinFolder,
  onUnpinFolder,
  onSelectEntry,
  onOpenPreview,
  onOpenPermanent,
  onContextMenu,
  onInlineSubmit,
  onInlineCancel,
  onRequestRename,
  onRequestDelete,
}: ExplorerTreeNodeProps) {
  const isExpanded = entry.isDir && expandedFolders.has(entry.path);
  const dirKey = normalizePathKey(entry.path);
  const isLoading = entry.isDir && loadingFolders.has(dirKey);
  const children = entry.isDir ? (entriesByDir[dirKey] ?? []) : [];
  const isPinned =
    entry.isDir &&
    pinnedFolders.some((pin) => normalizePathKey(pin) === dirKey);

  const isSelected =
    selectedPath !== null &&
    normalizePathKey(selectedPath) === normalizePathKey(entry.path);
  const isActiveFile =
    !entry.isDir &&
    activeFilePath !== null &&
    normalizePathKey(activeFilePath) === normalizePathKey(entry.path);

  const isBeingRenamed =
    inlinePrompt?.kind === "rename" &&
    normalizePathKey(inlinePrompt.entry.path) === normalizePathKey(entry.path);

  const showNewChildHere =
    entry.isDir &&
    isExpanded &&
    (inlinePrompt?.kind === "new-file" || inlinePrompt?.kind === "new-folder") &&
    normalizePathKey(inlinePrompt.parentDir) === dirKey;

  if (isBeingRenamed) {
    return (
      <InlineInputRow
        depth={depth}
        initialValue={entry.name}
        isDir={entry.isDir}
        onSubmit={onInlineSubmit}
        onCancel={onInlineCancel}
      />
    );
  }

  const handleClick = () => {
    onSelectEntry(entry);
    if (entry.isDir) {
      onToggleFolder(entry.path);
    } else {
      onOpenPreview(entry);
    }
  };

  const handleDoubleClick = () => {
    if (!entry.isDir) {
      onOpenPermanent(entry);
    }
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Enter") {
      e.preventDefault();
      if (entry.isDir) {
        onToggleFolder(entry.path);
      } else {
        onOpenPermanent(entry);
      }
    } else if (e.key === "ArrowRight" && entry.isDir && !isExpanded) {
      e.preventDefault();
      onToggleFolder(entry.path);
    } else if (e.key === "ArrowLeft" && entry.isDir && isExpanded) {
      e.preventDefault();
      onToggleFolder(entry.path);
    } else if (e.key === "F2") {
      e.preventDefault();
      onRequestRename(entry);
    } else if (e.key === "Delete") {
      e.preventDefault();
      onRequestDelete(entry);
    } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      const rect = e.currentTarget.getBoundingClientRect();
      onContextMenu(
        {
          clientX: Math.round(rect.left + 24),
          clientY: Math.round(rect.bottom),
          preventDefault: () => e.preventDefault(),
          stopPropagation: () => e.stopPropagation(),
        },
        entry,
      );
    }
  };

  const folderDescriptor = entry.isDir
    ? resolveFolderIcon(entry.name, isExpanded)
    : null;
  const FolderIcon = folderDescriptor?.Icon;

  return (
    <div role="none">
      <div
        role="treeitem"
        aria-label={entry.name}
        aria-expanded={entry.isDir ? isExpanded : undefined}
        aria-selected={isSelected}
        tabIndex={0}
        title={entry.path}
        className={`sutra-tree-row ${isSelected ? "is-selected" : ""} ${
          isActiveFile ? "is-active-file" : ""
        } ${entry.isHidden ? "is-hidden" : ""}`}
        style={{ paddingLeft: `${10 + depth * 14}px` }}
        onClick={handleClick}
        onDoubleClick={handleDoubleClick}
        onKeyDown={handleKeyDown}
        onContextMenu={(e) => onContextMenu(e, entry)}
      >
        {entry.isDir ? (
          <span className="sutra-tree-chevron" aria-hidden="true">
            {isExpanded ? (
              <ChevronDown size={13} strokeWidth={1.8} />
            ) : (
              <ChevronRight size={13} strokeWidth={1.8} />
            )}
          </span>
        ) : (
          <span className="sutra-tree-chevron-spacer" aria-hidden="true" />
        )}

        {entry.isDir && FolderIcon && folderDescriptor ? (
          <FolderIcon
            size={14}
            strokeWidth={1.75}
            className={`sutra-file-icon sutra-file-icon--${folderDescriptor.tone}`}
            aria-hidden="true"
          />
        ) : (
          <FileTypeIcon filename={entry.name} size={14} />
        )}

        <span className="sutra-tree-label">{entry.name}</span>

        {entry.isDir && (onPinFolder || onUnpinFolder) ? (
          <button
            type="button"
            className={`sutra-tree-pin-btn ${isPinned ? "is-pinned" : ""}`}
            onClick={(e) => {
              e.stopPropagation();
              if (isPinned) {
                onUnpinFolder?.(entry.path);
              } else {
                onPinFolder?.(entry.path);
              }
            }}
            title={isPinned ? `Unpin ${entry.name} folder` : `Pin ${entry.name} folder`}
            aria-label={isPinned ? `Unpin ${entry.name} folder` : `Pin ${entry.name} folder`}
            aria-pressed={isPinned}
          >
            <Pin size={12} strokeWidth={1.85} />
          </button>
        ) : null}
      </div>

      {isExpanded ? (
        <div role="group">
          {showNewChildHere ? (
            <InlineInputRow
              depth={depth + 1}
              initialValue=""
              isDir={inlinePrompt.kind === "new-folder"}
              onSubmit={onInlineSubmit}
              onCancel={onInlineCancel}
            />
          ) : null}

          {isLoading && children.length === 0 ? (
            <div
              className="sutra-tree-empty-hint"
              style={{ paddingLeft: `${28 + depth * 14}px` }}
            >
              Loading...
            </div>
          ) : null}

          {children.map((child) => (
            <ExplorerTreeNode
              key={child.path}
              entry={child}
              depth={depth + 1}
              entriesByDir={entriesByDir}
              expandedFolders={expandedFolders}
              loadingFolders={loadingFolders}
              pinnedFolders={pinnedFolders}
              selectedPath={selectedPath}
              activeFilePath={activeFilePath}
              inlinePrompt={inlinePrompt}
              onToggleFolder={onToggleFolder}
              onPinFolder={onPinFolder}
              onUnpinFolder={onUnpinFolder}
              onSelectEntry={onSelectEntry}
              onOpenPreview={onOpenPreview}
              onOpenPermanent={onOpenPermanent}
              onContextMenu={onContextMenu}
              onInlineSubmit={onInlineSubmit}
              onInlineCancel={onInlineCancel}
              onRequestRename={onRequestRename}
              onRequestDelete={onRequestDelete}
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}

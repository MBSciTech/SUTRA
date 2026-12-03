import { Plus, X } from "lucide-react";
import { useState, type MouseEvent } from "react";
import {
  EditorContextMenu,
  type TabContextMenuState,
} from "@/components/editor/EditorContextMenu";
import { FileTypeIcon } from "@/features/editor/icons/fileIconRegistry";
import { getTabDisplayInfo } from "@/features/editor/state/editorReducer";
import type { EditorDocument } from "@/features/editor/types/editor";

interface EditorTabsProps {
  documents: readonly EditorDocument[];
  activeDocumentId: string | null;
  onSelectTab: (id: string) => void;
  onCloseTab: (id: string) => void;
  onCloseOthers: (id: string) => void;
  onCloseSaved: () => void;
  onCloseAll: () => void;
  onNewFile: () => void;
}

export function EditorTabs({
  documents,
  activeDocumentId,
  onSelectTab,
  onCloseTab,
  onCloseOthers,
  onCloseSaved,
  onCloseAll,
  onNewFile,
}: EditorTabsProps) {
  const [contextMenu, setContextMenu] = useState<TabContextMenuState | null>(
    null,
  );

  const handleContextMenu = (
    event: MouseEvent<HTMLDivElement>,
    documentId: string,
  ) => {
    event.preventDefault();
    setContextMenu({
      documentId,
      x: event.clientX,
      y: event.clientY,
    });
  };

  const hasSavedTabs = documents.some((doc) => !doc.isDirty);

  return (
    <div className="sutra-tabs-bar">
      <div className="sutra-tabs-scroll" role="tablist" aria-label="Open files">
        {documents.map((doc) => {
          const isActive = doc.id === activeDocumentId;
          const display = getTabDisplayInfo(doc, documents);

          return (
            <div
              key={doc.id}
              role="tab"
              aria-selected={isActive}
              tabIndex={0}
              title={display.tooltip}
              className={`sutra-tab ${isActive ? "is-active" : ""} ${doc.isDirty ? "is-dirty" : ""}`}
              onClick={() => onSelectTab(doc.id)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onSelectTab(doc.id);
                }
              }}
              onMouseDown={(e) => {
                if (e.button === 1) {
                  e.preventDefault();
                  onCloseTab(doc.id);
                }
              }}
              onContextMenu={(e) => handleContextMenu(e, doc.id)}
            >
              <FileTypeIcon
                filename={doc.path ?? doc.name}
                languageId={doc.language}
                size={14}
              />
              <span className="sutra-tab-name">{display.title}</span>
              {display.disambiguation ? (
                <span className="sutra-tab-dir">{display.disambiguation}</span>
              ) : null}

              <button
                type="button"
                className="sutra-tab-close"
                aria-label={`Close ${doc.name}`}
                onClick={(e) => {
                  e.stopPropagation();
                  onCloseTab(doc.id);
                }}
              >
                {doc.isDirty ? (
                  <span
                    className="sutra-tab-dirty-dot"
                    aria-label="Unsaved changes"
                  />
                ) : null}
                <X className="sutra-tab-close-x" size={13} strokeWidth={1.9} />
              </button>
            </div>
          );
        })}
      </div>

      <button
        type="button"
        className="sutra-tabs-new-btn"
        onClick={onNewFile}
        title="New File (Ctrl+N)"
        aria-label="New File"
      >
        <Plus size={15} strokeWidth={1.8} />
      </button>

      <EditorContextMenu
        menu={contextMenu}
        hasOtherTabs={documents.length > 1}
        hasSavedTabs={hasSavedTabs}
        onCloseTab={onCloseTab}
        onCloseOthers={onCloseOthers}
        onCloseSaved={onCloseSaved}
        onCloseAll={onCloseAll}
        onDismiss={() => setContextMenu(null)}
      />
    </div>
  );
}

import { redo, toggleComment, undo } from "@codemirror/commands";
import { indentUnit } from "@codemirror/language";
import { openSearchPanel } from "@codemirror/search";
import { Compartment, EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useRef,
} from "react";
import { createBaseEditorExtensions } from "@/features/editor/extensions/createBaseExtensions";
import { loadLanguageExtension } from "@/features/editor/languages/languageRegistry";
import { createSutraEditorTheme } from "@/features/editor/themes/codemirrorTheme";
import type {
  CursorPosition,
  EditorDocument,
  EditorOptions,
} from "@/features/editor/types/editor";
import type { SutraTheme } from "@/services/settings/themeService";

export interface EditorHandle {
  focus: () => void;
  openFind: () => void;
  openReplace: () => void;
  undo: () => void;
  redo: () => void;
  toggleComment: () => void;
}

interface EditorProps {
  document: EditorDocument;
  openDocumentIds: readonly string[];
  theme: SutraTheme;
  options: EditorOptions;
  onContentChange: (docId: string, content: string) => void;
  onCursorChange: (
    docId: string,
    cursor: CursorPosition,
    selectionCount: number,
  ) => void;
  onScrollChange: (docId: string, scrollTop: number, scrollLeft: number) => void;
}

function extractCursorTelemetry(state: EditorState): {
  cursor: CursorPosition;
  selectionCount: number;
} {
  const main = state.selection.main;
  const lineInfo = state.doc.lineAt(main.head);
  return {
    cursor: {
      line: lineInfo.number,
      column: main.head - lineInfo.from + 1,
    },
    selectionCount: state.selection.ranges.length,
  };
}

function buildIndentString(options: EditorOptions): string {
  return options.insertSpaces ? " ".repeat(options.tabSize) : "\t";
}

export const Editor = forwardRef<EditorHandle, EditorProps>(function Editor(
  {
    document,
    openDocumentIds,
    theme,
    options,
    onContentChange,
    onCursorChange,
    onScrollChange,
  },
  ref,
) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const activeDocIdRef = useRef<string>(document.id);
  const stateCacheRef = useRef<Map<string, EditorState>>(new Map());
  const scrollCacheRef = useRef<
    Map<string, { scrollTop: number; scrollLeft: number }>
  >(new Map());

  const callbacksRef = useRef({
    onContentChange,
    onCursorChange,
    onScrollChange,
  });
  callbacksRef.current = { onContentChange, onCursorChange, onScrollChange };

  const compartmentsRef = useRef({
    theme: new Compartment(),
    language: new Compartment(),
    readOnly: new Compartment(),
    tabSize: new Compartment(),
    indentUnit: new Compartment(),
    wordWrap: new Compartment(),
  });

  useImperativeHandle(
    ref,
    () => ({
      focus: () => {
        viewRef.current?.focus();
      },
      openFind: () => {
        const view = viewRef.current;
        if (!view) return;
        openSearchPanel(view);
        const findInput = view.dom.querySelector<HTMLInputElement>(
          "input[name='search']",
        );
        findInput?.focus();
      },
      openReplace: () => {
        const view = viewRef.current;
        if (!view) return;
        openSearchPanel(view);
        requestAnimationFrame(() => {
          const replaceInput = view.dom.querySelector<HTMLInputElement>(
            "input[name='replace']",
          );
          replaceInput?.focus();
        });
      },
      undo: () => {
        const view = viewRef.current;
        if (view) {
          undo(view);
          view.focus();
        }
      },
      redo: () => {
        const view = viewRef.current;
        if (view) {
          redo(view);
          view.focus();
        }
      },
      toggleComment: () => {
        const view = viewRef.current;
        if (view) {
          toggleComment(view);
          view.focus();
        }
      },
    }),
    [],
  );

  const createDocumentState = (doc: EditorDocument): EditorState => {
    const c = compartmentsRef.current;
    return EditorState.create({
      doc: doc.content,
      extensions: [
        createBaseEditorExtensions(),
        c.theme.of(createSutraEditorTheme(theme)),
        c.language.of([]),
        c.readOnly.of(EditorState.readOnly.of(doc.isReadOnly)),
        c.tabSize.of(EditorState.tabSize.of(options.tabSize)),
        c.indentUnit.of(indentUnit.of(buildIndentString(options))),
        c.wordWrap.of(options.wordWrap ? EditorView.lineWrapping : []),
        EditorView.updateListener.of((update) => {
          const currentId = activeDocIdRef.current;
          if (update.docChanged) {
            callbacksRef.current.onContentChange(
              currentId,
              update.state.doc.toString(),
            );
          }
          if (update.selectionSet || update.docChanged) {
            const telemetry = extractCursorTelemetry(update.state);
            callbacksRef.current.onCursorChange(
              currentId,
              telemetry.cursor,
              telemetry.selectionCount,
            );
          }
        }),
      ],
    });
  };

  // Mount single EditorView once and destroy cleanly on unmount.
  useEffect(() => {
    const container = hostRef.current;
    if (!container) return;

    const initialState = createDocumentState(document);
    stateCacheRef.current.set(document.id, initialState);
    activeDocIdRef.current = document.id;

    const view = new EditorView({
      state: initialState,
      parent: container,
    });
    viewRef.current = view;

    const handleScroll = () => {
      const currentId = activeDocIdRef.current;
      const top = view.scrollDOM.scrollTop;
      const left = view.scrollDOM.scrollLeft;
      scrollCacheRef.current.set(currentId, { scrollTop: top, scrollLeft: left });
      callbacksRef.current.onScrollChange(currentId, top, left);
    };

    view.scrollDOM.addEventListener("scroll", handleScroll, { passive: true });
    view.focus();

    return () => {
      view.scrollDOM.removeEventListener("scroll", handleScroll);
      view.destroy();
      viewRef.current = null;
      stateCacheRef.current.clear();
      scrollCacheRef.current.clear();
    };
    // Intentionally mounted once for the lifetime of the open-editor surface.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Purge closed documents from the EditorState cache.
  useEffect(() => {
    const openSet = new Set(openDocumentIds);
    for (const cachedId of stateCacheRef.current.keys()) {
      if (!openSet.has(cachedId)) {
        stateCacheRef.current.delete(cachedId);
        scrollCacheRef.current.delete(cachedId);
      }
    }
  }, [openDocumentIds]);

  // Switch active document without recreating EditorView.
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;

    const prevId = activeDocIdRef.current;
    if (prevId !== document.id) {
      stateCacheRef.current.set(prevId, view.state);
      scrollCacheRef.current.set(prevId, {
        scrollTop: view.scrollDOM.scrollTop,
        scrollLeft: view.scrollDOM.scrollLeft,
      });

      activeDocIdRef.current = document.id;

      const cached = stateCacheRef.current.get(document.id);
      const nextState =
        cached && cached.doc.toString() === document.content
          ? cached
          : createDocumentState(document);

      stateCacheRef.current.set(document.id, nextState);
      view.setState(nextState);

      const telemetry = extractCursorTelemetry(nextState);
      callbacksRef.current.onCursorChange(
        document.id,
        telemetry.cursor,
        telemetry.selectionCount,
      );

      const savedScroll = scrollCacheRef.current.get(document.id) ?? {
        scrollTop: document.scrollTop,
        scrollLeft: document.scrollLeft,
      };
      requestAnimationFrame(() => {
        if (viewRef.current) {
          viewRef.current.scrollDOM.scrollTop = savedScroll.scrollTop;
          viewRef.current.scrollDOM.scrollLeft = savedScroll.scrollLeft;
          viewRef.current.focus();
        }
      });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [document.id, document.externalRevision]);

  // Reconfigure theme, options, and readOnly compartments without losing state.
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const c = compartmentsRef.current;

    view.dispatch({
      effects: [
        c.theme.reconfigure(createSutraEditorTheme(theme)),
        c.readOnly.reconfigure(EditorState.readOnly.of(document.isReadOnly)),
        c.tabSize.reconfigure(EditorState.tabSize.of(options.tabSize)),
        c.indentUnit.reconfigure(indentUnit.of(buildIndentString(options))),
        c.wordWrap.reconfigure(options.wordWrap ? EditorView.lineWrapping : []),
      ],
    });
  }, [
    document.id,
    document.isReadOnly,
    theme,
    options.tabSize,
    options.insertSpaces,
    options.wordWrap,
  ]);

  // Lazy-load and apply language extension asynchronously for the active document.
  useEffect(() => {
    let cancelled = false;
    const targetDocId = document.id;
    const targetLang = document.language;

    loadLanguageExtension(targetLang).then((langExt) => {
      if (cancelled) return;
      const view = viewRef.current;
      if (!view || activeDocIdRef.current !== targetDocId) return;

      view.dispatch({
        effects: compartmentsRef.current.language.reconfigure(langExt),
      });
    });

    return () => {
      cancelled = true;
    };
  }, [document.id, document.language]);

  return (
    <div
      className="sutra-editor-surface"
      style={
        {
          "--sutra-editor-font-size": `${options.fontSize}px`,
        } as React.CSSProperties
      }
      data-testid="sutra-codemirror-host"
      ref={hostRef}
    />
  );
});

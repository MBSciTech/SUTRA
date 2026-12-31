import {
  copyLineDown,
  deleteLine,
  moveLineDown,
  moveLineUp,
  redo,
  selectLine,
  toggleBlockComment,
  toggleComment,
  undo,
} from "@codemirror/commands";
import { foldAll, indentUnit, unfoldAll } from "@codemirror/language";
import {
  openSearchPanel,
  selectNextOccurrence,
  selectSelectionMatches,
} from "@codemirror/search";
import { Compartment, EditorSelection, EditorState } from "@codemirror/state";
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
import {
  createDebugEditorExtensions,
  debugActiveLineField,
  debugBreakpointsField,
  setDebugActiveLineEffect,
  setDebugBreakpointsEffect,
  type DebugEditorBridge,
} from "@/features/debugging/codemirrorDebugExtension";
import {
  createLspEditorExtensions,
  lspDiagnosticsField,
  setLspDiagnosticsEffect,
  setLspSemanticTokensEffect,
  type LspEditorBridge,
} from "@/features/language/codemirrorLspExtension";
import type { DapBreakpointEntry } from "@/services/debugging/dapTypes";
import type {
  CursorPosition,
  EditorDocument,
  EditorOptions,
} from "@/features/editor/types/editor";
import type {
  LspDiagnosticItem,
  LspSemanticToken,
} from "@/services/language/languageTypes";
import type {
  EditorOpRequestEvent,
  EditorOpResult,
} from "@/services/agent/agentTypes";
import type { SutraTheme } from "@/services/settings/themeService";
import { normalizePathKey } from "@/features/editor/state/editorReducer";

export interface EditorSnapshot {
  documentId: string;
  version: number;
  filePath: string | null;
  language: string;
  isDirty: boolean;
  isReadOnly: boolean;
  content: string;
  cursorLine: number;
  cursorColumn: number;
  selectionStartOffset: number;
  selectionEndOffset: number;
  selectedText: string;
  hasSelection: boolean;
}

export interface EditorHandle {
  focus: () => void;
  openFind: () => void;
  openReplace: () => void;
  undo: () => void;
  redo: () => void;
  toggleComment: () => void;
  toggleBlockComment: () => void;
  duplicateLineDown: () => void;
  deleteLine: () => void;
  moveLineUp: () => void;
  moveLineDown: () => void;
  selectLine: () => void;
  selectNextMatch: () => void;
  selectAllMatches: () => void;
  foldAll: () => void;
  unfoldAll: () => void;
  jumpToPosition: (line: number, column: number) => void;
  getEditorSnapshot: () => EditorSnapshot | null;
  applyAgentEditorOp: (op: EditorOpRequestEvent) => EditorOpResult;
}

interface EditorProps {
  document: EditorDocument;
  openDocumentIds: readonly string[];
  theme: SutraTheme;
  options: EditorOptions;
  lspBridge?: LspEditorBridge;
  lspDiagnostics?: readonly LspDiagnosticItem[];
  lspSemanticTokens?: readonly LspSemanticToken[];
  debugBridge?: DebugEditorBridge;
  debugBreakpoints?: readonly DapBreakpointEntry[];
  debugActiveLine?: number | null;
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

function formatInsertWithIndent(
  raw: string,
  beforeCursorOnLine: string,
  lineIndent: string,
): string {
  const normalized = raw.replace(/\r\n/g, "\n");
  if (!normalized.includes("\n")) {
    if (
      beforeCursorOnLine === lineIndent &&
      lineIndent.length > 0 &&
      normalized.startsWith(lineIndent)
    ) {
      return normalized.slice(lineIndent.length);
    }
    return normalized;
  }
  const lines = normalized.split("\n");
  const tailNonEmpty = lines.slice(1).filter((l) => l.trim().length > 0);
  const firstLineAlreadyIndented =
    beforeCursorOnLine === lineIndent &&
    lineIndent.length > 0 &&
    Boolean(lines[0]?.startsWith(lineIndent));
  const tailAlreadyIndented =
    lineIndent.length > 0 &&
    tailNonEmpty.length > 0 &&
    tailNonEmpty.every((l) => l.startsWith(lineIndent));
  if (lineIndent.length === 0 || (firstLineAlreadyIndented && tailAlreadyIndented)) {
    const firstLine = firstLineAlreadyIndented
      ? (lines[0] ?? "").slice(lineIndent.length)
      : (lines[0] ?? "");
    return [firstLine, ...lines.slice(1)].join("\n");
  }
  const firstLine = firstLineAlreadyIndented
    ? (lines[0] ?? "").slice(lineIndent.length)
    : (lines[0] ?? "");
  return [
    firstLine,
    ...lines
      .slice(1)
      .map((l) => (l.trim().length > 0 ? `${lineIndent}${l}` : l)),
  ].join("\n");
}

function buildFailedEditorResult(
  op: EditorOpRequestEvent,
  error: string,
): EditorOpResult {
  return {
    ok: false,
    operationId: op.requestId,
    filePath: op.targetFilePath,
    relativePath: op.relativePath,
    documentId: op.targetDocumentId,
    newVersion: null,
    beforeContent: null,
    afterContent: null,
    linesAffected: 0,
    summary: `Rejected ${op.operation}`,
    error,
  };
}

function computeInitialSelection(
  state: EditorState,
  cursor: CursorPosition,
): EditorSelection {
  const lineNumber = Math.max(1, Math.min(cursor.line, state.doc.lines));
  const lineInfo = state.doc.line(lineNumber);
  const colOffset = Math.max(0, Math.min(cursor.column - 1, lineInfo.length));
  return EditorSelection.single(lineInfo.from + colOffset);
}

export const Editor = forwardRef<EditorHandle, EditorProps>(function Editor(
  {
    document,
    openDocumentIds,
    theme,
    options,
    lspBridge,
    lspDiagnostics = [],
    lspSemanticTokens = [],
    debugBridge,
    debugBreakpoints = [],
    debugActiveLine = null,
    onContentChange,
    onCursorChange,
    onScrollChange,
  },
  ref,
) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const activeDocIdRef = useRef<string>(document.id);
  const activeDocRef = useRef<EditorDocument>(document);
  activeDocRef.current = document;
  const activeRevisionRef = useRef<number>(document.externalRevision);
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

  const lspBridgeRef = useRef(lspBridge);
  lspBridgeRef.current = lspBridge;
  const debugBridgeRef = useRef(debugBridge);
  debugBridgeRef.current = debugBridge;

  const compartmentsRef = useRef({
    theme: new Compartment(),
    language: new Compartment(),
    readOnly: new Compartment(),
    tabSize: new Compartment(),
    indentUnit: new Compartment(),
    wordWrap: new Compartment(),
    lsp: new Compartment(),
    debug: new Compartment(),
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
      toggleBlockComment: () => {
        const view = viewRef.current;
        if (view) {
          toggleBlockComment(view);
          view.focus();
        }
      },
      duplicateLineDown: () => {
        const view = viewRef.current;
        if (view) {
          copyLineDown(view);
          view.focus();
        }
      },
      deleteLine: () => {
        const view = viewRef.current;
        if (view) {
          deleteLine(view);
          view.focus();
        }
      },
      moveLineUp: () => {
        const view = viewRef.current;
        if (view) {
          moveLineUp(view);
          view.focus();
        }
      },
      moveLineDown: () => {
        const view = viewRef.current;
        if (view) {
          moveLineDown(view);
          view.focus();
        }
      },
      selectLine: () => {
        const view = viewRef.current;
        if (view) {
          selectLine(view);
          view.focus();
        }
      },
      selectNextMatch: () => {
        const view = viewRef.current;
        if (view) {
          selectNextOccurrence(view);
          view.focus();
        }
      },
      selectAllMatches: () => {
        const view = viewRef.current;
        if (view) {
          selectSelectionMatches(view);
          view.focus();
        }
      },
      foldAll: () => {
        const view = viewRef.current;
        if (view) {
          foldAll(view);
          view.focus();
        }
      },
      unfoldAll: () => {
        const view = viewRef.current;
        if (view) {
          unfoldAll(view);
          view.focus();
        }
      },
      jumpToPosition: (line: number, column: number) => {
        const view = viewRef.current;
        if (!view) return;
        const lineNum = Math.max(1, Math.min(line, view.state.doc.lines));
        const info = view.state.doc.line(lineNum);
        const colOffset = Math.max(0, Math.min(column - 1, info.length));
        const pos = info.from + colOffset;
        view.dispatch({
          selection: EditorSelection.single(pos),
          effects: EditorView.scrollIntoView(pos, { y: "center" }),
        });
        view.focus();
      },
      getEditorSnapshot: () => {
        const view = viewRef.current;
        const doc = activeDocRef.current;
        if (!view || !doc) return null;
        const main = view.state.selection.main;
        const lineInfo = view.state.doc.lineAt(main.head);
        const selectedText =
          main.from !== main.to
            ? view.state.doc.sliceString(main.from, main.to)
            : "";
        return {
          documentId: doc.id,
          version: doc.editVersion ?? 0,
          filePath: doc.path,
          language: doc.language,
          isDirty: doc.isDirty,
          isReadOnly: doc.isReadOnly,
          content: view.state.doc.toString(),
          cursorLine: lineInfo.number,
          cursorColumn: main.head - lineInfo.from + 1,
          selectionStartOffset: main.from,
          selectionEndOffset: main.to,
          selectedText,
          hasSelection: main.from !== main.to,
        };
      },
      applyAgentEditorOp: (op: EditorOpRequestEvent): EditorOpResult => {
        const view = viewRef.current;
        const doc = activeDocRef.current;
        if (!view || !doc) {
          return buildFailedEditorResult(
            op,
            "Active editor instance is unavailable or disposed.",
          );
        }
        if (doc.isReadOnly || view.state.readOnly) {
          return buildFailedEditorResult(
            op,
            "Active editor buffer is read-only.",
          );
        }
        if (op.targetDocumentId && op.targetDocumentId !== activeDocIdRef.current) {
          return buildFailedEditorResult(
            op,
            "Active editor tab changed before edit could be applied.",
          );
        }
        if (op.targetFilePath) {
          if (
            !doc.path ||
            normalizePathKey(doc.path) !== normalizePathKey(op.targetFilePath)
          ) {
            return buildFailedEditorResult(
              op,
              "Target file path no longer matches active editor document.",
            );
          }
        }
        const currentVersion = doc.editVersion ?? 0;
        if (op.expectedVersion !== null && op.expectedVersion !== currentVersion) {
          return buildFailedEditorResult(
            op,
            "Active editor buffer changed concurrently; aborting stale modification.",
          );
        }

        const relLabel = op.relativePath ?? doc.name;
        const nextVersion = currentVersion + 1;

        if (op.operation === "insert_at_cursor") {
          const raw = op.content ?? "";
          if (!raw) {
            return buildFailedEditorResult(op, "Insertion content is empty.");
          }
          const head = view.state.selection.main.head;
          const lineInfo = view.state.doc.lineAt(head);
          const lineIndent = lineInfo.text.match(/^[ \t]*/)?.[0] ?? "";
          const beforeCursor = view.state.doc.sliceString(lineInfo.from, head);
          const insertText = formatInsertWithIndent(raw, beforeCursor, lineIndent);
          const nextCursor = head + insertText.length;

          view.dispatch({
            changes: { from: head, to: head, insert: insertText },
            selection: EditorSelection.cursor(nextCursor),
            effects: EditorView.scrollIntoView(nextCursor, { y: "nearest" }),
          });
          view.focus();

          const linesAffected = insertText.split("\n").length;
          return {
            ok: true,
            operationId: op.requestId,
            filePath: doc.path,
            relativePath: relLabel,
            documentId: doc.id,
            newVersion: nextVersion,
            beforeContent: "",
            afterContent: insertText,
            linesAffected,
            summary: `Inserted ${linesAffected} line(s) into ${relLabel} at ${lineInfo.number}:${head - lineInfo.from + 1}`,
            error: null,
          };
        }

        if (op.operation === "replace_selection") {
          const main = view.state.selection.main;
          if (main.from === main.to) {
            return buildFailedEditorResult(
              op,
              "No text is currently selected in the active editor buffer.",
            );
          }
          const currentSelected = view.state.doc.sliceString(main.from, main.to);
          if (op.targetText !== null && currentSelected !== op.targetText) {
            return buildFailedEditorResult(
              op,
              "Selection changed before replacement could apply.",
            );
          }
          const replacement = op.replacementText ?? op.content ?? "";
          const nextCursor = main.from + replacement.length;

          view.dispatch({
            changes: { from: main.from, to: main.to, insert: replacement },
            selection: EditorSelection.cursor(nextCursor),
            effects: EditorView.scrollIntoView(nextCursor, { y: "nearest" }),
          });
          view.focus();

          const linesAffected = Math.max(
            currentSelected.split("\n").length,
            replacement.split("\n").length,
          );
          return {
            ok: true,
            operationId: op.requestId,
            filePath: doc.path,
            relativePath: relLabel,
            documentId: doc.id,
            newVersion: nextVersion,
            beforeContent: currentSelected,
            afterContent: replacement,
            linesAffected,
            summary: `Replaced selection (${linesAffected} line(s)) in ${relLabel}`,
            error: null,
          };
        }

        if (op.operation === "edit_active_file") {
          const replacement = op.replacementText ?? op.content ?? "";
          let from = -1;
          let to = -1;
          let beforeSlice = "";

          if (op.targetText) {
            const fullText = view.state.doc.toString();
            const firstIdx = fullText.indexOf(op.targetText);
            if (firstIdx < 0) {
              return buildFailedEditorResult(
                op,
                "Target code snippet not found in active editor buffer.",
              );
            }
            const secondIdx = fullText.indexOf(op.targetText, firstIdx + 1);
            if (secondIdx >= 0) {
              return buildFailedEditorResult(
                op,
                "Target snippet matched multiple places in active editor buffer.",
              );
            }
            from = firstIdx;
            to = firstIdx + op.targetText.length;
            beforeSlice = op.targetText;
          } else if (op.startLine !== null && op.endLine !== null) {
            const totalLines = view.state.doc.lines;
            if (op.startLine < 1 || op.endLine < op.startLine || op.startLine > totalLines) {
              return buildFailedEditorResult(
                op,
                `Invalid line range ${op.startLine}..${op.endLine} for ${totalLines}-line buffer.`,
              );
            }
            const clampedEnd = Math.min(op.endLine, totalLines);
            from = view.state.doc.line(op.startLine).from;
            to = view.state.doc.line(clampedEnd).to;
            beforeSlice = view.state.doc.sliceString(from, to);
          } else {
            return buildFailedEditorResult(
              op,
              "edit_active_file requires either targetText or startLine/endLine.",
            );
          }

          const nextCursor = from + replacement.length;
          view.dispatch({
            changes: { from, to, insert: replacement },
            selection: EditorSelection.cursor(nextCursor),
            effects: EditorView.scrollIntoView(nextCursor, { y: "nearest" }),
          });
          view.focus();

          const linesAffected = Math.max(
            beforeSlice.split("\n").length,
            replacement.split("\n").length,
          );
          return {
            ok: true,
            operationId: op.requestId,
            filePath: doc.path,
            relativePath: relLabel,
            documentId: doc.id,
            newVersion: nextVersion,
            beforeContent: beforeSlice,
            afterContent: replacement,
            linesAffected,
            summary: `Edited active buffer ${relLabel} (${linesAffected} line(s) affected)`,
            error: null,
          };
        }

        return buildFailedEditorResult(
          op,
          `Unsupported editor operation '${op.operation}'.`,
        );
      },
    }),
    [],
  );

  const createDocumentState = (doc: EditorDocument): EditorState => {
    const c = compartmentsRef.current;
    const baseState = EditorState.create({
      doc: doc.content,
      extensions: [
        createBaseEditorExtensions(),
        c.theme.of(createSutraEditorTheme(theme)),
        c.language.of([]),
        c.readOnly.of(EditorState.readOnly.of(doc.isReadOnly)),
        c.tabSize.of(EditorState.tabSize.of(options.tabSize)),
        c.indentUnit.of(indentUnit.of(buildIndentString(options))),
        c.wordWrap.of(options.wordWrap ? EditorView.lineWrapping : []),
        c.lsp.of(
          lspBridgeRef.current
            ? createLspEditorExtensions(lspBridgeRef.current)
            : [],
        ),
        c.debug.of(
          debugBridgeRef.current
            ? createDebugEditorExtensions(debugBridgeRef.current)
            : [],
        ),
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

    if (doc.cursorPosition.line > 1 || doc.cursorPosition.column > 1) {
      return baseState.update({
        selection: computeInitialSelection(baseState, doc.cursorPosition),
      }).state;
    }

    return baseState;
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

  // Switch active document or apply external reload without recreating EditorView.
  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;

    const prevId = activeDocIdRef.current;
    const revisionChanged = activeRevisionRef.current !== document.externalRevision;

    if (prevId !== document.id || revisionChanged) {
      if (prevId !== document.id) {
        stateCacheRef.current.set(prevId, view.state);
        scrollCacheRef.current.set(prevId, {
          scrollTop: view.scrollDOM.scrollTop,
          scrollLeft: view.scrollDOM.scrollLeft,
        });
      }

      activeDocIdRef.current = document.id;
      activeRevisionRef.current = document.externalRevision;

      const cached = revisionChanged
        ? undefined
        : stateCacheRef.current.get(document.id);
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

  // Synchronize LSP diagnostics & semantic tokens for the active document.
  useEffect(() => {
    const view = viewRef.current;
    if (!view || activeDocIdRef.current !== document.id) return;
    if (view.state.field(lspDiagnosticsField, false) === undefined) return;
    view.dispatch({
      effects: [
        setLspDiagnosticsEffect.of([...lspDiagnostics]),
        setLspSemanticTokensEffect.of([...lspSemanticTokens]),
      ],
    });
  }, [document.id, lspDiagnostics, lspSemanticTokens]);

  // Synchronize DAP breakpoints & active paused execution line for the active document.
  useEffect(() => {
    const view = viewRef.current;
    if (!view || activeDocIdRef.current !== document.id) return;
    if (view.state.field(debugBreakpointsField, false) === undefined) return;
    if (view.state.field(debugActiveLineField, false) === undefined) return;
    view.dispatch({
      effects: [
        setDebugBreakpointsEffect.of([...debugBreakpoints]),
        setDebugActiveLineEffect.of(debugActiveLine),
      ],
    });
  }, [document.id, debugBreakpoints, debugActiveLine]);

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

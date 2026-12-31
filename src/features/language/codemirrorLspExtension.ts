import {
  autocompletion,
  snippet,
  type Completion,
  type CompletionContext,
  type CompletionResult,
} from "@codemirror/autocomplete";
import {
  Prec,
  RangeSet,
  RangeSetBuilder,
  StateEffect,
  StateField,
  type Extension,
  type Text,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  GutterMarker,
  gutter,
  hoverTooltip,
  keymap,
} from "@codemirror/view";
import type {
  LspCompletionItem,
  LspDiagnosticItem,
  LspGotoKind,
  LspPosition,
  LspRange,
  LspSemanticToken,
  LspTextEdit,
} from "@/services/language/languageTypes";

export interface LspEditorBridge {
  getDocumentRef: () => string;
  isLspReady: () => boolean;
  requestCompletion: (
    docRef: string,
    line: number,
    character: number,
    triggerChar: string | null,
  ) => Promise<LspCompletionItem[]>;
  requestHover: (
    docRef: string,
    line: number,
    character: number,
  ) => Promise<string | null>;
  cancelRequests: (docRef: string) => void;
  getDiagnosticsForDoc: (docRef: string) => LspDiagnosticItem[];
  onTriggerGoto: (kind: LspGotoKind, pos: LspPosition) => void;
  onTriggerReferences: (pos: LspPosition) => void;
  onTriggerRename: (pos: LspPosition) => void;
  onTriggerCodeActions: (range: LspRange) => void;
  onTriggerFormat: (range: LspRange | null) => void;
  onTriggerDocumentSymbols: () => void;
}

export const setLspDiagnosticsEffect =
  StateEffect.define<LspDiagnosticItem[]>();
export const setLspSemanticTokensEffect =
  StateEffect.define<LspSemanticToken[]>();

export function offsetToLspPosition(doc: Text, offset: number): LspPosition {
  const clamped = Math.max(0, Math.min(offset, doc.length));
  const line = doc.lineAt(clamped);
  return {
    line: line.number - 1,
    character: clamped - line.from,
  };
}

export function lspPositionToOffset(doc: Text, pos: LspPosition): number {
  const lineNum = Math.max(1, Math.min(pos.line + 1, doc.lines));
  const line = doc.line(lineNum);
  return Math.max(line.from, Math.min(line.from + pos.character, line.to));
}

export function applyLspTextEdits(
  content: string,
  edits: readonly LspTextEdit[],
): string {
  const lineStarts: number[] = [0];
  for (let i = 0; i < content.length; i++) {
    if (content[i] === "\n") {
      lineStarts.push(i + 1);
    }
  }

  const posToIndex = (pos: LspPosition): number => {
    const lineIdx = Math.max(0, Math.min(pos.line, lineStarts.length - 1));
    const start = lineStarts[lineIdx]!;
    const nextLineStart =
      lineIdx + 1 < lineStarts.length ? lineStarts[lineIdx + 1]! : content.length;
    const lineEnd =
      nextLineStart > start && content[nextLineStart - 1] === "\n"
        ? nextLineStart - 1
        : nextLineStart;
    return Math.min(start + pos.character, lineEnd);
  };

  const resolved = edits
    .map((e) => {
      const start = posToIndex(e.range.start);
      const end = Math.max(start, posToIndex(e.range.end));
      return { start, end, newText: e.newText };
    })
    .sort((a, b) => b.start - a.start || b.end - a.end);

  let next = content;
  for (const ed of resolved) {
    next = next.slice(0, ed.start) + ed.newText + next.slice(ed.end);
  }
  return next;
}

function diagnosticSeverityClass(sev: number): string {
  if (sev === 1) return "error";
  if (sev === 2) return "warning";
  if (sev === 3) return "info";
  return "hint";
}

class DiagnosticGutterMarker extends GutterMarker {
  constructor(private readonly severity: number) {
    super();
  }

  toDOM(): HTMLElement {
    const span = document.createElement("span");
    span.className = `sutra-cm-diag-gutter sutra-cm-diag-gutter--${diagnosticSeverityClass(this.severity)}`;
    span.textContent = this.severity === 1 ? "●" : this.severity === 2 ? "▲" : "·";
    return span;
  }
}

export const lspDiagnosticsField = StateField.define<LspDiagnosticItem[]>({
  create: () => [],
  update(value, tr) {
    for (const eff of tr.effects) {
      if (eff.is(setLspDiagnosticsEffect)) {
        return eff.value;
      }
    }
    return value;
  },
});

const lspDiagnosticDecorations = EditorView.decorations.compute(
  [lspDiagnosticsField],
  (state) => {
    const items = state.field(lspDiagnosticsField);
    if (items.length === 0) return Decoration.none;

    const specs: Array<{ from: number; to: number; sev: number }> = [];
    for (const d of items) {
      const from = lspPositionToOffset(state.doc, d.range.start);
      let to = lspPositionToOffset(state.doc, d.range.end);
      if (to <= from) {
        to = Math.min(state.doc.length, from + 1);
      }
      if (to > from) {
        specs.push({ from, to, sev: d.severity });
      }
    }
    specs.sort((a, b) => a.from - b.from || a.to - b.to);

    const builder = new RangeSetBuilder<Decoration>();
    for (const s of specs) {
      builder.add(
        s.from,
        s.to,
        Decoration.mark({
          class: `sutra-cm-diag sutra-cm-diag--${diagnosticSeverityClass(s.sev)}`,
        }),
      );
    }
    return builder.finish();
  },
);

const lspDiagnosticGutter = gutter({
  class: "cm-sutra-diag-gutter-col",
  markers(view) {
    const items = view.state.field(lspDiagnosticsField, false) ?? [];
    if (items.length === 0) return RangeSet.empty;

    const byLine = new Map<number, number>();
    for (const d of items) {
      const lineNo = Math.max(
        1,
        Math.min(d.range.start.line + 1, view.state.doc.lines),
      );
      const prev = byLine.get(lineNo);
      if (prev === undefined || d.severity < prev) {
        byLine.set(lineNo, d.severity);
      }
    }

    const builder = new RangeSetBuilder<GutterMarker>();
    const sortedLines = Array.from(byLine.keys()).sort((a, b) => a - b);
    for (const ln of sortedLines) {
      const from = view.state.doc.line(ln).from;
      builder.add(from, from, new DiagnosticGutterMarker(byLine.get(ln)!));
    }
    return builder.finish();
  },
});

export const lspSemanticTokensField = StateField.define<LspSemanticToken[]>({
  create: () => [],
  update(value, tr) {
    if (tr.docChanged) return [];
    for (const eff of tr.effects) {
      if (eff.is(setLspSemanticTokensEffect)) {
        return eff.value;
      }
    }
    return value;
  },
});

const lspSemanticDecorations = EditorView.decorations.compute(
  [lspSemanticTokensField],
  (state) => {
    const tokens = state.field(lspSemanticTokensField);
    if (tokens.length === 0) return Decoration.none;

    const specs: Array<{ from: number; to: number; tokenType: string }> = [];
    for (const tok of tokens) {
      if (tok.line + 1 > state.doc.lines) continue;
      const lineInfo = state.doc.line(tok.line + 1);
      const from = Math.min(lineInfo.from + tok.startChar, lineInfo.to);
      const to = Math.min(from + tok.length, lineInfo.to);
      if (to > from) {
        specs.push({ from, to, tokenType: tok.tokenType });
      }
    }
    specs.sort((a, b) => a.from - b.from || a.to - b.to);

    const builder = new RangeSetBuilder<Decoration>();
    for (const s of specs) {
      builder.add(
        s.from,
        s.to,
        Decoration.mark({
          class: `sutra-cm-sem-${s.tokenType.replace(/[^a-zA-Z0-9_-]/g, "")}`,
        }),
      );
    }
    return builder.finish();
  },
);

function mapLspCompletionKind(kind: number | null): string | undefined {
  switch (kind) {
    case 2:
    case 3:
    case 4:
      return "function";
    case 5:
    case 6:
    case 10:
    case 21:
      return "variable";
    case 7:
    case 22:
      return "class";
    case 8:
    case 25:
      return "interface";
    case 9:
      return "namespace";
    case 13:
    case 20:
      return "enum";
    case 14:
      return "keyword";
    case 15:
      return "text";
    case 1:
      return "text";
    case 12:
      return "constant";
    default:
      return "property";
  }
}

function normalizeLspSnippet(raw: string): string {
  // Convert trailing $0 placeholder into CodeMirror snippet final cursor ${}
  return raw.replace(/\$\{0(?::([^}]*))?\}/g, "$0").replace(/\$0\b/g, "${}");
}

export function createLspEditorExtensions(bridge: LspEditorBridge): Extension {
  const completionSource = async (
    context: CompletionContext,
  ): Promise<CompletionResult | null> => {
    if (!bridge.isLspReady()) return null;

    const word = context.matchBefore(/[\w$]+/);
    const charBefore =
      context.pos > 0 ? context.state.sliceDoc(context.pos - 1, context.pos) : "";
    const isTriggerChar = charBefore === "." || charBefore === ":";
    if (!context.explicit && !word && !isTriggerChar) {
      return null;
    }

    const docRef = bridge.getDocumentRef();
    const lspPos = offsetToLspPosition(context.state.doc, context.pos);

    if (context.aborted) return null;
    context.addEventListener("abort", () => {
      bridge.cancelRequests(docRef);
    });

    let items: LspCompletionItem[];
    try {
      items = await bridge.requestCompletion(
        docRef,
        lspPos.line,
        lspPos.character,
        isTriggerChar ? charBefore : null,
      );
    } catch {
      return null;
    }
    if (context.aborted || items.length === 0) return null;

    const options: Completion[] = items.map((item) => {
      const insertText = item.insertText ?? item.label;
      const isSnippet = item.insertTextFormat === 2 && insertText.includes("$");
      return {
        label: item.label,
        type: mapLspCompletionKind(item.kind),
        detail: item.detail ?? undefined,
        info: item.documentation ?? undefined,
        apply: isSnippet ? snippet(normalizeLspSnippet(insertText)) : insertText,
      };
    });

    return {
      from: word ? word.from : context.pos,
      options,
      filter: true,
    };
  };

  const hoverExtension = hoverTooltip(async (view, pos) => {
    const docRef = bridge.getDocumentRef();
    const lspPos = offsetToLspPosition(view.state.doc, pos);

    const localDiags = bridge.getDiagnosticsForDoc(docRef).filter((d) => {
      const from = lspPositionToOffset(view.state.doc, d.range.start);
      const to = lspPositionToOffset(view.state.doc, d.range.end);
      return pos >= from && pos <= Math.max(from + 1, to);
    });

    let hoverText: string | null = null;
    if (bridge.isLspReady()) {
      try {
        hoverText = await bridge.requestHover(
          docRef,
          lspPos.line,
          lspPos.character,
        );
      } catch {
        hoverText = null;
      }
    }

    if (!hoverText && localDiags.length === 0) {
      return null;
    }

    return {
      pos,
      above: true,
      create() {
        const dom = document.createElement("div");
        dom.className = "sutra-lsp-hover-tooltip";

        for (const diag of localDiags) {
          const row = document.createElement("div");
          row.className = `sutra-lsp-hover-diag is-${diagnosticSeverityClass(diag.severity)}`;
          row.textContent = diag.source
            ? `[${diag.source}] ${diag.message}`
            : diag.message;
          dom.appendChild(row);
        }

        if (hoverText) {
          const pre = document.createElement("pre");
          pre.className = "sutra-lsp-hover-content";
          pre.textContent = hoverText;
          dom.appendChild(pre);
        }

        return { dom };
      },
    };
  });

  const lspKeymap = Prec.high(
    keymap.of([
      {
        key: "F12",
        run: (view) => {
          bridge.onTriggerGoto(
            "definition",
            offsetToLspPosition(view.state.doc, view.state.selection.main.head),
          );
          return true;
        },
      },
      {
        key: "Shift-F12",
        run: (view) => {
          bridge.onTriggerReferences(
            offsetToLspPosition(view.state.doc, view.state.selection.main.head),
          );
          return true;
        },
      },
      {
        key: "F2",
        run: (view) => {
          bridge.onTriggerRename(
            offsetToLspPosition(view.state.doc, view.state.selection.main.head),
          );
          return true;
        },
      },
      {
        key: "Mod-.",
        run: (view) => {
          const sel = view.state.selection.main;
          bridge.onTriggerCodeActions({
            start: offsetToLspPosition(view.state.doc, sel.from),
            end: offsetToLspPosition(view.state.doc, sel.to),
          });
          return true;
        },
      },
      {
        key: "Shift-Alt-f",
        run: (view) => {
          const sel = view.state.selection.main;
          const range = sel.empty
            ? null
            : {
                start: offsetToLspPosition(view.state.doc, sel.from),
                end: offsetToLspPosition(view.state.doc, sel.to),
              };
          bridge.onTriggerFormat(range);
          return true;
        },
      },
      {
        key: "Mod-Shift-o",
        run: () => {
          bridge.onTriggerDocumentSymbols();
          return true;
        },
      },
    ]),
  );

  return [
    lspDiagnosticsField,
    lspDiagnosticDecorations,
    lspDiagnosticGutter,
    lspSemanticTokensField,
    lspSemanticDecorations,
    autocompletion({
      override: [completionSource],
      activateOnTyping: true,
    }),
    hoverExtension,
    lspKeymap,
  ];
}

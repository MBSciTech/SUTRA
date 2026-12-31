import { Compartment, EditorState, RangeSetBuilder } from "@codemirror/state";
import { Decoration, EditorView } from "@codemirror/view";
import {
  forwardRef,
  useEffect,
  useImperativeHandle,
  useRef,
} from "react";
import { createBaseEditorExtensions } from "@/features/editor/extensions/createBaseExtensions";
import { loadLanguageExtension } from "@/features/editor/languages/languageRegistry";
import { createSutraEditorTheme } from "@/features/editor/themes/codemirrorTheme";
import type { SutraTheme } from "@/services/settings/themeService";

export type LineHighlightTone = "add" | "del" | "conflict";

export interface HighlightedLineSpec {
  line: number; // 1-based line number
  tone: LineHighlightTone;
}

export interface CodeMirrorPaneHandle {
  scrollTo: (top: number, left: number) => void;
  scrollToLine: (lineNumber: number) => void;
}

interface CodeMirrorPaneProps {
  value: string;
  languageId: string;
  theme: SutraTheme;
  readOnly?: boolean;
  highlightLines?: HighlightedLineSpec[];
  ariaLabel?: string;
  onChange?: (next: string) => void;
  onScroll?: (top: number, left: number) => void;
}

function buildLineHighlightDecoration(
  doc: EditorState["doc"],
  highlights: HighlightedLineSpec[],
) {
  const builder = new RangeSetBuilder<Decoration>();
  const sorted = [...highlights]
    .filter((h) => h.line >= 1 && h.line <= doc.lines)
    .sort((a, b) => a.line - b.line);

  let lastFrom = -1;
  for (const item of sorted) {
    const lineInfo = doc.line(item.line);
    if (lineInfo.from === lastFrom) continue;
    lastFrom = lineInfo.from;
    builder.add(
      lineInfo.from,
      lineInfo.from,
      Decoration.line({
        class: `sutra-cm-line--${item.tone}`,
      }),
    );
  }
  return builder.finish();
}

export const CodeMirrorPane = forwardRef<
  CodeMirrorPaneHandle,
  CodeMirrorPaneProps
>(function CodeMirrorPane(
  {
    value,
    languageId,
    theme,
    readOnly = true,
    highlightLines = [],
    ariaLabel = "Code viewer",
    onChange,
    onScroll,
  },
  ref,
) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const viewRef = useRef<EditorView | null>(null);
  const suppressChangeRef = useRef(false);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const onScrollRef = useRef(onScroll);
  onScrollRef.current = onScroll;

  const compartmentsRef = useRef({
    theme: new Compartment(),
    language: new Compartment(),
    readOnly: new Compartment(),
    highlights: new Compartment(),
  });

  useImperativeHandle(
    ref,
    () => ({
      scrollTo: (top: number, left: number) => {
        const scroller = viewRef.current?.scrollDOM;
        if (!scroller) return;
        scroller.scrollTop = top;
        scroller.scrollLeft = left;
      },
      scrollToLine: (lineNumber: number) => {
        const view = viewRef.current;
        if (!view) return;
        const clamped = Math.min(Math.max(lineNumber, 1), view.state.doc.lines);
        const pos = view.state.doc.line(clamped).from;
        view.dispatch({
          effects: EditorView.scrollIntoView(pos, { y: "center" }),
        });
      },
    }),
    [],
  );

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const { theme: themeComp, language: langComp, readOnly: roComp, highlights: hlComp } =
      compartmentsRef.current;

    const state = EditorState.create({
      doc: value,
      extensions: [
        ...createBaseEditorExtensions(),
        themeComp.of(createSutraEditorTheme(theme)),
        langComp.of([]),
        roComp.of([
          EditorState.readOnly.of(readOnly),
          EditorView.editable.of(!readOnly),
        ]),
        hlComp.of([]),
        EditorView.contentAttributes.of({ "aria-label": ariaLabel }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged && !suppressChangeRef.current) {
            onChangeRef.current?.(update.state.doc.toString());
          }
        }),
      ],
    });

    const view = new EditorView({ state, parent: host });
    viewRef.current = view;

    const handleScroll = () => {
      onScrollRef.current?.(view.scrollDOM.scrollTop, view.scrollDOM.scrollLeft);
    };
    view.scrollDOM.addEventListener("scroll", handleScroll, { passive: true });

    return () => {
      view.scrollDOM.removeEventListener("scroll", handleScroll);
      view.destroy();
      viewRef.current = null;
    };
    // Theme/language/readOnly/value/highlights update dynamically via Compartments and dispatch.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = view.state.doc.toString();
    if (current !== value) {
      suppressChangeRef.current = true;
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: value },
      });
      suppressChangeRef.current = false;
    }
  }, [value]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: compartmentsRef.current.theme.reconfigure(
        createSutraEditorTheme(theme),
      ),
    });
  }, [theme]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    view.dispatch({
      effects: compartmentsRef.current.readOnly.reconfigure([
        EditorState.readOnly.of(readOnly),
        EditorView.editable.of(!readOnly),
      ]),
    });
  }, [readOnly]);

  useEffect(() => {
    let active = true;
    loadLanguageExtension(languageId)
      .then((ext) => {
        if (!active || !viewRef.current) return;
        viewRef.current.dispatch({
          effects: compartmentsRef.current.language.reconfigure(ext),
        });
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [languageId]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const deco = buildLineHighlightDecoration(view.state.doc, highlightLines);
    view.dispatch({
      effects: compartmentsRef.current.highlights.reconfigure(
        EditorView.decorations.of(deco),
      ),
    });
  }, [highlightLines, value]);

  return <div ref={hostRef} className="sutra-cm-pane-host" />;
});

import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import type { SutraTheme } from "@/services/settings/themeService";

const sutraHighlightStyle = HighlightStyle.define([
  {
    tag: [t.keyword, t.modifier, t.operatorKeyword, t.definitionKeyword],
    color: "var(--sutra-syntax-keyword)",
  },
  {
    tag: [t.controlKeyword, t.moduleKeyword],
    color: "var(--sutra-syntax-control)",
  },
  {
    tag: [t.operator, t.compareOperator, t.logicOperator, t.arithmeticOperator],
    color: "var(--sutra-syntax-operator)",
  },
  {
    tag: [t.string, t.special(t.string), t.regexp],
    color: "var(--sutra-syntax-string)",
  },
  {
    tag: [t.number, t.integer, t.float],
    color: "var(--sutra-syntax-number)",
  },
  {
    tag: [t.bool, t.null, t.atom, t.constant(t.name)],
    color: "var(--sutra-syntax-constant)",
  },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName],
    color: "var(--sutra-syntax-function)",
  },
  {
    tag: [t.typeName, t.className, t.namespace, t.labelName],
    color: "var(--sutra-syntax-type)",
  },
  {
    tag: [t.variableName, t.definition(t.variableName)],
    color: "var(--sutra-syntax-variable)",
  },
  {
    tag: [t.propertyName, t.definition(t.propertyName)],
    color: "var(--sutra-syntax-property)",
  },
  {
    tag: [t.comment, t.lineComment, t.blockComment, t.docComment],
    color: "var(--sutra-syntax-comment)",
    fontStyle: "italic",
  },
  {
    tag: [t.tagName, t.angleBracket],
    color: "var(--sutra-syntax-tag)",
  },
  {
    tag: [t.attributeName, t.attributeValue],
    color: "var(--sutra-syntax-attribute)",
  },
  {
    tag: [t.punctuation, t.separator, t.bracket, t.brace, t.paren],
    color: "var(--sutra-syntax-punctuation)",
  },
  {
    tag: [t.heading, t.strong],
    color: "var(--sutra-syntax-keyword)",
    fontWeight: "600",
  },
  {
    tag: [t.emphasis],
    fontStyle: "italic",
  },
  {
    tag: [t.link, t.url],
    color: "var(--sutra-syntax-function)",
    textDecoration: "underline",
  },
  {
    tag: t.invalid,
    color: "var(--sutra-syntax-invalid)",
    textDecoration: "underline wavy",
  },
]);

/**
 * Builds the CodeMirror 6 theme bound directly to SUTRA's CSS design tokens so
 * switching between SUTRA Light and SUTRA Dark updates the editor atomically.
 */
export function createSutraEditorTheme(theme: SutraTheme): Extension {
  const editorChrome = EditorView.theme(
    {
      "&": {
        height: "100%",
        backgroundColor: "var(--sutra-editor-bg)",
        color: "var(--sutra-text-primary)",
        fontFamily: "var(--sutra-font-mono)",
        fontSize: "var(--sutra-editor-font-size)",
        letterSpacing: "var(--sutra-editor-letter-spacing)",
      },
      "&.cm-focused": {
        outline: "none",
      },
      ".cm-scroller": {
        overflow: "auto",
        fontFamily: "var(--sutra-font-mono)",
        lineHeight: "var(--sutra-editor-line-height)",
      },
      ".cm-content": {
        padding: "12px 0 48px",
        caretColor: "var(--sutra-editor-cursor)",
      },
      ".cm-line": {
        padding: "0 16px 0 8px",
      },
      ".cm-cursor, .cm-dropCursor": {
        borderLeftColor: "var(--sutra-editor-cursor)",
        borderLeftWidth: "2px",
      },
      "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection":
        {
          backgroundColor: "var(--sutra-editor-selection)",
        },
      ".cm-selectionMatch": {
        backgroundColor: "var(--sutra-editor-selection-match)",
        borderRadius: "2px",
      },
      ".cm-activeLine": {
        backgroundColor: "var(--sutra-editor-active-line)",
      },
      ".cm-gutters": {
        backgroundColor: "var(--sutra-editor-gutter-bg)",
        color: "var(--sutra-editor-gutter-text)",
        borderRight: "1px solid var(--sutra-border-subtle)",
        paddingRight: "4px",
        userSelect: "none",
      },
      ".cm-lineNumbers .cm-gutterElement": {
        minWidth: "44px",
        padding: "0 10px 0 12px",
        fontSize: "0.88em",
      },
      ".cm-activeLineGutter": {
        backgroundColor: "transparent",
        color: "var(--sutra-editor-gutter-active)",
        fontWeight: "600",
      },
      ".cm-foldGutter .cm-gutterElement": {
        padding: "0 4px",
        color: "var(--sutra-text-muted)",
        cursor: "pointer",
      },
      ".cm-foldGutter .cm-gutterElement:hover": {
        color: "var(--sutra-text-primary)",
      },
      ".cm-foldPlaceholder": {
        backgroundColor: "var(--sutra-editor-fold-bg)",
        border: "1px solid var(--sutra-border-subtle)",
        color: "var(--sutra-text-secondary)",
        borderRadius: "4px",
        padding: "0 6px",
        margin: "0 3px",
      },
      "&.cm-focused .cm-matchingBracket, &.cm-focused .cm-nonmatchingBracket": {
        backgroundColor: "var(--sutra-editor-bracket-bg)",
        outline: "1px solid var(--sutra-editor-bracket-border)",
        borderRadius: "2px",
      },
      ".cm-panels": {
        backgroundColor: "var(--sutra-editor-panel-bg)",
        color: "var(--sutra-text-primary)",
        borderColor: "var(--sutra-border-subtle)",
      },
      ".cm-panels.cm-panels-top": {
        borderBottom: "1px solid var(--sutra-border-subtle)",
      },
      ".cm-search": {
        display: "flex",
        flexWrap: "wrap",
        alignItems: "center",
        gap: "6px",
        padding: "8px 14px",
        fontFamily: "var(--sutra-font-sans)",
        fontSize: "12.5px",
      },
      ".cm-search input.cm-textfield": {
        backgroundColor: "var(--sutra-bg-surface)",
        color: "var(--sutra-text-primary)",
        border: "1px solid var(--sutra-border-strong)",
        borderRadius: "var(--sutra-radius-xs)",
        padding: "4px 8px",
        fontFamily: "var(--sutra-font-mono)",
        fontSize: "12px",
        outline: "none",
      },
      ".cm-search input.cm-textfield:focus": {
        borderColor: "var(--sutra-accent)",
      },
      ".cm-search button.cm-button": {
        backgroundImage: "none",
        backgroundColor: "var(--sutra-bg-surface)",
        color: "var(--sutra-text-secondary)",
        border: "1px solid var(--sutra-border-subtle)",
        borderRadius: "var(--sutra-radius-xs)",
        padding: "3px 9px",
        fontSize: "12px",
        cursor: "pointer",
      },
      ".cm-search button.cm-button:hover": {
        backgroundColor: "var(--sutra-bg-hover)",
        color: "var(--sutra-text-primary)",
        borderColor: "var(--sutra-border-strong)",
      },
      ".cm-search label": {
        display: "inline-flex",
        alignItems: "center",
        gap: "4px",
        color: "var(--sutra-text-secondary)",
        fontSize: "12px",
      },
      ".cm-search button[name='close']": {
        marginLeft: "auto",
        color: "var(--sutra-text-muted)",
        cursor: "pointer",
      },
    },
    { dark: theme === "dark" },
  );

  return [editorChrome, syntaxHighlighting(sutraHighlightStyle)];
}

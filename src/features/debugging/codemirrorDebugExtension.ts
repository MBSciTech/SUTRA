import {
  RangeSet,
  RangeSetBuilder,
  StateEffect,
  StateField,
  type Extension,
} from "@codemirror/state";
import {
  Decoration,
  type DecorationSet,
  EditorView,
  GutterMarker,
  gutter,
} from "@codemirror/view";
import type { DapBreakpointEntry } from "@/services/debugging/dapTypes";

export interface DebugEditorBridge {
  onToggleBreakpoint: (lineNumber: number) => void;
}

export const setDebugBreakpointsEffect =
  StateEffect.define<readonly DapBreakpointEntry[]>();

export const setDebugActiveLineEffect = StateEffect.define<number | null>();

class BreakpointGutterMarker extends GutterMarker {
  readonly verified: boolean;
  readonly enabled: boolean;

  constructor(verified: boolean, enabled: boolean) {
    super();
    this.verified = verified;
    this.enabled = enabled;
  }

  override toDOM(): HTMLElement {
    const el = document.createElement("span");
    el.className = `sutra-debug-bp-dot ${
      !this.enabled
        ? "is-disabled"
        : this.verified
          ? "is-verified"
          : "is-unverified"
    }`;
    el.setAttribute("aria-label", "Breakpoint");
    return el;
  }

  override eq(other: GutterMarker): boolean {
    return (
      other instanceof BreakpointGutterMarker &&
      other.verified === this.verified &&
      other.enabled === this.enabled
    );
  }
}

export const debugBreakpointsField = StateField.define<RangeSet<GutterMarker>>({
  create() {
    return RangeSet.empty;
  },
  update(markers, tr) {
    markers = markers.map(tr.changes);
    for (const eff of tr.effects) {
      if (eff.is(setDebugBreakpointsEffect)) {
        const builder = new RangeSetBuilder<GutterMarker>();
        const sorted = [...eff.value].sort((a, b) => a.line - b.line);
        const seen = new Set<number>();
        for (const bp of sorted) {
          if (bp.line < 1 || bp.line > tr.state.doc.lines || seen.has(bp.line)) {
            continue;
          }
          seen.add(bp.line);
          const lineInfo = tr.state.doc.line(bp.line);
          builder.add(
            lineInfo.from,
            lineInfo.from,
            new BreakpointGutterMarker(bp.verified, bp.enabled),
          );
        }
        markers = builder.finish();
      }
    }
    return markers;
  },
});

const activeDebugLineDecoration = Decoration.line({
  attributes: { class: "sutra-debug-active-line" },
});

export const debugActiveLineField = StateField.define<DecorationSet>({
  create() {
    return Decoration.none;
  },
  update(decos, tr) {
    decos = decos.map(tr.changes);
    for (const eff of tr.effects) {
      if (eff.is(setDebugActiveLineEffect)) {
        if (
          eff.value === null ||
          eff.value < 1 ||
          eff.value > tr.state.doc.lines
        ) {
          decos = Decoration.none;
        } else {
          const lineInfo = tr.state.doc.line(eff.value);
          decos = Decoration.set([activeDebugLineDecoration.range(lineInfo.from)]);
        }
      }
    }
    return decos;
  },
  provide: (field) => EditorView.decorations.from(field),
});

export function createDebugEditorExtensions(
  bridge: DebugEditorBridge,
): Extension[] {
  return [
    debugBreakpointsField,
    debugActiveLineField,
    gutter({
      class: "sutra-debug-gutter",
      markers: (view) => view.state.field(debugBreakpointsField),
      initialSpacer: () => new BreakpointGutterMarker(true, true),
      domEventHandlers: {
        mousedown(view, line) {
          const lineNumber = view.state.doc.lineAt(line.from).number;
          bridge.onToggleBreakpoint(lineNumber);
          return true;
        },
      },
    }),
  ];
}

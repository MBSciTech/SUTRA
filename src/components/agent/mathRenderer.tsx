import { Check, Copy } from "lucide-react";
import { Fragment, useState, type ReactNode } from "react";

// Symbol lookup tables for standard LaTeX math commands.
const GREEK_SYMBOLS: Record<string, string> = {
  alpha: "\u03B1",
  beta: "\u03B2",
  gamma: "\u03B3",
  delta: "\u03B4",
  epsilon: "\u03B5",
  varepsilon: "\u03F5",
  zeta: "\u03B6",
  eta: "\u03B7",
  theta: "\u03B8",
  vartheta: "\u03D1",
  iota: "\u03B9",
  kappa: "\u03BA",
  lambda: "\u03BB",
  mu: "\u03BC",
  nu: "\u03BD",
  xi: "\u03BE",
  pi: "\u03C0",
  varpi: "\u03D6",
  rho: "\u03C1",
  varrho: "\u03F1",
  sigma: "\u03C3",
  varsigma: "\u03C2",
  tau: "\u03C4",
  upsilon: "\u03C5",
  phi: "\u03C6",
  varphi: "\u03D5",
  chi: "\u03C7",
  psi: "\u03C8",
  omega: "\u03C9",
  Gamma: "\u0393",
  Delta: "\u0394",
  Theta: "\u0398",
  Lambda: "\u039B",
  Xi: "\u039E",
  Pi: "\u03A0",
  Sigma: "\u03A3",
  Upsilon: "\u03A5",
  Phi: "\u03A6",
  Psi: "\u03A8",
  Omega: "\u03A9",
};

const RELATION_AND_OP_SYMBOLS: Record<string, string> = {
  // Binary & unary operators
  pm: "\u00B1",
  mp: "\u2213",
  times: "\u00D7",
  div: "\u00F7",
  cdot: "\u22C5",
  ast: "\u2217",
  star: "\u22C6",
  circ: "\u2218",
  bullet: "\u2219",
  oplus: "\u2295",
  ominus: "\u2296",
  otimes: "\u2297",
  oslash: "\u2298",
  odot: "\u2299",
  wedge: "\u2227",
  land: "\u2227",
  vee: "\u2228",
  lor: "\u2228",
  neg: "\u00AC",
  lnot: "\u00AC",
  cap: "\u2229",
  cup: "\u222A",
  setminus: "\u2216",
  // Relations
  le: "\u2264",
  leq: "\u2264",
  ge: "\u2265",
  geq: "\u2265",
  ne: "\u2260",
  neq: "\u2260",
  approx: "\u2248",
  equiv: "\u2261",
  sim: "\u223C",
  simeq: "\u2243",
  cong: "\u2245",
  propto: "\u221D",
  ll: "\u226A",
  gg: "\u226B",
  prec: "\u227A",
  succ: "\u227B",
  preceq: "\u2AAF",
  succeq: "\u2AB0",
  perp: "\u22A5",
  parallel: "\u2225",
  mid: "\u2223",
  // Set & logic
  in: "\u2208",
  notin: "\u2209",
  ni: "\u220B",
  subset: "\u2282",
  subseteq: "\u2286",
  supset: "\u2283",
  supseteq: "\u2287",
  nsubseteq: "\u2288",
  emptyset: "\u2205",
  varnothing: "\u2205",
  forall: "\u2200",
  exists: "\u2203",
  nexists: "\u2204",
  therefore: "\u2234",
  because: "\u2235",
  vdash: "\u22A2",
  models: "\u22A8",
  // Arrows
  to: "\u2192",
  rightarrow: "\u2192",
  leftarrow: "\u2190",
  gets: "\u2190",
  leftrightarrow: "\u2194",
  Rightarrow: "\u21D2",
  implies: "\u21D2",
  Leftarrow: "\u21D0",
  Leftrightarrow: "\u21D4",
  iff: "\u21D4",
  mapsto: "\u21A6",
  longrightarrow: "\u27F6",
  longleftarrow: "\u27F5",
  uparrow: "\u2191",
  downarrow: "\u2193",
  // Calculus & special symbols
  infty: "\u221E",
  partial: "\u2202",
  nabla: "\u2207",
  hbar: "\u210F",
  ell: "\u2113",
  Re: "\u211C",
  Im: "\u2111",
  aleph: "\u2135",
  wp: "\u2118",
  angle: "\u2220",
  triangle: "\u25B3",
  square: "\u25A1",
  degree: "\u00B0",
  prime: "\u2032",
  dots: "\u2026",
  ldots: "\u2026",
  cdots: "\u22EF",
  vdots: "\u22EE",
  ddots: "\u22F1",
  langle: "\u27E8",
  rangle: "\u27E9",
  lceil: "\u2308",
  rceil: "\u2309",
  lfloor: "\u230A",
  rfloor: "\u230B",
  Vert: "\u2016",
  backslash: "\\",
  colon: ":",
};

const UNSPACED_SYMBOLS = new Set([
  "infty",
  "partial",
  "nabla",
  "hbar",
  "ell",
  "Re",
  "Im",
  "aleph",
  "wp",
  "angle",
  "triangle",
  "square",
  "degree",
  "prime",
  "dots",
  "ldots",
  "cdots",
  "vdots",
  "ddots",
  "langle",
  "rangle",
  "lceil",
  "rceil",
  "lfloor",
  "rfloor",
  "emptyset",
  "varnothing",
]);

const BLACKBOARD_BOLD: Record<string, string> = {
  R: "\u211D",
  C: "\u2102",
  N: "\u2115",
  Z: "\u2124",
  Q: "\u211A",
  H: "\u210D",
  P: "\u2119",
  E: "\uD835\uDD3C",
  F: "\uD835\uDD3D",
  "1": "\uD835\uDFD9",
};

const MATH_CALLIGRAPHIC: Record<string, string> = {
  L: "\u2112",
  F: "\u2131",
  H: "\u210B",
  O: "\uD835\uDCA6",
  N: "\uD835\uDCA9",
  P: "\uD835\uDCAB",
  D: "\uD835\uDC9F",
  B: "\u212C",
  E: "\u2130",
  M: "\u2133",
  R: "\u211B",
};

const NAMED_FUNCTIONS = new Set([
  "sin",
  "cos",
  "tan",
  "cot",
  "sec",
  "csc",
  "arcsin",
  "arccos",
  "arctan",
  "sinh",
  "cosh",
  "tanh",
  "coth",
  "log",
  "ln",
  "lg",
  "exp",
  "det",
  "dim",
  "ker",
  "deg",
  "gcd",
  "lcm",
  "hom",
  "arg",
  "Pr",
  "tr",
  "rank",
  "mod",
  "bmod",
]);

const BIG_OPERATORS: Record<string, { symbol: string; isWord?: boolean }> = {
  sum: { symbol: "\u2211" },
  prod: { symbol: "\u220F" },
  coprod: { symbol: "\u2210" },
  int: { symbol: "\u222B" },
  iint: { symbol: "\u222C" },
  iiint: { symbol: "\u222D" },
  oint: { symbol: "\u222E" },
  bigcup: { symbol: "\u22C3" },
  bigcap: { symbol: "\u22C2" },
  bigoplus: { symbol: "\u2A01" },
  bigotimes: { symbol: "\u2A02" },
  bigvee: { symbol: "\u22C1" },
  bigwedge: { symbol: "\u22C0" },
  lim: { symbol: "lim", isWord: true },
  limsup: { symbol: "lim sup", isWord: true },
  liminf: { symbol: "lim inf", isWord: true },
  sup: { symbol: "sup", isWord: true },
  inf: { symbol: "inf", isWord: true },
  max: { symbol: "max", isWord: true },
  min: { symbol: "min", isWord: true },
  argmax: { symbol: "arg max", isWord: true },
  argmin: { symbol: "arg min", isWord: true },
};

const SPACING_TOKENS: Record<string, string> = {
  ",": "\u2009",
  ":": "\u205F",
  ";": "\u2004",
  " ": "\u00A0",
  quad: "\u2001",
  qquad: "\u2001\u2001",
  "!": "",
};

type MathNode =
  | { kind: "group"; children: MathNode[] }
  | { kind: "ident"; value: string }
  | { kind: "number"; value: string }
  | { kind: "op"; value: string; spaced?: boolean }
  | { kind: "symbol"; value: string }
  | { kind: "opname"; value: string }
  | { kind: "text"; value: string; variant?: "normal" | "bold" | "italic" | "cal" }
  | { kind: "space"; width: string }
  | { kind: "frac"; num: MathNode; den: MathNode; binom?: boolean }
  | { kind: "sqrt"; radicand: MathNode; index?: MathNode }
  | { kind: "scripts"; base: MathNode; sub?: MathNode; sup?: MathNode }
  | { kind: "bigop"; op: string; isWord?: boolean; sub?: MathNode; sup?: MathNode }
  | { kind: "accent"; kindName: string; base: MathNode }
  | { kind: "delimited"; left: string; right: string; body: MathNode }
  | { kind: "matrix"; env: string; rows: MathNode[][] };

interface Token {
  type: "cmd" | "char" | "lbrace" | "rbrace" | "lbrack" | "rbrack" | "sup" | "sub" | "amp" | "newline" | "space";
  value: string;
}

function tokenizeTex(input: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  const len = input.length;

  while (i < len) {
    const ch = input[i] ?? "";

    if (ch === " " || ch === "\t" || ch === "\r" || ch === "\n") {
      while (i < len) {
        const w = input[i] ?? "";
        if (w !== " " && w !== "\t" && w !== "\r" && w !== "\n") break;
        i++;
      }
      tokens.push({ type: "space", value: " " });
      continue;
    }

    if (ch === "\\") {
      const next = input[i + 1] ?? "";
      if (next === "\\") {
        tokens.push({ type: "newline", value: "\\\\" });
        i += 2;
        continue;
      }
      if (next && /[a-zA-Z]/.test(next)) {
        let j = i + 1;
        while (j < len && /[a-zA-Z]/.test(input[j] ?? "")) {
          j++;
        }
        tokens.push({ type: "cmd", value: input.slice(i + 1, j) });
        i = j;
        continue;
      }
      if (next) {
        tokens.push({ type: "cmd", value: next });
        i += 2;
        continue;
      }
      i++;
      continue;
    }

    if (ch === "{") {
      tokens.push({ type: "lbrace", value: "{" });
    } else if (ch === "}") {
      tokens.push({ type: "rbrace", value: "}" });
    } else if (ch === "[") {
      tokens.push({ type: "lbrack", value: "[" });
    } else if (ch === "]") {
      tokens.push({ type: "rbrack", value: "]" });
    } else if (ch === "^") {
      tokens.push({ type: "sup", value: "^" });
    } else if (ch === "_") {
      tokens.push({ type: "sub", value: "_" });
    } else if (ch === "&") {
      tokens.push({ type: "amp", value: "&" });
    } else {
      tokens.push({ type: "char", value: ch });
    }
    i++;
  }

  return tokens;
}

class TexParser {
  private readonly tokens: Token[];
  private pos = 0;

  constructor(tokens: Token[]) {
    this.tokens = tokens;
  }

  private peek(): Token | undefined {
    return this.tokens[this.pos];
  }

  private nextToken(): Token | undefined {
    const tok = this.tokens[this.pos];
    if (tok) this.pos++;
    return tok;
  }

  private skipSpaces(): void {
    while (this.tokens[this.pos]?.type === "space") {
      this.pos++;
    }
  }

  parseSequence(stopOn?: (tok: Token) => boolean): MathNode {
    const children: MathNode[] = [];
    while (this.pos < this.tokens.length) {
      const tok = this.tokens[this.pos];
      if (!tok) break;
      if (tok.type === "space") {
        this.pos++;
        continue;
      }
      if (stopOn && stopOn(tok)) {
        break;
      }
      const node = this.parseAtomWithScripts();
      if (node) {
        children.push(node);
      } else {
        this.pos++;
      }
    }
    if (children.length === 1 && children[0]) {
      return children[0];
    }
    return { kind: "group", children };
  }

  private parseRequiredArg(): MathNode {
    this.skipSpaces();
    const tok = this.peek();
    if (!tok) return { kind: "group", children: [] };
    if (tok.type === "lbrace") {
      this.pos++;
      const inner = this.parseSequence((t) => t.type === "rbrace");
      if (this.peek()?.type === "rbrace") {
        this.pos++;
      }
      return inner;
    }
    return this.parsePrimaryAtom() ?? { kind: "group", children: [] };
  }

  private parseOptionalBracketArg(): MathNode | undefined {
    this.skipSpaces();
    if (this.peek()?.type !== "lbrack") return undefined;
    this.pos++;
    const inner = this.parseSequence((t) => t.type === "rbrack");
    if (this.peek()?.type === "rbrack") {
      this.pos++;
    }
    return inner;
  }

  private parseRawTextGroup(): string {
    this.skipSpaces();
    const tok = this.peek();
    if (!tok) return "";
    if (tok.type !== "lbrace") {
      this.pos++;
      return tok.value;
    }
    this.pos++;
    let depth = 1;
    let out = "";
    while (depth > 0) {
      const cur = this.nextToken();
      if (!cur) break;
      if (cur.type === "lbrace") {
        depth++;
        out += "{";
      } else if (cur.type === "rbrace") {
        depth--;
        if (depth > 0) out += "}";
      } else if (cur.type === "cmd") {
        const greek = GREEK_SYMBOLS[cur.value];
        const sym = RELATION_AND_OP_SYMBOLS[cur.value];
        if (greek !== undefined) out += greek;
        else if (sym !== undefined) out += sym;
        else if (cur.value === " ") out += " ";
        else out += cur.value;
      } else {
        out += cur.value;
      }
    }
    return out;
  }

  private parseAtomWithScripts(): MathNode | null {
    const base = this.parsePrimaryAtom();
    if (!base) return null;

    let sub: MathNode | undefined;
    let sup: MathNode | undefined;

    for (let k = 0; k < 2; k++) {
      this.skipSpaces();
      const next = this.peek();
      if (!next) break;
      if (next.type === "sub" && !sub) {
        this.pos++;
        sub = this.parseRequiredArg();
      } else if (next.type === "sup" && !sup) {
        this.pos++;
        sup = this.parseRequiredArg();
      } else {
        break;
      }
    }

    if (base.kind === "bigop") {
      return { ...base, sub, sup };
    }
    if (sub || sup) {
      return { kind: "scripts", base, sub, sup };
    }
    return base;
  }

  private readDelimiter(): string {
    this.skipSpaces();
    const tok = this.peek();
    if (!tok) return "";
    if (tok.type === "char" || tok.type === "lbrack" || tok.type === "rbrack") {
      this.pos++;
      return tok.value === "." ? "" : tok.value;
    }
    if (tok.type === "cmd") {
      this.pos++;
      if (tok.value === "{" || tok.value === "lbrace") return "{";
      if (tok.value === "}" || tok.value === "rbrace") return "}";
      if (tok.value === "|" || tok.value === "Vert") return "\u2016";
      const mapped = RELATION_AND_OP_SYMBOLS[tok.value];
      if (mapped !== undefined) return mapped;
      return tok.value;
    }
    return "";
  }

  private parseEnvironment(envName: string): MathNode {
    if (envName === "array" || envName === "tabular") {
      this.skipSpaces();
      if (this.peek()?.type === "lbrace") {
        this.parseRawTextGroup();
      }
    }

    const rows: MathNode[][] = [];
    let currentRow: MathNode[] = [];

    while (this.pos < this.tokens.length) {
      const cell = this.parseSequence(
        (t) => t.type === "amp" || t.type === "newline" || (t.type === "cmd" && t.value === "end"),
      );
      currentRow.push(cell);

      const sep = this.peek();
      if (!sep) {
        rows.push(currentRow);
        break;
      }
      if (sep.type === "amp") {
        this.pos++;
        continue;
      }
      if (sep.type === "newline") {
        this.pos++;
        if (this.peek()?.type === "lbrack") {
          this.parseOptionalBracketArg();
        }
        rows.push(currentRow);
        currentRow = [];
        continue;
      }
      if (sep.type === "cmd" && sep.value === "end") {
        this.pos++;
        this.parseRawTextGroup();
        rows.push(currentRow);
        break;
      }
    }

    return { kind: "matrix", env: envName, rows };
  }

  private parsePrimaryAtom(): MathNode | null {
    this.skipSpaces();
    const tok = this.peek();
    if (!tok) return null;

    if (tok.type === "lbrace") {
      this.pos++;
      const inner = this.parseSequence((t) => t.type === "rbrace");
      if (this.peek()?.type === "rbrace") this.pos++;
      return inner;
    }

    if (tok.type === "char") {
      this.pos++;
      if (/[0-9]/.test(tok.value)) {
        let num = tok.value;
        while (true) {
          const nextNumTok = this.peek();
          if (!nextNumTok || nextNumTok.type !== "char" || !/[0-9.]/.test(nextNumTok.value)) break;
          num += nextNumTok.value;
          this.pos++;
        }
        return { kind: "number", value: num };
      }
      if (/[a-zA-Z]/.test(tok.value)) {
        return { kind: "ident", value: tok.value };
      }
      if (tok.value === "-") {
        return { kind: "op", value: "\u2212", spaced: true };
      }
      if (tok.value === "+" || tok.value === "=" || tok.value === "<" || tok.value === ">") {
        return { kind: "op", value: tok.value, spaced: true };
      }
      if (tok.value === "'") {
        return { kind: "symbol", value: "\u2032" };
      }
      return { kind: "symbol", value: tok.value };
    }

    if (tok.type === "lbrack" || tok.type === "rbrack") {
      this.pos++;
      return { kind: "symbol", value: tok.value };
    }

    if (tok.type === "cmd") {
      this.pos++;
      const cmd = tok.value;

      const spaceWidth = SPACING_TOKENS[cmd];
      if (spaceWidth !== undefined) {
        return { kind: "space", width: spaceWidth };
      }

      if (cmd === "left") {
        const left = this.readDelimiter();
        const body = this.parseSequence((t) => t.type === "cmd" && t.value === "right");
        let right = "";
        const closeTok = this.peek();
        if (closeTok?.type === "cmd" && closeTok.value === "right") {
          this.pos++;
          right = this.readDelimiter();
        }
        return { kind: "delimited", left, right, body };
      }

      if (cmd === "begin") {
        const envName = this.parseRawTextGroup().trim();
        return this.parseEnvironment(envName);
      }

      if (cmd === "frac" || cmd === "dfrac" || cmd === "tfrac" || cmd === "cfrac") {
        const num = this.parseRequiredArg();
        const den = this.parseRequiredArg();
        return { kind: "frac", num, den };
      }

      if (cmd === "binom" || cmd === "dbinom" || cmd === "tbinom") {
        const num = this.parseRequiredArg();
        const den = this.parseRequiredArg();
        return { kind: "frac", num, den, binom: true };
      }

      if (cmd === "sqrt") {
        const index = this.parseOptionalBracketArg();
        const radicand = this.parseRequiredArg();
        return { kind: "sqrt", radicand, index };
      }

      if (cmd === "text" || cmd === "textrm" || cmd === "mbox") {
        return { kind: "text", value: this.parseRawTextGroup(), variant: "normal" };
      }
      if (cmd === "textbf" || cmd === "mathbf" || cmd === "boldsymbol" || cmd === "bm") {
        return { kind: "text", value: this.parseRawTextGroup(), variant: "bold" };
      }
      if (cmd === "textit" || cmd === "mathit") {
        return { kind: "text", value: this.parseRawTextGroup(), variant: "italic" };
      }
      if (cmd === "mathrm" || cmd === "operatorname") {
        return { kind: "opname", value: this.parseRawTextGroup() };
      }
      if (cmd === "mathbb") {
        const raw = this.parseRawTextGroup();
        const mapped = Array.from(raw)
          .map((c) => BLACKBOARD_BOLD[c] ?? c)
          .join("");
        return { kind: "text", value: mapped, variant: "normal" };
      }
      if (cmd === "mathcal") {
        const raw = this.parseRawTextGroup();
        const mapped = Array.from(raw)
          .map((c) => MATH_CALLIGRAPHIC[c] ?? c)
          .join("");
        return { kind: "text", value: mapped, variant: "cal" };
      }

      if (
        cmd === "hat" ||
        cmd === "widehat" ||
        cmd === "bar" ||
        cmd === "overline" ||
        cmd === "vec" ||
        cmd === "tilde" ||
        cmd === "widetilde" ||
        cmd === "dot" ||
        cmd === "ddot" ||
        cmd === "underline"
      ) {
        return { kind: "accent", kindName: cmd, base: this.parseRequiredArg() };
      }

      if (cmd === "limits" || cmd === "nolimits" || cmd === "displaystyle") {
        return { kind: "space", width: "" };
      }

      if (cmd === "not") {
        const nextTok = this.peek();
        if (nextTok?.type === "char" && nextTok.value === "=") {
          this.pos++;
          return { kind: "op", value: "\u2260", spaced: true };
        }
        if (nextTok?.type === "cmd" && nextTok.value === "in") {
          this.pos++;
          return { kind: "op", value: "\u2209", spaced: true };
        }
        return { kind: "symbol", value: "\u0338" };
      }

      const bigOp = BIG_OPERATORS[cmd];
      if (bigOp) {
        return { kind: "bigop", op: bigOp.symbol, isWord: bigOp.isWord };
      }

      if (NAMED_FUNCTIONS.has(cmd)) {
        return { kind: "opname", value: cmd === "bmod" ? "mod" : cmd };
      }

      if (cmd === "pmod") {
        const arg = this.parseRequiredArg();
        return {
          kind: "group",
          children: [
            { kind: "space", width: "\u2004" },
            { kind: "symbol", value: "(" },
            { kind: "opname", value: "mod" },
            { kind: "space", width: "\u2009" },
            arg,
            { kind: "symbol", value: ")" },
          ],
        };
      }

      const greekSym = GREEK_SYMBOLS[cmd];
      if (greekSym !== undefined) {
        return { kind: "symbol", value: greekSym };
      }

      const relOpSym = RELATION_AND_OP_SYMBOLS[cmd];
      if (relOpSym !== undefined) {
        return { kind: "op", value: relOpSym, spaced: !UNSPACED_SYMBOLS.has(cmd) };
      }

      if (cmd === "{" || cmd === "}" || cmd === "%" || cmd === "$" || cmd === "&" || cmd === "_" || cmd === "#") {
        return { kind: "symbol", value: cmd };
      }

      if (cmd === "big" || cmd === "Big" || cmd === "bigg" || cmd === "Bigg") {
        return { kind: "symbol", value: this.readDelimiter() };
      }

      return { kind: "opname", value: cmd };
    }

    return null;
  }
}

function renderAccent(kindName: string, inner: ReactNode, key: string): ReactNode {
  const accentMark: Record<string, string> = {
    hat: "\u0302",
    widehat: "\u0302",
    tilde: "\u0303",
    widetilde: "\u0303",
    dot: "\u02D9",
    ddot: "\u00A8",
    vec: "\u2192",
    bar: "\u00AF",
    overline: "",
    underline: "",
  };

  if (kindName === "overline" || kindName === "bar") {
    return (
      <span key={key} className="sutra-math-overline">
        {inner}
      </span>
    );
  }
  if (kindName === "underline") {
    return (
      <span key={key} className="sutra-math-underline">
        {inner}
      </span>
    );
  }
  return (
    <span key={key} className="sutra-math-accent-wrap">
      <span className="sutra-math-accent-mark" aria-hidden="true">
        {accentMark[kindName] ?? "\u0302"}
      </span>
      <span className="sutra-math-accent-base">{inner}</span>
    </span>
  );
}

function matrixDelimiters(env: string): { left: string; right: string; isCases?: boolean; isAligned?: boolean } {
  switch (env) {
    case "pmatrix":
      return { left: "(", right: ")" };
    case "bmatrix":
      return { left: "[", right: "]" };
    case "Bmatrix":
      return { left: "{", right: "}" };
    case "vmatrix":
      return { left: "|", right: "|" };
    case "Vmatrix":
      return { left: "\u2016", right: "\u2016" };
    case "cases":
      return { left: "{", right: "", isCases: true };
    case "aligned":
    case "align":
    case "align*":
    case "gathered":
      return { left: "", right: "", isAligned: true };
    default:
      return { left: "", right: "" };
  }
}

function renderMathNode(node: MathNode, displayMode: boolean, keyPrefix: string): ReactNode {
  switch (node.kind) {
    case "group":
      return (
        <Fragment key={keyPrefix}>
          {node.children.map((child, idx) => renderMathNode(child, displayMode, `${keyPrefix}-${idx}`))}
        </Fragment>
      );

    case "ident":
      return (
        <var key={keyPrefix} className="sutra-math-var">
          {node.value}
        </var>
      );

    case "number":
      return (
        <span key={keyPrefix} className="sutra-math-num">
          {node.value}
        </span>
      );

    case "symbol":
      return (
        <span key={keyPrefix} className="sutra-math-sym">
          {node.value}
        </span>
      );

    case "op":
      return (
        <span key={keyPrefix} className={node.spaced ? "sutra-math-bin" : "sutra-math-sym"}>
          {node.value}
        </span>
      );

    case "opname":
      return (
        <span key={keyPrefix} className="sutra-math-opname">
          {node.value}
        </span>
      );

    case "text": {
      const cls =
        node.variant === "bold"
          ? "sutra-math-text sutra-math-text-bold"
          : node.variant === "italic"
            ? "sutra-math-text sutra-math-text-italic"
            : node.variant === "cal"
              ? "sutra-math-text sutra-math-text-cal"
              : "sutra-math-text";
      return (
        <span key={keyPrefix} className={cls}>
          {node.value}
        </span>
      );
    }

    case "space":
      return node.width ? <span key={keyPrefix}>{node.width}</span> : null;

    case "frac":
      if (node.binom) {
        return (
          <span key={keyPrefix} className="sutra-math-delim-wrap">
            <span className="sutra-math-paren-tall">(</span>
            <span className="sutra-math-binom">
              <span className="sutra-math-binom-top">{renderMathNode(node.num, false, `${keyPrefix}-n`)}</span>
              <span className="sutra-math-binom-bot">{renderMathNode(node.den, false, `${keyPrefix}-d`)}</span>
            </span>
            <span className="sutra-math-paren-tall">)</span>
          </span>
        );
      }
      return (
        <span key={keyPrefix} className="sutra-math-frac">
          <span className="sutra-math-frac-num">{renderMathNode(node.num, false, `${keyPrefix}-n`)}</span>
          <span className="sutra-math-frac-den">{renderMathNode(node.den, false, `${keyPrefix}-d`)}</span>
        </span>
      );

    case "sqrt":
      return (
        <span key={keyPrefix} className="sutra-math-sqrt">
          {node.index && (
            <sup className="sutra-math-sqrt-index">{renderMathNode(node.index, false, `${keyPrefix}-i`)}</sup>
          )}
          <span className="sutra-math-sqrt-sign" aria-hidden="true">
            {"\u221A"}
          </span>
          <span className="sutra-math-sqrt-radicand">{renderMathNode(node.radicand, displayMode, `${keyPrefix}-r`)}</span>
        </span>
      );

    case "scripts":
      return (
        <span key={keyPrefix} className="sutra-math-scripts">
          <span className="sutra-math-base">{renderMathNode(node.base, displayMode, `${keyPrefix}-b`)}</span>
          {node.sub && node.sup ? (
            <span className="sutra-math-subsup">
              <sup className="sutra-math-sup">{renderMathNode(node.sup, false, `${keyPrefix}-sup`)}</sup>
              <sub className="sutra-math-sub">{renderMathNode(node.sub, false, `${keyPrefix}-sub`)}</sub>
            </span>
          ) : node.sup ? (
            <sup className="sutra-math-sup-only">{renderMathNode(node.sup, false, `${keyPrefix}-sup`)}</sup>
          ) : node.sub ? (
            <sub className="sutra-math-sub-only">{renderMathNode(node.sub, false, `${keyPrefix}-sub`)}</sub>
          ) : null}
        </span>
      );

    case "bigop": {
      const useStackedLimits = displayMode || node.isWord;
      if (useStackedLimits && (node.sub || node.sup)) {
        return (
          <span key={keyPrefix} className="sutra-math-bigop-stack">
            {node.sup && <span className="sutra-math-bigop-limit">{renderMathNode(node.sup, false, `${keyPrefix}-sup`)}</span>}
            <span className={node.isWord ? "sutra-math-opname" : "sutra-math-bigop-glyph"}>{node.op}</span>
            {node.sub && <span className="sutra-math-bigop-limit">{renderMathNode(node.sub, false, `${keyPrefix}-sub`)}</span>}
          </span>
        );
      }
      return (
        <span key={keyPrefix} className="sutra-math-scripts">
          <span className={node.isWord ? "sutra-math-opname" : "sutra-math-bigop-inline"}>{node.op}</span>
          {(node.sub || node.sup) && (
            <span className="sutra-math-subsup">
              {node.sup && <sup className="sutra-math-sup">{renderMathNode(node.sup, false, `${keyPrefix}-sup`)}</sup>}
              {node.sub && <sub className="sutra-math-sub">{renderMathNode(node.sub, false, `${keyPrefix}-sub`)}</sub>}
            </span>
          )}
        </span>
      );
    }

    case "accent":
      return renderAccent(node.kindName, renderMathNode(node.base, displayMode, `${keyPrefix}-a`), keyPrefix);

    case "delimited":
      return (
        <span key={keyPrefix} className="sutra-math-delim-wrap">
          {node.left && <span className="sutra-math-paren-tall">{node.left}</span>}
          <span className="sutra-math-delim-body">{renderMathNode(node.body, displayMode, `${keyPrefix}-body`)}</span>
          {node.right && <span className="sutra-math-paren-tall">{node.right}</span>}
        </span>
      );

    case "matrix": {
      const { left, right, isCases, isAligned } = matrixDelimiters(node.env);
      return (
        <span key={keyPrefix} className="sutra-math-delim-wrap">
          {left && <span className={isCases ? "sutra-math-brace-cases" : "sutra-math-paren-tall"}>{left}</span>}
          <span
            className={
              isAligned
                ? "sutra-math-matrix sutra-math-aligned"
                : isCases
                  ? "sutra-math-matrix sutra-math-cases"
                  : "sutra-math-matrix"
            }
          >
            {node.rows.map((row, rIdx) => (
              <span key={`${keyPrefix}-r${rIdx}`} className="sutra-math-matrix-row">
                {row.map((cell, cIdx) => (
                  <span key={`${keyPrefix}-r${rIdx}-c${cIdx}`} className="sutra-math-matrix-cell">
                    {renderMathNode(cell, false, `${keyPrefix}-r${rIdx}-c${cIdx}`)}
                  </span>
                ))}
              </span>
            ))}
          </span>
          {right && <span className="sutra-math-paren-tall">{right}</span>}
        </span>
      );
    }
  }
}

export function parseAndRenderTex(tex: string, displayMode: boolean): ReactNode {
  const trimmed = tex.trim();
  if (!trimmed) return null;
  const tokens = tokenizeTex(trimmed);
  const parser = new TexParser(tokens);
  const ast = parser.parseSequence();
  return renderMathNode(ast, displayMode, displayMode ? "mblk" : "minl");
}

export interface MathExpressionProps {
  tex: string;
  display?: boolean;
}

export function MathExpression({ tex, display = false }: MathExpressionProps) {
  const [copied, setCopied] = useState(false);

  const handleCopyTex = async () => {
    try {
      await navigator.clipboard.writeText(tex.trim());
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // Clipboard may be blocked in restricted contexts
    }
  };

  if (display) {
    return (
      <div className="sutra-math-block" role="math" aria-label={tex.trim()}>
        <div className="sutra-math-block-scroll">
          <div className="sutra-math-display">{parseAndRenderTex(tex, true)}</div>
        </div>
        <button
          type="button"
          className="sutra-math-copy-btn"
          onClick={handleCopyTex}
          title="Copy LaTeX formula"
          aria-label="Copy LaTeX formula"
        >
          {copied ? <Check size={11} /> : <Copy size={11} />}
        </button>
      </div>
    );
  }

  return (
    <span className="sutra-math-inline" role="math" aria-label={tex.trim()}>
      {parseAndRenderTex(tex, false)}
    </span>
  );
}

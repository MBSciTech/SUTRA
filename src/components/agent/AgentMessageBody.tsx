import { Check, Copy } from "lucide-react";
import { Fragment, useState, type ReactNode } from "react";
import { MathExpression } from "./mathRenderer";

export interface AgentMessageBodyProps {
  content: string;
}

type BlockNode =
  | { type: "code"; lang: string; content: string }
  | { type: "math"; tex: string }
  | { type: "heading"; level: 1 | 2 | 3 | 4; text: string }
  | { type: "hr" }
  | { type: "blockquote"; lines: string[] }
  | { type: "table"; headers: string[]; alignments: Array<"left" | "center" | "right">; rows: string[][] }
  | { type: "list"; ordered: boolean; start: number; items: ListItem[] }
  | { type: "paragraph"; lines: string[] };

interface ListItem {
  text: string;
  indent: number;
}

function CodeBlockCard({ lang, code }: { lang: string; code: string }) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard may be blocked in restricted contexts
    }
  };

  return (
    <div className="sutra-agent-code-block">
      <div className="sutra-agent-code-head">
        <span className="sutra-agent-code-lang">{lang || "code"}</span>
        <button
          type="button"
          className="sutra-agent-mini-btn"
          onClick={handleCopy}
          title="Copy code"
          aria-label="Copy code"
        >
          {copied ? <Check size={12} /> : <Copy size={12} />}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <pre className="sutra-agent-code-pre">
        <code>{code}</code>
      </pre>
    </div>
  );
}

function isSafeLinkUrl(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed) return false;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "https:" || parsed.protocol === "http:" || parsed.protocol === "mailto:";
  } catch {
    return false;
  }
}

function findMatchingInlineDollar(text: string, startIdx: number): number {
  if (startIdx + 1 >= text.length) return -1;
  const firstAfter = text[startIdx + 1] ?? "";
  if (firstAfter === "$" || firstAfter === " " || firstAfter === "\t") return -1;

  for (let i = startIdx + 1; i < text.length; i++) {
    const ch = text[i] ?? "";
    if (ch === "\n" || ch === "\r") return -1;
    if (ch === "\\") {
      i++;
      continue;
    }
    if (ch === "$") {
      const prev = text[i - 1] ?? "";
      const next = text[i + 1] ?? "";
      if (prev === " " || prev === "\t") return -1;
      if (next && /[0-9]/.test(next)) return -1;
      if (next === "$") return -1;
      return i;
    }
  }
  return -1;
}

function renderInlineFormatting(text: string, keyPrefix = "inl"): ReactNode[] {
  const nodes: ReactNode[] = [];
  let buffer = "";
  let i = 0;
  let tokenIdx = 0;

  const flushBuffer = () => {
    if (buffer) {
      nodes.push(<Fragment key={`${keyPrefix}-t-${tokenIdx++}`}>{buffer}</Fragment>);
      buffer = "";
    }
  };

  while (i < text.length) {
    const ch = text[i] ?? "";

    // Escaped punctuation (e.g. \$100, \*, \[)
    if (ch === "\\" && i + 1 < text.length) {
      const next = text[i + 1] ?? "";
      if (next === "(") {
        const closeIdx = text.indexOf("\\)", i + 2);
        if (closeIdx !== -1) {
          flushBuffer();
          const tex = text.slice(i + 2, closeIdx);
          nodes.push(<MathExpression key={`${keyPrefix}-m-${tokenIdx++}`} tex={tex} />);
          i = closeIdx + 2;
          continue;
        }
      }
      if (next && "$\\*_`~[]()".includes(next)) {
        buffer += next;
        i += 2;
        continue;
      }
    }

    // Inline code span `...`
    if (ch === "`") {
      const closeIdx = text.indexOf("`", i + 1);
      if (closeIdx !== -1) {
        flushBuffer();
        nodes.push(
          <code key={`${keyPrefix}-c-${tokenIdx++}`} className="sutra-agent-inline-code">
            {text.slice(i + 1, closeIdx)}
          </code>,
        );
        i = closeIdx + 1;
        continue;
      }
    }

    // Inline LaTeX $...$ (or inline $$...$$ collapsed onto a prose line)
    if (ch === "$") {
      if (text[i + 1] === "$") {
        const closeIdx = text.indexOf("$$", i + 2);
        if (closeIdx !== -1) {
          flushBuffer();
          const tex = text.slice(i + 2, closeIdx);
          nodes.push(<MathExpression key={`${keyPrefix}-dm-${tokenIdx++}`} tex={tex} display />);
          i = closeIdx + 2;
          continue;
        }
      } else {
        const closeIdx = findMatchingInlineDollar(text, i);
        if (closeIdx !== -1) {
          flushBuffer();
          const tex = text.slice(i + 1, closeIdx);
          nodes.push(<MathExpression key={`${keyPrefix}-im-${tokenIdx++}`} tex={tex} />);
          i = closeIdx + 1;
          continue;
        }
      }
    }

    // Markdown link [label](url)
    if (ch === "[") {
      const closeBracket = text.indexOf("]", i + 1);
      if (closeBracket !== -1 && text[closeBracket + 1] === "(") {
        const closeParen = text.indexOf(")", closeBracket + 2);
        if (closeParen !== -1) {
          const label = text.slice(i + 1, closeBracket);
          const url = text.slice(closeBracket + 2, closeParen);
          if (isSafeLinkUrl(url)) {
            flushBuffer();
            nodes.push(
              <a
                key={`${keyPrefix}-a-${tokenIdx++}`}
                className="sutra-agent-link"
                href={url.trim()}
                target="_blank"
                rel="noopener noreferrer"
                title={url.trim()}
              >
                {renderInlineFormatting(label, `${keyPrefix}-al-${tokenIdx}`)}
              </a>,
            );
            i = closeParen + 1;
            continue;
          }
        }
      }
    }

    // Bold + Italic ***text***
    if (text.startsWith("***", i)) {
      const closeIdx = text.indexOf("***", i + 3);
      if (closeIdx !== -1 && closeIdx > i + 3) {
        flushBuffer();
        nodes.push(
          <strong key={`${keyPrefix}-bi-${tokenIdx++}`} className="sutra-agent-strong">
            <em>{renderInlineFormatting(text.slice(i + 3, closeIdx), `${keyPrefix}-bi-${tokenIdx}`)}</em>
          </strong>,
        );
        i = closeIdx + 3;
        continue;
      }
    }

    // Bold **text**
    if (text.startsWith("**", i)) {
      const closeIdx = text.indexOf("**", i + 2);
      if (closeIdx !== -1 && closeIdx > i + 2) {
        flushBuffer();
        nodes.push(
          <strong key={`${keyPrefix}-b-${tokenIdx++}`} className="sutra-agent-strong">
            {renderInlineFormatting(text.slice(i + 2, closeIdx), `${keyPrefix}-b-${tokenIdx}`)}
          </strong>,
        );
        i = closeIdx + 2;
        continue;
      }
    }

    // Strikethrough ~~text~~
    if (text.startsWith("~~", i)) {
      const closeIdx = text.indexOf("~~", i + 2);
      if (closeIdx !== -1 && closeIdx > i + 2) {
        flushBuffer();
        nodes.push(
          <del key={`${keyPrefix}-s-${tokenIdx++}`} className="sutra-agent-del">
            {renderInlineFormatting(text.slice(i + 2, closeIdx), `${keyPrefix}-s-${tokenIdx}`)}
          </del>,
        );
        i = closeIdx + 2;
        continue;
      }
    }

    // Italic *text*
    if (ch === "*" && text[i + 1] !== "*" && text[i + 1] !== " ") {
      const closeIdx = text.indexOf("*", i + 1);
      if (closeIdx !== -1 && closeIdx > i + 1 && text[closeIdx - 1] !== " ") {
        flushBuffer();
        nodes.push(
          <em key={`${keyPrefix}-em-${tokenIdx++}`} className="sutra-agent-em">
            {renderInlineFormatting(text.slice(i + 1, closeIdx), `${keyPrefix}-em-${tokenIdx}`)}
          </em>,
        );
        i = closeIdx + 1;
        continue;
      }
    }

    // Italic _text_ (word-boundary guarded so snake_case_identifiers stay literal)
    if (ch === "_" && text[i + 1] !== "_" && text[i + 1] !== " ") {
      const prevChar = i > 0 ? (text[i - 1] ?? " ") : " ";
      if (!/[a-zA-Z0-9]/.test(prevChar)) {
        const closeIdx = text.indexOf("_", i + 1);
        const afterChar = closeIdx !== -1 ? (text[closeIdx + 1] ?? " ") : " ";
        if (
          closeIdx !== -1 &&
          closeIdx > i + 1 &&
          text[closeIdx - 1] !== " " &&
          !/[a-zA-Z0-9]/.test(afterChar)
        ) {
          flushBuffer();
          nodes.push(
            <em key={`${keyPrefix}-emu-${tokenIdx++}`} className="sutra-agent-em">
              {renderInlineFormatting(text.slice(i + 1, closeIdx), `${keyPrefix}-emu-${tokenIdx}`)}
            </em>,
          );
          i = closeIdx + 1;
          continue;
        }
      }
    }

    buffer += ch;
    i++;
  }

  flushBuffer();
  return nodes;
}

function splitTableCells(line: string): string[] {
  let trimmed = line.trim();
  if (trimmed.startsWith("|")) trimmed = trimmed.slice(1);
  if (trimmed.endsWith("|")) trimmed = trimmed.slice(0, -1);
  return trimmed.split("|").map((cell) => cell.trim());
}

function isTableSeparatorLine(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("|")) return false;
  const cells = splitTableCells(trimmed);
  return cells.length > 0 && cells.every((c) => /^:?-{2,}:?$/.test(c));
}

function parseTableAlignments(line: string): Array<"left" | "center" | "right"> {
  return splitTableCells(line).map((cell) => {
    const left = cell.startsWith(":");
    const right = cell.endsWith(":");
    if (left && right) return "center";
    if (right) return "right";
    return "left";
  });
}

function parseMarkdownBlocks(content: string): BlockNode[] {
  const lines = content.replace(/\r\n/g, "\n").split("\n");
  const blocks: BlockNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i] ?? "";
    const trimmed = line.trim();

    if (!trimmed) {
      i++;
      continue;
    }

    // 1. Fenced code block ```lang
    if (trimmed.startsWith("```")) {
      const lang = trimmed.slice(3).trim();
      const codeLines: string[] = [];
      i++;
      while (i < lines.length) {
        const curLine = lines[i] ?? "";
        if (curLine.trim().startsWith("```")) {
          i++;
          break;
        }
        codeLines.push(curLine);
        i++;
      }
      blocks.push({ type: "code", lang, content: codeLines.join("\n") });
      continue;
    }

    // 2. Display math block $$...$$ (single line or multi-line)
    if (trimmed.startsWith("$$")) {
      const afterOpen = trimmed.slice(2);
      const sameLineClose = afterOpen.indexOf("$$");
      if (sameLineClose !== -1 && afterOpen.slice(sameLineClose + 2).trim() === "") {
        blocks.push({ type: "math", tex: afterOpen.slice(0, sameLineClose).trim() });
        i++;
        continue;
      }
      const mathLines: string[] = [];
      if (afterOpen.trim()) mathLines.push(afterOpen);
      i++;
      while (i < lines.length) {
        const cur = lines[i] ?? "";
        const closePos = cur.indexOf("$$");
        if (closePos !== -1) {
          const before = cur.slice(0, closePos);
          if (before.trim()) mathLines.push(before);
          i++;
          break;
        }
        mathLines.push(cur);
        i++;
      }
      blocks.push({ type: "math", tex: mathLines.join("\n").trim() });
      continue;
    }

    // 3. Display math block \[ ... \] (single line or multi-line)
    if (trimmed.startsWith("\\[")) {
      const afterOpen = trimmed.slice(2);
      const sameLineClose = afterOpen.indexOf("\\]");
      if (sameLineClose !== -1 && afterOpen.slice(sameLineClose + 2).trim() === "") {
        blocks.push({ type: "math", tex: afterOpen.slice(0, sameLineClose).trim() });
        i++;
        continue;
      }
      const mathLines: string[] = [];
      if (afterOpen.trim()) mathLines.push(afterOpen);
      i++;
      while (i < lines.length) {
        const cur = lines[i] ?? "";
        const closePos = cur.indexOf("\\]");
        if (closePos !== -1) {
          const before = cur.slice(0, closePos);
          if (before.trim()) mathLines.push(before);
          i++;
          break;
        }
        mathLines.push(cur);
        i++;
      }
      blocks.push({ type: "math", tex: mathLines.join("\n").trim() });
      continue;
    }

    // 4. Headings (#, ##, ###, ####+)
    const headingMatch = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    if (headingMatch) {
      const rawLevel = headingMatch[1]?.length ?? 2;
      const level = (rawLevel <= 1 ? 1 : rawLevel === 2 ? 2 : rawLevel === 3 ? 3 : 4) as 1 | 2 | 3 | 4;
      blocks.push({ type: "heading", level, text: (headingMatch[2] ?? "").trim() });
      i++;
      continue;
    }

    // 5. Horizontal rule
    if (/^([-*_])(?:\s*\1){2,}\s*$/.test(trimmed)) {
      blocks.push({ type: "hr" });
      i++;
      continue;
    }

    // 6. Blockquote (> ...)
    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length) {
        const curTrim = (lines[i] ?? "").trim();
        if (!curTrim.startsWith(">")) break;
        quoteLines.push(curTrim.replace(/^>\s?/, ""));
        i++;
      }
      blocks.push({ type: "blockquote", lines: quoteLines });
      continue;
    }

    // 7. Markdown table
    const nextLine = lines[i + 1] ?? "";
    if (trimmed.includes("|") && i + 1 < lines.length && isTableSeparatorLine(nextLine)) {
      const headers = splitTableCells(trimmed);
      const alignments = parseTableAlignments(nextLine);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length) {
        const curLine = lines[i] ?? "";
        const curTrim = curLine.trim();
        if (!curTrim.includes("|") || curTrim.startsWith("```")) break;
        rows.push(splitTableCells(curLine));
        i++;
      }
      blocks.push({ type: "table", headers, alignments, rows });
      continue;
    }

    // 8. Unordered list (- , * , + )
    const ulMatch = /^(\s*)[-*+]\s+(.*)$/.exec(line);
    if (ulMatch) {
      const items: ListItem[] = [];
      while (i < lines.length) {
        const m = /^(\s*)[-*+]\s+(.*)$/.exec(lines[i] ?? "");
        if (!m) break;
        items.push({ indent: Math.min(3, Math.floor((m[1]?.length ?? 0) / 2)), text: m[2] ?? "" });
        i++;
      }
      blocks.push({ type: "list", ordered: false, start: 1, items });
      continue;
    }

    // 9. Ordered list (1. , 2. )
    const olMatch = /^(\s*)(\d+)[.)]\s+(.*)$/.exec(line);
    if (olMatch) {
      const start = Number.parseInt(olMatch[2] ?? "1", 10) || 1;
      const items: ListItem[] = [];
      while (i < lines.length) {
        const m = /^(\s*)\d+[.)]\s+(.*)$/.exec(lines[i] ?? "");
        if (!m) break;
        items.push({ indent: Math.min(3, Math.floor((m[1]?.length ?? 0) / 2)), text: m[2] ?? "" });
        i++;
      }
      blocks.push({ type: "list", ordered: true, start, items });
      continue;
    }

    // 10. Paragraph (collect until blank line or next structural block)
    const paraLines: string[] = [];
    while (i < lines.length) {
      const cur = lines[i] ?? "";
      const curTrimmed = cur.trim();
      const lookahead = lines[i + 1] ?? "";
      if (
        !curTrimmed ||
        curTrimmed.startsWith("```") ||
        curTrimmed.startsWith("$$") ||
        curTrimmed.startsWith("\\[") ||
        /^(#{1,6})\s+/.test(curTrimmed) ||
        /^([-*_])(?:\s*\1){2,}\s*$/.test(curTrimmed) ||
        curTrimmed.startsWith(">") ||
        /^(\s*)[-*+]\s+/.test(cur) ||
        /^(\s*)\d+[.)]\s+/.test(cur) ||
        (curTrimmed.includes("|") && i + 1 < lines.length && isTableSeparatorLine(lookahead))
      ) {
        break;
      }
      paraLines.push(cur);
      i++;
    }
    if (paraLines.length > 0) {
      blocks.push({ type: "paragraph", lines: paraLines });
    }
  }

  return blocks;
}

function renderBlocks(blocks: BlockNode[], keyPrefix: string): ReactNode[] {
  return blocks.map((block, idx) => {
    const key = `${keyPrefix}-${idx}`;
    switch (block.type) {
      case "code":
        return <CodeBlockCard key={key} lang={block.lang} code={block.content} />;

      case "math":
        return <MathExpression key={key} tex={block.tex} display />;

      case "heading": {
        const Tag = block.level === 1 ? "h1" : block.level === 2 ? "h2" : block.level === 3 ? "h3" : "h4";
        const cls = `sutra-agent-heading sutra-agent-h${block.level}`;
        return (
          <Tag key={key} className={cls}>
            {renderInlineFormatting(block.text, key)}
          </Tag>
        );
      }

      case "hr":
        return <hr key={key} className="sutra-agent-hr" />;

      case "blockquote": {
        const innerBlocks = parseMarkdownBlocks(block.lines.join("\n"));
        return (
          <blockquote key={key} className="sutra-agent-blockquote">
            {renderBlocks(innerBlocks, `${key}-q`)}
          </blockquote>
        );
      }

      case "table":
        return (
          <div key={key} className="sutra-agent-table-wrap">
            <table className="sutra-agent-table">
              <thead>
                <tr>
                  {block.headers.map((head, hIdx) => (
                    <th key={`${key}-th-${hIdx}`} style={{ textAlign: block.alignments[hIdx] ?? "left" }}>
                      {renderInlineFormatting(head, `${key}-th-${hIdx}`)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {block.rows.map((row, rIdx) => (
                  <tr key={`${key}-tr-${rIdx}`}>
                    {block.headers.map((_, cIdx) => (
                      <td key={`${key}-td-${rIdx}-${cIdx}`} style={{ textAlign: block.alignments[cIdx] ?? "left" }}>
                        {renderInlineFormatting(row[cIdx] ?? "", `${key}-td-${rIdx}-${cIdx}`)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        );

      case "list": {
        const ListTag = block.ordered ? "ol" : "ul";
        return (
          <ListTag
            key={key}
            className={block.ordered ? "sutra-agent-ol" : "sutra-agent-ul"}
            start={block.ordered && block.start !== 1 ? block.start : undefined}
          >
            {block.items.map((item, lIdx) => (
              <li
                key={`${key}-li-${lIdx}`}
                className="sutra-agent-list-item"
                style={item.indent > 0 ? { marginLeft: `${item.indent * 14}px` } : undefined}
              >
                {renderInlineFormatting(item.text, `${key}-li-${lIdx}`)}
              </li>
            ))}
          </ListTag>
        );
      }

      case "paragraph":
        return (
          <p key={key} className="sutra-agent-p">
            {block.lines.map((line, lIdx) => (
              <Fragment key={`${key}-ln-${lIdx}`}>
                {lIdx > 0 && <br />}
                {renderInlineFormatting(line, `${key}-ln-${lIdx}`)}
              </Fragment>
            ))}
          </p>
        );
    }
  });
}

export function AgentMessageBody({ content }: AgentMessageBodyProps) {
  const blocks = parseMarkdownBlocks(content);
  return <div className="sutra-agent-prose">{renderBlocks(blocks, "blk")}</div>;
}

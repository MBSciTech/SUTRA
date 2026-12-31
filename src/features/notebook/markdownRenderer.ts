const DANGEROUS_TAGS = new Set([
  "script",
  "iframe",
  "object",
  "embed",
  "applet",
  "form",
  "input",
  "button",
  "textarea",
  "select",
  "option",
  "meta",
  "link",
  "base",
  "style",
  "svg",
  "math",
]);

function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function sanitizeSafeUrl(rawUrl: string): string {
  const trimmed = rawUrl.trim();
  if (/^(https?:\/\/|mailto:|#)/i.test(trimmed)) {
    return escapeHtml(trimmed);
  }
  return "#";
}

function sanitizeDataImageUrl(rawUrl: string): string | null {
  const trimmed = rawUrl.trim();
  if (/^data:image\/(png|jpeg|jpg|gif|webp);base64,[a-z0-9+/=]+$/i.test(trimmed)) {
    return trimmed;
  }
  if (/^https?:\/\//i.test(trimmed)) {
    return escapeHtml(trimmed);
  }
  return null;
}

/**
 * Sanitizes rich HTML outputs emitted by Jupyter kernels (e.g. Pandas DataFrames,
 * HTML widgets) using DOMParser when available, stripping active scripts, forms,
 * frames, inline event handlers, and javascript: URIs.
 */
export function sanitizeNotebookHtml(rawHtml: string): string {
  if (typeof DOMParser === "undefined") {
    return escapeHtml(rawHtml);
  }

  const doc = new DOMParser().parseFromString(rawHtml, "text/html");
  const walk = (parent: Element) => {
    const children = Array.from(parent.children);
    for (const child of children) {
      const tag = child.tagName.toLowerCase();
      if (DANGEROUS_TAGS.has(tag)) {
        child.remove();
        continue;
      }

      for (const attr of Array.from(child.attributes)) {
        const name = attr.name.toLowerCase();
        const val = attr.value.trim();
        if (name.startsWith("on") || name === "srcdoc" || name === "formaction") {
          child.removeAttribute(attr.name);
          continue;
        }
        if (name === "href" || name === "xlink:href") {
          if (/^\s*javascript:/i.test(val) || /^\s*data:/i.test(val)) {
            child.setAttribute(attr.name, "#");
          }
        }
        if (name === "src") {
          const safeSrc = sanitizeDataImageUrl(val);
          if (!safeSrc) {
            child.removeAttribute(attr.name);
          } else {
            child.setAttribute(attr.name, safeSrc);
          }
        }
      }

      walk(child);
    }
  };

  walk(doc.body);
  return doc.body.innerHTML;
}

/**
 * Sanitizes untrusted SVG payloads from Jupyter `image/svg+xml` outputs by stripping
 * active scripts, foreignObject nodes, inline event handlers, and javascript: URIs.
 */
export function sanitizeNotebookSvg(rawSvg: string): string {
  if (typeof DOMParser === "undefined") {
    return "";
  }
  const doc = new DOMParser().parseFromString(rawSvg, "image/svg+xml");
  const parserErr = doc.querySelector("parsererror");
  if (parserErr || !doc.documentElement) {
    return "";
  }

  const forbiddenSvgTags = new Set([
    "script",
    "foreignobject",
    "iframe",
    "object",
    "embed",
    "audio",
    "video",
  ]);

  const walkSvg = (parent: Element) => {
    for (const child of Array.from(parent.children)) {
      const tag = child.tagName.toLowerCase();
      if (forbiddenSvgTags.has(tag)) {
        child.remove();
        continue;
      }
      for (const attr of Array.from(child.attributes)) {
        const name = attr.name.toLowerCase();
        const val = attr.value.trim();
        if (name.startsWith("on") || name === "formaction") {
          child.removeAttribute(attr.name);
          continue;
        }
        if (name === "href" || name === "xlink:href") {
          if (/^\s*(javascript|vbscript|data:text\/html):/i.test(val)) {
            child.removeAttribute(attr.name);
          }
        }
      }
      walkSvg(child);
    }
  };

  walkSvg(doc.documentElement);
  return new XMLSerializer().serializeToString(doc.documentElement);
}

function renderInlineMarkdown(text: string): string {
  let out = escapeHtml(text);

  // Inline code first
  out = out.replace(/`([^`]+)`/g, (_, code: string) => `<code>${code}</code>`);

  // Links [label](url)
  out = out.replace(
    /\[([^\]]+)\]\(([^)]+)\)/g,
    (_, label: string, url: string) =>
      `<a href="${sanitizeSafeUrl(url)}" target="_blank" rel="noopener noreferrer">${label}</a>`,
  );

  // Bold & italic
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/\*([^*]+)\*/g, "<em>$1</em>");
  out = out.replace(/~~([^~]+)~~/g, "<del>$1</del>");

  return out;
}

function isTableDivider(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("|") || !trimmed.includes("-")) return false;
  return /^\|?(\s*:?-{2,}:?\s*\|)+\s*:?-{2,}:?\s*\|?$/.test(trimmed) ||
    /^\|?(\s*:?-{2,}:?\s*\|)+$/.test(trimmed);
}

function splitTableCells(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return trimmed.split("|").map((cell) => cell.trim());
}

/**
 * Renders Markdown cells safely into clean HTML supporting headings, lists,
 * blockquotes, links, tables, and fenced code blocks.
 */
export function renderNotebookMarkdownHtml(markdown: string): string {
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const blocks: string[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i]!;
    const trimmed = line.trim();

    if (!trimmed) {
      i += 1;
      continue;
    }

    // Fenced code block ```lang
    if (trimmed.startsWith("```")) {
      const lang = trimmed.slice(3).trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i]!.trim().startsWith("```")) {
        codeLines.push(lines[i]!);
        i += 1;
      }
      if (i < lines.length) i += 1;
      const langClass = lang ? ` data-lang="${escapeHtml(lang)}"` : "";
      blocks.push(
        `<pre class="sutra-md-pre"${langClass}><code>${escapeHtml(
          codeLines.join("\n"),
        )}</code></pre>`,
      );
      continue;
    }

    // ATX Heading
    const headingMatch = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    if (headingMatch) {
      const level = headingMatch[1]!.length;
      blocks.push(`<h${level}>${renderInlineMarkdown(headingMatch[2]!)}</h${level}>`);
      i += 1;
      continue;
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push("<hr />");
      i += 1;
      continue;
    }

    // GFM Table
    if (
      line.includes("|") &&
      i + 1 < lines.length &&
      isTableDivider(lines[i + 1]!)
    ) {
      const headers = splitTableCells(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i]!.includes("|") && lines[i]!.trim() !== "") {
        rows.push(splitTableCells(lines[i]!));
        i += 1;
      }
      const thead = `<thead><tr>${headers
        .map((h) => `<th>${renderInlineMarkdown(h)}</th>`)
        .join("")}</tr></thead>`;
      const tbody = `<tbody>${rows
        .map(
          (r) =>
            `<tr>${headers
              .map((_, idx) => `<td>${renderInlineMarkdown(r[idx] ?? "")}</td>`)
              .join("")}</tr>`,
        )
        .join("")}</tbody>`;
      blocks.push(`<table class="sutra-md-table">${thead}${tbody}</table>`);
      continue;
    }

    // Blockquote
    if (trimmed.startsWith(">")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i]!.trim().startsWith(">")) {
        quoteLines.push(lines[i]!.trim().replace(/^>\s?/, ""));
        i += 1;
      }
      blocks.push(
        `<blockquote>${quoteLines.map(renderInlineMarkdown).join("<br />")}</blockquote>`,
      );
      continue;
    }

    // Unordered list
    if (/^[-*+]\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^[-*+]\s+/.test(lines[i]!.trim())) {
        items.push(
          `<li>${renderInlineMarkdown(
            lines[i]!.trim().replace(/^[-*+]\s+/, ""),
          )}</li>`,
        );
        i += 1;
      }
      blocks.push(`<ul>${items.join("")}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: string[] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i]!.trim())) {
        items.push(
          `<li>${renderInlineMarkdown(
            lines[i]!.trim().replace(/^\d+\.\s+/, ""),
          )}</li>`,
        );
        i += 1;
      }
      blocks.push(`<ol>${items.join("")}</ol>`);
      continue;
    }

    // Paragraph
    const paraLines: string[] = [];
    while (
      i < lines.length &&
      lines[i]!.trim() !== "" &&
      !lines[i]!.trim().startsWith("```") &&
      !/^#{1,6}\s+/.test(lines[i]!.trim()) &&
      !/^[-*+]\s+/.test(lines[i]!.trim()) &&
      !/^\d+\.\s+/.test(lines[i]!.trim()) &&
      !lines[i]!.trim().startsWith(">")
    ) {
      paraLines.push(lines[i]!);
      i += 1;
    }
    blocks.push(`<p>${paraLines.map(renderInlineMarkdown).join(" ")}</p>`);
  }

  return blocks.join("\n");
}

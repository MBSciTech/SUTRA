import { AlertCircle } from "lucide-react";
import {
  normalizeSourceToString,
} from "@/features/notebook/notebookFormat";
import {
  sanitizeNotebookHtml,
  sanitizeNotebookSvg,
} from "@/features/notebook/markdownRenderer";
import type { NotebookCellOutput } from "@/services/notebook/notebookTypes";

interface NotebookOutputRendererProps {
  outputs: readonly NotebookCellOutput[];
}

function stripAnsi(text: string): string {
  // Strip ANSI escape sequences emitted in IPython tracebacks
  return text.replace(
    new RegExp(
      `${String.fromCharCode(27)}\\[[0-9;?]*[ -/]*[@-~]`,
      "g",
    ),
    "",
  );
}

function renderDataBundle(data: Record<string, unknown>, idx: number) {
  if (typeof data["image/png"] === "string") {
    const b64 = data["image/png"].replace(/\s+/g, "");
    return (
      <div key={idx} className="sutra-nb-output-media">
        <img
          src={`data:image/png;base64,${b64}`}
          alt="Notebook cell output"
          className="sutra-nb-output-img"
        />
      </div>
    );
  }

  if (typeof data["image/jpeg"] === "string") {
    const b64 = data["image/jpeg"].replace(/\s+/g, "");
    return (
      <div key={idx} className="sutra-nb-output-media">
        <img
          src={`data:image/jpeg;base64,${b64}`}
          alt="Notebook cell output"
          className="sutra-nb-output-img"
        />
      </div>
    );
  }

  if (typeof data["image/svg+xml"] === "string" || Array.isArray(data["image/svg+xml"])) {
    const rawSvg = normalizeSourceToString(data["image/svg+xml"]);
    const safeSvg = sanitizeNotebookSvg(rawSvg);
    if (!safeSvg) {
      return (
        <pre key={idx} className="sutra-nb-output-pre">
          [Blocked invalid or unsafe SVG output]
        </pre>
      );
    }
    const encoded = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(safeSvg)}`;
    return (
      <div key={idx} className="sutra-nb-output-media">
        <img
          src={encoded}
          alt="SVG cell output"
          className="sutra-nb-output-img"
        />
      </div>
    );
  }

  if (data["text/html"] !== undefined) {
    const rawHtml = normalizeSourceToString(data["text/html"]);
    const safeHtml = sanitizeNotebookHtml(rawHtml);
    return (
      <div
        key={idx}
        className="sutra-nb-output-html"
        dangerouslySetInnerHTML={{ __html: safeHtml }}
      />
    );
  }

  if (data["application/json"] !== undefined) {
    const jsonText =
      typeof data["application/json"] === "string"
        ? data["application/json"]
        : JSON.stringify(data["application/json"], null, 2);
    return (
      <pre key={idx} className="sutra-nb-output-pre sutra-nb-output-json">
        {jsonText}
      </pre>
    );
  }

  if (data["text/plain"] !== undefined) {
    return (
      <pre key={idx} className="sutra-nb-output-pre">
        {normalizeSourceToString(data["text/plain"])}
      </pre>
    );
  }

  return (
    <pre key={idx} className="sutra-nb-output-pre">
      {JSON.stringify(data, null, 2)}
    </pre>
  );
}

export function NotebookOutputRenderer({
  outputs,
}: NotebookOutputRendererProps) {
  if (!outputs || outputs.length === 0) {
    return null;
  }

  return (
    <div className="sutra-nb-outputs" aria-label="Cell outputs">
      {outputs.map((out, idx) => {
        if (out.output_type === "stream") {
          const text = normalizeSourceToString(out.text);
          const isStderr = out.name === "stderr";
          return (
            <pre
              key={idx}
              className={`sutra-nb-output-pre ${
                isStderr ? "is-stderr" : "is-stdout"
              }`}
            >
              {text}
            </pre>
          );
        }

        if (out.output_type === "error") {
          const tracebackLines = Array.isArray(out.traceback)
            ? out.traceback.map((line) => stripAnsi(String(line))).join("\n")
            : `${out.ename ?? "Error"}: ${out.evalue ?? ""}`;
          return (
            <div key={idx} className="sutra-nb-output-error" role="alert">
              <div className="sutra-nb-output-error-head">
                <AlertCircle size={13} strokeWidth={2} />
                <span>
                  {out.ename}: {out.evalue}
                </span>
              </div>
              <pre className="sutra-nb-output-pre is-traceback">
                {tracebackLines}
              </pre>
            </div>
          );
        }

        if (
          out.output_type === "execute_result" ||
          out.output_type === "display_data"
        ) {
          return renderDataBundle(out.data ?? {}, idx);
        }

        return (
          <pre key={idx} className="sutra-nb-output-pre">
            {JSON.stringify(out, null, 2)}
          </pre>
        );
      })}
    </div>
  );
}

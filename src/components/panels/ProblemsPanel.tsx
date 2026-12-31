import { AlertCircle, AlertTriangle, Info, Search } from "lucide-react";
import { useMemo, useState } from "react";
import type { WorkspaceProblemItem } from "@/features/language/useLspWorkspace";

interface ProblemsPanelProps {
  isVisible: boolean;
  problems?: readonly WorkspaceProblemItem[];
  onSelectProblem?: (path: string, line: number, column: number) => void;
}

type SeverityFilter = "all" | "error" | "warning" | "info";

export function ProblemsPanel({
  isVisible,
  problems = [],
  onSelectProblem,
}: ProblemsPanelProps) {
  const [filter, setFilter] = useState<SeverityFilter>("all");
  const [query, setQuery] = useState("");

  const counts = useMemo(() => {
    let errors = 0;
    let warnings = 0;
    let infos = 0;
    for (const p of problems) {
      if (p.diagnostic.severity === 1) errors += 1;
      else if (p.diagnostic.severity === 2) warnings += 1;
      else infos += 1;
    }
    return { errors, warnings, infos };
  }, [problems]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return problems.filter((p) => {
      if (filter === "error" && p.diagnostic.severity !== 1) return false;
      if (filter === "warning" && p.diagnostic.severity !== 2) return false;
      if (filter === "info" && p.diagnostic.severity < 3) return false;
      if (!q) return true;
      return (
        p.diagnostic.message.toLowerCase().includes(q) ||
        p.path.toLowerCase().includes(q) ||
        (p.diagnostic.source ?? "").toLowerCase().includes(q)
      );
    });
  }, [problems, filter, query]);

  return (
    <div
      className="sutra-problems-panel"
      style={{ display: isVisible ? "flex" : "none" }}
      aria-label="Problems Panel"
    >
      <div className="sutra-problems-toolbar">
        <div className="sutra-problems-filters" role="group" aria-label="Severity filter">
          <button
            type="button"
            className={`sutra-btn sutra-btn--sm ${
              filter === "all" ? "sutra-btn--secondary" : "sutra-btn--ghost"
            }`}
            onClick={() => setFilter("all")}
          >
            All ({problems.length})
          </button>
          <button
            type="button"
            className={`sutra-btn sutra-btn--sm ${
              filter === "error" ? "sutra-btn--secondary" : "sutra-btn--ghost"
            }`}
            onClick={() => setFilter("error")}
          >
            <AlertCircle size={12} />
            <span>Errors ({counts.errors})</span>
          </button>
          <button
            type="button"
            className={`sutra-btn sutra-btn--sm ${
              filter === "warning" ? "sutra-btn--secondary" : "sutra-btn--ghost"
            }`}
            onClick={() => setFilter("warning")}
          >
            <AlertTriangle size={12} />
            <span>Warnings ({counts.warnings})</span>
          </button>
          <button
            type="button"
            className={`sutra-btn sutra-btn--sm ${
              filter === "info" ? "sutra-btn--secondary" : "sutra-btn--ghost"
            }`}
            onClick={() => setFilter("info")}
          >
            <Info size={12} />
            <span>Info ({counts.infos})</span>
          </button>
        </div>

        <label className="sutra-problems-search">
          <Search size={12} strokeWidth={1.8} />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter problems..."
            aria-label="Filter problems"
          />
        </label>
      </div>

      <div className="sutra-problems-list" role="list">
        {filtered.length === 0 ? (
          <div className="sutra-problems-empty">
            {problems.length === 0
              ? "No problems have been detected in open workspace files."
              : "No problems match the current filter."}
          </div>
        ) : (
          filtered.map((item) => {
            const sev = item.diagnostic.severity;
            const line = item.diagnostic.range.start.line + 1;
            const col = item.diagnostic.range.start.character + 1;
            const fileName = item.path.replace(/\\/g, "/").split("/").pop() ?? item.path;
            return (
              <button
                key={item.id}
                type="button"
                role="listitem"
                className={`sutra-problem-row is-sev-${sev}`}
                onClick={() => onSelectProblem?.(item.path, line, col)}
                title={`${item.path}:${line}:${col}`}
              >
                <span className="sutra-problem-icon">
                  {sev === 1 ? (
                    <AlertCircle size={13} strokeWidth={2} />
                  ) : sev === 2 ? (
                    <AlertTriangle size={13} strokeWidth={2} />
                  ) : (
                    <Info size={13} strokeWidth={2} />
                  )}
                </span>
                <span className="sutra-problem-msg">
                  {item.diagnostic.message}
                </span>
                <span className="sutra-problem-meta">
                  {item.diagnostic.source ? `${item.diagnostic.source} · ` : ""}
                  {fileName}:{line}:{col}
                </span>
              </button>
            );
          })
        )}
      </div>
    </div>
  );
}

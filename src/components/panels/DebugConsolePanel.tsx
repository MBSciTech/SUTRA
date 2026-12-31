import {
  ArrowDownToLine,
  ArrowRight,
  ArrowUpFromLine,
  Bug,
  Play,
  Square,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import type {
  DapConsoleEntry,
  DapSessionStatus,
} from "@/services/debugging/dapTypes";

interface DebugConsolePanelProps {
  isVisible: boolean;
  status?: DapSessionStatus;
  entries?: DapConsoleEntry[];
  onEvaluate?: (expression: string) => void;
  onClear?: () => void;
  onContinue?: () => void;
  onStepOver?: () => void;
  onStepIn?: () => void;
  onStepOut?: () => void;
  onStop?: () => void;
}

export function DebugConsolePanel({
  isVisible,
  status = "idle",
  entries = [],
  onEvaluate,
  onClear,
  onContinue,
  onStepOver,
  onStepIn,
  onStepOut,
  onStop,
}: DebugConsolePanelProps) {
  const [expr, setExpr] = useState("");
  const isActive =
    status === "starting" || status === "running" || status === "paused";

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const clean = expr.trim();
    if (!clean || !onEvaluate) return;
    setExpr("");
    onEvaluate(clean);
  };

  return (
    <div
      className="sutra-debug-console"
      style={{ display: isVisible ? "flex" : "none" }}
      aria-label="Debug Console Panel"
    >
      <div className="sutra-output-toolbar">
        <span className="sutra-output-title">
          <Bug size={12} strokeWidth={1.8} />
          <span>Debug Console</span>
          <span className={`sutra-debug-status-pill is-${status}`}>{status}</span>
        </span>

        <div className="sutra-dock-controls">
          {isActive ? (
            <>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={status !== "paused"}
                onClick={onContinue}
                title="Continue"
                aria-label="Debug Console Continue"
              >
                <Play size={12} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={status !== "paused"}
                onClick={onStepOver}
                title="Step Over"
                aria-label="Debug Console Step Over"
              >
                <ArrowRight size={12} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={status !== "paused"}
                onClick={onStepIn}
                title="Step Into"
                aria-label="Debug Console Step Into"
              >
                <ArrowDownToLine size={12} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={status !== "paused"}
                onClick={onStepOut}
                title="Step Out"
                aria-label="Debug Console Step Out"
              >
                <ArrowUpFromLine size={12} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={onStop}
                title="Stop Debugging"
                aria-label="Debug Console Stop"
              >
                <Square size={11} />
              </button>
            </>
          ) : null}
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClear}
            title="Clear Debug Console"
            aria-label="Clear Debug Console"
          >
            <Trash2 size={12} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <div className="sutra-output-entries" role="log">
        {entries.length === 0 ? (
          <div className="sutra-output-empty">
            Start a debug session from Run &amp; Debug (`Ctrl+Shift+D`) to
            inspect program output and evaluate expressions.
          </div>
        ) : (
          entries.map((item) => (
            <div
              key={item.id}
              className={`sutra-debug-console-line is-${item.category}`}
            >
              <pre className="sutra-debug-console-pre">{item.text}</pre>
            </div>
          ))
        )}
      </div>

      <form className="sutra-debug-repl-form" onSubmit={handleSubmit}>
        <span className="sutra-debug-repl-prompt">&gt;</span>
        <input
          type="text"
          className="sutra-debug-repl-input is-mono"
          placeholder={
            isActive
              ? "Evaluate expression in active stack frame..."
              : "Start a debug session to evaluate expressions..."
          }
          aria-label="Debug Console REPL input"
          disabled={!isActive}
          value={expr}
          onChange={(e) => setExpr(e.target.value)}
        />
      </form>
    </div>
  );
}

import {
  ArrowDownToLine,
  ArrowRight,
  ArrowUpFromLine,
  Bug,
  ChevronDown,
  ChevronRight,
  CircleDot,
  Pause,
  Play,
  Plus,
  RefreshCw,
  Square,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import type { useDebugWorkspace } from "@/features/debugging/useDebugWorkspace";
import type { DapVariable } from "@/services/debugging/dapTypes";

type DebugHook = ReturnType<typeof useDebugWorkspace>;

interface DebugSidebarProps {
  debug: DebugHook;
  workspaceRoot: string | null;
  onJumpToLocation: (filePath: string, line: number, column?: number) => void;
}

function toRelPath(filePath: string, workspaceRoot: string | null): string {
  if (!workspaceRoot) return filePath;
  const nFile = filePath.replace(/\\/g, "/");
  const nWs = workspaceRoot.replace(/\\/g, "/").replace(/\/+$/, "");
  if (nFile.toLowerCase().startsWith(`${nWs.toLowerCase()}/`)) {
    return nFile.slice(nWs.length + 1);
  }
  return filePath;
}

function VariableNode({
  variable,
  variablesByRef,
  onExpand,
  depth = 0,
}: {
  variable: DapVariable;
  variablesByRef: Record<number, DapVariable[]>;
  onExpand: (variablesReference: number) => void;
  depth?: number;
}) {
  const [open, setOpen] = useState(false);
  const expandable = variable.variablesReference > 0;
  const children = expandable
    ? (variablesByRef[variable.variablesReference] ?? [])
    : [];

  return (
    <div className="sutra-debug-var-wrap">
      <div
        className="sutra-debug-var-row"
        style={{ paddingLeft: `${depth * 12 + 4}px` }}
      >
        {expandable ? (
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => {
              const next = !open;
              setOpen(next);
              if (next) onExpand(variable.variablesReference);
            }}
            aria-label={`Toggle ${variable.name}`}
          >
            {open ? <ChevronDown size={11} /> : <ChevronRight size={11} />}
          </button>
        ) : (
          <span className="sutra-debug-var-spacer" />
        )}
        <span className="sutra-debug-var-name is-mono">{variable.name}:</span>
        <span className="sutra-debug-var-val is-mono" title={variable.value}>
          {variable.value}
        </span>
        {variable.type ? (
          <span className="sutra-debug-var-type">{variable.type}</span>
        ) : null}
      </div>
      {open && children.length > 0 ? (
        <div>
          {children.map((child, idx) => (
            <VariableNode
              key={`${child.name}-${idx}`}
              variable={child}
              variablesByRef={variablesByRef}
              onExpand={onExpand}
              depth={depth + 1}
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}

export function DebugSidebar({
  debug,
  workspaceRoot,
  onJumpToLocation,
}: DebugSidebarProps) {
  const [argsDraft, setArgsDraft] = useState(debug.launchConfig.args.join(" "));
  const [watchDraft, setWatchDraft] = useState("");
  const [openSections, setOpenSections] = useState<Record<string, boolean>>({
    breakpoints: true,
    callStack: true,
    variables: true,
    watch: true,
  });

  const toggleSection = (key: string) => {
    setOpenSections((prev) => ({ ...prev, [key]: !prev[key] }));
  };

  const selectedAdapter =
    debug.adapters.find((a) => a.id === debug.launchConfig.adapterId) ?? null;

  return (
    <div className="sutra-debug-sidebar" aria-label="Run and Debug Sidebar">
      <div className="sutra-sidebar-header">
        <div className="sutra-sidebar-title-wrap">
          <span className="sutra-sidebar-kicker">Run &amp; Debug</span>
          <span className={`sutra-debug-status-pill is-${debug.status}`}>
            {debug.status}
          </span>
        </div>
        <div className="sutra-sidebar-actions">
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => {
              void debug.refreshAdapters();
            }}
            title="Refresh Debug Adapters"
            aria-label="Refresh Debug Adapters"
          >
            <RefreshCw size={13} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <div className="sutra-debug-launch-box">
        <div className="sutra-debug-form-row">
          <label className="sutra-debug-label" htmlFor="sutra-dbg-adapter">
            Adapter
          </label>
          <select
            id="sutra-dbg-adapter"
            className="sutra-status-select"
            value={debug.launchConfig.adapterId}
            disabled={debug.isSessionActive}
            onChange={(e) =>
              debug.setLaunchConfig((prev) => ({
                ...prev,
                adapterId: e.target.value,
              }))
            }
          >
            {debug.adapters.length > 0 ? (
              debug.adapters.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.displayName} {a.available ? "" : "(not found)"}
                </option>
              ))
            ) : (
              <option value="python">Python (debugpy)</option>
            )}
          </select>
        </div>

        <div className="sutra-debug-form-row">
          <label className="sutra-debug-label" htmlFor="sutra-dbg-program">
            Program
          </label>
          <input
            id="sutra-dbg-program"
            type="text"
            className="sutra-lsp-path-input is-mono"
            placeholder="Path to script or binary..."
            value={debug.launchConfig.program ?? ""}
            disabled={debug.isSessionActive}
            onChange={(e) =>
              debug.setLaunchConfig((prev) => ({
                ...prev,
                sessionName: "Custom",
                program: e.target.value,
              }))
            }
          />
        </div>

        <div className="sutra-debug-form-row">
          <label className="sutra-debug-label" htmlFor="sutra-dbg-args">
            Args
          </label>
          <input
            id="sutra-dbg-args"
            type="text"
            className="sutra-lsp-path-input is-mono"
            placeholder="Optional arguments..."
            value={argsDraft}
            disabled={debug.isSessionActive}
            onChange={(e) => {
              const raw = e.target.value;
              setArgsDraft(raw);
              const parsed = raw
                .trim()
                .split(/\s+/)
                .filter((s) => s.length > 0);
              debug.setLaunchConfig((prev) => ({ ...prev, args: parsed }));
            }}
          />
        </div>

        <div className="sutra-debug-launch-actions">
          {!debug.isSessionActive ? (
            <button
              type="button"
              className="sutra-btn sutra-btn--primary sutra-btn--sm"
              onClick={() => {
                void debug.startDebugging();
              }}
              aria-label="Start Debugging"
            >
              <Play size={12} strokeWidth={2} />
              <span>Start Debugging</span>
            </button>
          ) : (
            <div className="sutra-debug-transport-bar" role="toolbar" aria-label="Debug Controls">
              {debug.status === "paused" ? (
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => {
                    void debug.continueRun();
                  }}
                  title="Continue"
                  aria-label="Continue"
                >
                  <Play size={13} strokeWidth={1.9} />
                </button>
              ) : (
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => {
                    void debug.pauseRun();
                  }}
                  title="Pause"
                  aria-label="Pause"
                >
                  <Pause size={13} strokeWidth={1.9} />
                </button>
              )}
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={debug.status !== "paused"}
                onClick={() => {
                  void debug.stepOver();
                }}
                title="Step Over"
                aria-label="Step Over"
              >
                <ArrowRight size={13} strokeWidth={1.9} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={debug.status !== "paused"}
                onClick={() => {
                  void debug.stepIn();
                }}
                title="Step Into"
                aria-label="Step Into"
              >
                <ArrowDownToLine size={13} strokeWidth={1.9} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                disabled={debug.status !== "paused"}
                onClick={() => {
                  void debug.stepOut();
                }}
                title="Step Out"
                aria-label="Step Out"
              >
                <ArrowUpFromLine size={13} strokeWidth={1.9} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={() => {
                  void debug.stopDebugging();
                }}
                title="Stop Debugging"
                aria-label="Stop Debugging"
              >
                <Square size={12} strokeWidth={2} />
              </button>
            </div>
          )}

          <label className="sutra-debug-check-label">
            <input
              type="checkbox"
              checked={Boolean(debug.launchConfig.stopOnEntry)}
              disabled={debug.isSessionActive}
              onChange={(e) =>
                debug.setLaunchConfig((prev) => ({
                  ...prev,
                  stopOnEntry: e.target.checked,
                }))
              }
            />
            <span>Stop on entry</span>
          </label>
        </div>

        {selectedAdapter && !selectedAdapter.available ? (
          <div className="sutra-debug-adapter-hint">
            <Bug size={12} strokeWidth={1.8} />
            <span>
              Adapter missing: <code>{selectedAdapter.installHint}</code>
            </span>
          </div>
        ) : null}

        {debug.statusMessage ? (
          <div className="sutra-debug-status-msg">{debug.statusMessage}</div>
        ) : null}
      </div>

      <div className="sutra-debug-sections">
        {/* Call Stack */}
        <section className="sutra-debug-section" aria-label="Call Stack">
          <button
            type="button"
            className="sutra-debug-section-head"
            onClick={() => toggleSection("callStack")}
          >
            {openSections.callStack ? (
              <ChevronDown size={12} />
            ) : (
              <ChevronRight size={12} />
            )}
            <span>Call Stack</span>
            {debug.stackFrames.length > 0 ? (
              <span className="sutra-dock-badge">{debug.stackFrames.length}</span>
            ) : null}
          </button>
          {openSections.callStack ? (
            <div className="sutra-debug-section-body">
              {debug.threads.length > 1 ? (
                <select
                  className="sutra-status-select"
                  aria-label="Debug Thread"
                  value={debug.activeThreadId ?? ""}
                  onChange={(e) => debug.setActiveThreadId(Number(e.target.value))}
                >
                  {debug.threads.map((t) => (
                    <option key={t.id} value={t.id}>
                      {t.name} (#{t.id})
                    </option>
                  ))}
                </select>
              ) : null}
              {debug.stackFrames.length === 0 ? (
                <div className="sutra-debug-empty">
                  {debug.status === "paused"
                    ? "No stack frames available."
                    : "Pause or hit a breakpoint to inspect the call stack."}
                </div>
              ) : (
                debug.stackFrames.map((frame) => {
                  const active = frame.id === debug.activeFrameId;
                  const fileLabel = frame.sourcePath
                    ? toRelPath(frame.sourcePath, workspaceRoot)
                    : frame.sourceName ?? "<unknown>";
                  return (
                    <button
                      key={frame.id}
                      type="button"
                      className={`sutra-debug-frame-row ${active ? "is-active" : ""}`}
                      onClick={() => {
                        void debug.selectFrame(frame);
                      }}
                    >
                      <span className="sutra-debug-frame-name is-mono">
                        {frame.name}
                      </span>
                      <span className="sutra-debug-frame-loc is-mono">
                        {fileLabel}:{frame.line}
                      </span>
                    </button>
                  );
                })
              )}
            </div>
          ) : null}
        </section>

        {/* Variables */}
        <section className="sutra-debug-section" aria-label="Variables">
          <button
            type="button"
            className="sutra-debug-section-head"
            onClick={() => toggleSection("variables")}
          >
            {openSections.variables ? (
              <ChevronDown size={12} />
            ) : (
              <ChevronRight size={12} />
            )}
            <span>Variables</span>
          </button>
          {openSections.variables ? (
            <div className="sutra-debug-section-body">
              {debug.scopes.length === 0 ? (
                <div className="sutra-debug-empty">
                  No active frame variables.
                </div>
              ) : (
                debug.scopes.map((sc) => {
                  const vars = debug.variablesByRef[sc.variablesReference] ?? [];
                  return (
                    <div key={sc.variablesReference} className="sutra-debug-scope-group">
                      <div className="sutra-debug-scope-title">{sc.name}</div>
                      {vars.length === 0 ? (
                        <div className="sutra-debug-empty">Empty</div>
                      ) : (
                        vars.map((v, idx) => (
                          <VariableNode
                            key={`${v.name}-${idx}`}
                            variable={v}
                            variablesByRef={debug.variablesByRef}
                            onExpand={(ref) => {
                              void debug.expandVariable(ref);
                            }}
                          />
                        ))
                      )}
                    </div>
                  );
                })
              )}
            </div>
          ) : null}
        </section>

        {/* Watch */}
        <section className="sutra-debug-section" aria-label="Watch Expressions">
          <button
            type="button"
            className="sutra-debug-section-head"
            onClick={() => toggleSection("watch")}
          >
            {openSections.watch ? (
              <ChevronDown size={12} />
            ) : (
              <ChevronRight size={12} />
            )}
            <span>Watch</span>
          </button>
          {openSections.watch ? (
            <div className="sutra-debug-section-body">
              <form
                className="sutra-debug-watch-add"
                onSubmit={(e) => {
                  e.preventDefault();
                  const clean = watchDraft.trim();
                  if (!clean) return;
                  setWatchDraft("");
                  void debug.addWatch(clean);
                }}
              >
                <input
                  type="text"
                  className="sutra-lsp-path-input is-mono"
                  placeholder="Add watch expression..."
                  aria-label="Add watch expression"
                  value={watchDraft}
                  onChange={(e) => setWatchDraft(e.target.value)}
                />
                <button
                  type="submit"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  aria-label="Add Watch"
                >
                  <Plus size={12} strokeWidth={1.8} />
                </button>
              </form>
              {debug.watches.map((w) => (
                <div key={w.id} className="sutra-debug-watch-row">
                  <span className="sutra-debug-var-name is-mono">
                    {w.expression} =
                  </span>
                  <span className="sutra-debug-var-val is-mono">
                    {w.error ? `(${w.error})` : (w.value ?? "<not evaluated>")}
                  </span>
                  <button
                    type="button"
                    className="sutra-icon-btn sutra-icon-btn--compact"
                    onClick={() => debug.removeWatch(w.id)}
                    aria-label={`Remove watch ${w.expression}`}
                  >
                    <Trash2 size={11} />
                  </button>
                </div>
              ))}
            </div>
          ) : null}
        </section>

        {/* Breakpoints */}
        <section className="sutra-debug-section" aria-label="Breakpoints">
          <button
            type="button"
            className="sutra-debug-section-head"
            onClick={() => toggleSection("breakpoints")}
          >
            {openSections.breakpoints ? (
              <ChevronDown size={12} />
            ) : (
              <ChevronRight size={12} />
            )}
            <span>Breakpoints</span>
            {debug.allBreakpoints.length > 0 ? (
              <span className="sutra-dock-badge">
                {debug.allBreakpoints.length}
              </span>
            ) : null}
          </button>
          {openSections.breakpoints ? (
            <div className="sutra-debug-section-body">
              {debug.allBreakpoints.length === 0 ? (
                <div className="sutra-debug-empty">
                  Click the editor left gutter to set a breakpoint.
                </div>
              ) : (
                debug.allBreakpoints.map((bp) => (
                  <div key={bp.id} className="sutra-debug-bp-row">
                    <input
                      type="checkbox"
                      checked={bp.enabled}
                      onChange={() =>
                        debug.toggleBreakpointEnabled(bp.path, bp.line)
                      }
                      aria-label={`Toggle breakpoint at ${bp.path}:${bp.line}`}
                    />
                    <button
                      type="button"
                      className="sutra-debug-bp-jump is-mono"
                      onClick={() => onJumpToLocation(bp.path, bp.line, 1)}
                    >
                      <CircleDot size={11} className="is-bp-icon" />
                      <span>
                        {toRelPath(bp.path, workspaceRoot)}:{bp.line}
                      </span>
                    </button>
                    <button
                      type="button"
                      className="sutra-icon-btn sutra-icon-btn--compact"
                      onClick={() => debug.removeBreakpoint(bp.path, bp.line)}
                      aria-label={`Remove breakpoint ${bp.path}:${bp.line}`}
                    >
                      <Trash2 size={11} />
                    </button>
                  </div>
                ))
              )}
            </div>
          ) : null}
        </section>
      </div>
    </div>
  );
}

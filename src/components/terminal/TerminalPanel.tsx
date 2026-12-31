import {
  ChevronDown,
  Eraser,
  Pencil,
  Plus,
  RotateCcw,
  Terminal as TerminalIcon,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { TerminalViewport } from "@/components/terminal/TerminalViewport";
import type { TerminalViewportHandle } from "@/features/terminal/useTerminalSessions";
import type { SutraTheme } from "@/services/settings/themeService";
import type {
  DiscoveredShell,
  TerminalSessionInfo,
} from "@/services/terminal/terminalTypes";

interface TerminalPanelProps {
  isVisible: boolean;
  theme: SutraTheme;
  shells: DiscoveredShell[];
  preferredShellId: string | null;
  sessions: TerminalSessionInfo[];
  activeSessionId: string | null;
  onSelectSession: (id: string) => void;
  onCreateSession: (shellId?: string) => void;
  onSetPreferredShell: (shellId: string) => void;
  onRenameSession: (id: string, name: string) => void;
  onCloseSession: (id: string) => void;
  onRestartSession: (id: string) => void;
  onClearSession: (id: string) => void;
  onInput: (id: string, data: string) => void;
  onResize: (id: string, cols: number, rows: number) => void;
  registerViewport: (
    sessionId: string,
    handle: TerminalViewportHandle | null,
  ) => void;
}

export function TerminalPanel({
  isVisible,
  theme,
  shells,
  preferredShellId,
  sessions,
  activeSessionId,
  onSelectSession,
  onCreateSession,
  onSetPreferredShell,
  onRenameSession,
  onCloseSession,
  onRestartSession,
  onClearSession,
  onInput,
  onResize,
  registerViewport,
}: TerminalPanelProps) {
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingName, setEditingName] = useState("");
  const [shellMenuOpen, setShellMenuOpen] = useState(false);
  const shellMenuWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!shellMenuOpen) return;
    const handleOutside = (ev: MouseEvent) => {
      if (
        shellMenuWrapRef.current &&
        !shellMenuWrapRef.current.contains(ev.target as Node)
      ) {
        setShellMenuOpen(false);
      }
    };
    window.addEventListener("mousedown", handleOutside);
    return () => window.removeEventListener("mousedown", handleOutside);
  }, [shellMenuOpen]);

  const activeSession =
    sessions.find((s) => s.id === activeSessionId) ?? sessions[0] ?? null;

  const commitRename = () => {
    if (editingId && editingName.trim()) {
      onRenameSession(editingId, editingName.trim());
    }
    setEditingId(null);
  };

  return (
    <div
      className="sutra-terminal-panel"
      style={{ display: isVisible ? "flex" : "none" }}
      aria-label="Terminal workspace"
    >
      <div className="sutra-terminal-toolbar">
        <div
          className="sutra-terminal-tabs"
          role="tablist"
          aria-label="Terminal sessions"
        >
          {sessions.map((session) => {
            const isActive = activeSession?.id === session.id;
            const isEditing = editingId === session.id;
            return (
              <div
                key={session.id}
                role="tab"
                aria-selected={isActive}
                tabIndex={0}
                className={`sutra-terminal-tab ${isActive ? "is-active" : ""}`}
                onClick={() => onSelectSession(session.id)}
                onDoubleClick={() => {
                  setEditingId(session.id);
                  setEditingName(session.name);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onSelectSession(session.id);
                  }
                }}
                title={`${session.shellName} — ${session.cwd}`}
              >
                <span
                  className={`sutra-terminal-dot ${
                    session.state === "running" ? "is-running" : "is-exited"
                  }`}
                  aria-hidden="true"
                />
                {isEditing ? (
                  <input
                    type="text"
                    className="sutra-terminal-rename-input"
                    value={editingName}
                    autoFocus
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => setEditingName(e.target.value)}
                    onBlur={commitRename}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        commitRename();
                      } else if (e.key === "Escape") {
                        e.preventDefault();
                        setEditingId(null);
                      }
                    }}
                  />
                ) : (
                  <span className="sutra-terminal-tab-label">
                    {session.name}
                  </span>
                )}
                <button
                  type="button"
                  className="sutra-terminal-tab-close"
                  onClick={(e) => {
                    e.stopPropagation();
                    onCloseSession(session.id);
                  }}
                  title={`Close ${session.name}`}
                  aria-label={`Close ${session.name}`}
                >
                  <X size={12} strokeWidth={1.8} />
                </button>
              </div>
            );
          })}
        </div>

        <div className="sutra-terminal-actions">
          <div className="sutra-terminal-new-group" ref={shellMenuWrapRef}>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={() => {
                setShellMenuOpen(false);
                onCreateSession();
              }}
              title="New Terminal"
              aria-label="New Terminal"
            >
              <Plus size={14} strokeWidth={1.75} />
            </button>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={() => setShellMenuOpen((prev) => !prev)}
              title="Launch Shell Profile"
              aria-label="Select Shell Profile"
              aria-expanded={shellMenuOpen}
            >
              <ChevronDown size={13} strokeWidth={1.75} />
            </button>

            {shellMenuOpen ? (
              <div
                className="sutra-shell-menu"
                role="menu"
                aria-label="Available shells"
              >
                <div className="sutra-shell-menu-header">Discovered Shells</div>
                {shells.map((shell) => {
                  const isPreferred = preferredShellId
                    ? shell.id === preferredShellId
                    : shell.isDefault;
                  return (
                    <div key={shell.id} className="sutra-shell-menu-row">
                      <button
                        type="button"
                        role="menuitem"
                        className="sutra-shell-menu-item"
                        onClick={() => {
                          setShellMenuOpen(false);
                          onCreateSession(shell.id);
                        }}
                      >
                        <TerminalIcon size={13} strokeWidth={1.75} />
                        <span className="sutra-shell-menu-name">
                          {shell.name}
                        </span>
                        {shell.version ? (
                          <span className="sutra-shell-menu-ver">
                            {shell.version}
                          </span>
                        ) : null}
                      </button>
                      <button
                        type="button"
                        className={`sutra-shell-default-btn ${
                          isPreferred ? "is-default" : ""
                        }`}
                        onClick={() => {
                          onSetPreferredShell(shell.id);
                          setShellMenuOpen(false);
                        }}
                        title="Set as default terminal shell"
                      >
                        {isPreferred ? "Default" : "Set Default"}
                      </button>
                    </div>
                  );
                })}
                {shells.length === 0 ? (
                  <div className="sutra-shell-menu-empty">
                    No shells reported yet.
                  </div>
                ) : null}
              </div>
            ) : null}
          </div>

          {activeSession ? (
            <>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={() => {
                  setEditingId(activeSession.id);
                  setEditingName(activeSession.name);
                }}
                title="Rename Terminal"
                aria-label="Rename Terminal"
              >
                <Pencil size={13} strokeWidth={1.75} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={() => onClearSession(activeSession.id)}
                title="Clear Terminal"
                aria-label="Clear Terminal"
              >
                <Eraser size={13} strokeWidth={1.75} />
              </button>
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={() => onRestartSession(activeSession.id)}
                title="Restart Terminal"
                aria-label="Restart Terminal"
              >
                <RotateCcw size={13} strokeWidth={1.75} />
              </button>
            </>
          ) : null}
        </div>
      </div>

      {activeSession?.state === "exited" ? (
        <div className="sutra-terminal-exit-bar" role="status">
          <span>
            Process exited (code {activeSession.exitCode ?? "unknown"}).
          </span>
          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--xs"
            onClick={() => onRestartSession(activeSession.id)}
          >
            Restart Shell
          </button>
        </div>
      ) : null}

      <div className="sutra-terminal-body">
        {sessions.length === 0 ? (
          <div className="sutra-panel-empty">
            <p>No terminal sessions open.</p>
            <button
              type="button"
              className="sutra-btn sutra-btn--primary"
              onClick={() => onCreateSession()}
            >
              Launch Terminal
            </button>
          </div>
        ) : (
          sessions.map((session) => (
            <TerminalViewport
              key={session.id}
              sessionId={session.id}
              isActive={isVisible && activeSession?.id === session.id}
              theme={theme}
              onInput={onInput}
              onResize={onResize}
              registerViewport={registerViewport}
            />
          ))
        )}
      </div>
    </div>
  );
}

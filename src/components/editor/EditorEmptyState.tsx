import {
  AlertCircle,
  ArrowRight,
  FilePlus,
  Folder,
  FolderInput,
  FolderOpen,
  X,
} from "lucide-react";
import type {
  RecentWorkspaceStatus,
  WorkspaceInfo,
} from "@/services/workspace/workspaceTypes";
import type { AppInfo } from "@/types/app";

interface EditorEmptyStateProps {
  appInfo: AppInfo | null;
  backendError: string | null;
  workspace: WorkspaceInfo | null;
  recentWorkspaces: readonly RecentWorkspaceStatus[];
  missingWorkspacePath: string | null;
  onNewFile: () => void;
  onOpenFile: () => void;
  onOpenFolder: () => void;
  onOpenRecentWorkspace: (path: string) => void;
  onRemoveRecentWorkspace: (path: string) => void;
}

function SutraThreadMark() {
  return (
    <svg
      width="28"
      height="28"
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className="sutra-thread-svg"
    >
      <path
        d="M12 2L22 12L12 22L2 12Z"
        stroke="currentColor"
        strokeWidth="1.2"
        strokeOpacity="0.45"
      />
      <path
        className="sutra-thread-wave"
        d="M4.5 16.5C8.5 16.5 8.5 7.5 12.5 7.5C16.2 7.5 16.2 14 19.5 14"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
      <circle cx="4.5" cy="16.5" r="1.9" fill="currentColor" />
      <circle cx="12.5" cy="7.5" r="1.9" fill="currentColor" />
      <circle cx="19.5" cy="14" r="1.9" fill="currentColor" />
    </svg>
  );
}

function SutraJaaliBackdrop() {
  return (
    <div className="sutra-jaali-backdrop" aria-hidden="true">
      <svg
        className="sutra-yantra-rings"
        viewBox="0 0 400 400"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
      >
        <circle cx="200" cy="200" r="176" stroke="currentColor" strokeWidth="0.7" strokeDasharray="3 7" />
        <circle cx="200" cy="200" r="138" stroke="currentColor" strokeWidth="0.8" />
        <circle cx="200" cy="200" r="96" stroke="currentColor" strokeWidth="0.65" strokeDasharray="6 4" />
        {/* Ashtadal / 8-fold Jaali geometric lattice */}
        <rect
          x="74"
          y="74"
          width="252"
          height="252"
          stroke="currentColor"
          strokeWidth="0.7"
        />
        <rect
          x="74"
          y="74"
          width="252"
          height="252"
          transform="rotate(45 200 200)"
          stroke="currentColor"
          strokeWidth="0.7"
        />
        <path
          d="M200 18L382 200L200 382L18 200Z"
          stroke="currentColor"
          strokeWidth="0.6"
        />
        <line x1="200" y1="12" x2="200" y2="388" stroke="currentColor" strokeWidth="0.45" />
        <line x1="12" y1="200" x2="388" y2="200" stroke="currentColor" strokeWidth="0.45" />
      </svg>
    </div>
  );
}

const SHORTCUT_HINTS = [
  { label: "Command Palette", keys: "Ctrl+Shift+P" },
  { label: "Quick Open File", keys: "Ctrl+P" },
  { label: "Workspace Search", keys: "Ctrl+Shift+F" },
  { label: "Go to Line", keys: "Ctrl+G" },
  { label: "Toggle Sidebar", keys: "Ctrl+B" },
  { label: "Save / Reopen Tab", keys: "Ctrl+S / Ctrl+Shift+T" },
];

export function EditorEmptyState({
  appInfo,
  backendError,
  workspace,
  recentWorkspaces,
  missingWorkspacePath,
  onNewFile,
  onOpenFile,
  onOpenFolder,
  onOpenRecentWorkspace,
  onRemoveRecentWorkspace,
}: EditorEmptyStateProps) {
  const resumableWorkspace =
    !workspace && recentWorkspaces.find((w) => w.exists && w.isAccessible);

  return (
    <section
      className="sutra-empty-state"
      aria-label={
        workspace ? "SUTRA Editor Empty State" : "SUTRA Welcome Screen"
      }
    >
      <SutraJaaliBackdrop />
      <div className="sutra-empty-card">
        <div className="sutra-empty-brand">
          <div className="sutra-empty-mark">
            <SutraThreadMark />
          </div>
          <div>
            <h1 className="sutra-empty-title">
              SUTRA <span className="sutra-empty-sanskrit">सूत्र</span>
            </h1>
            <p className="sutra-empty-subtitle">
              {workspace
                ? `Workspace: ${workspace.name}`
                : "The Developer Environment"}
            </p>
          </div>
        </div>

        <div className="sutra-ornament-rule" aria-hidden="true">
          <span className="sutra-ornament-line" />
          <span className="sutra-ornament-knot" />
          <span className="sutra-ornament-line" />
        </div>

        {missingWorkspacePath && !workspace ? (
          <div className="sutra-welcome-warning" role="status">
            <AlertCircle size={15} strokeWidth={1.8} />
            <span>
              Previous workspace is no longer accessible:{" "}
              <code>{missingWorkspacePath}</code>
            </span>
          </div>
        ) : null}

        <div className="sutra-empty-actions">
          {!workspace ? (
            <button
              type="button"
              className="sutra-btn sutra-btn--primary"
              onClick={onOpenFolder}
            >
              <FolderInput size={15} strokeWidth={1.8} />
              <span>Open Folder</span>
            </button>
          ) : null}

          <button
            type="button"
            className={`sutra-btn ${
              workspace ? "sutra-btn--primary" : "sutra-btn--secondary"
            }`}
            onClick={onNewFile}
          >
            <FilePlus size={15} strokeWidth={1.8} />
            <span>New File</span>
            <kbd>Ctrl+N</kbd>
          </button>

          <button
            type="button"
            className="sutra-btn sutra-btn--secondary"
            onClick={onOpenFile}
          >
            <FolderOpen size={15} strokeWidth={1.8} />
            <span>Open File</span>
            <kbd>Ctrl+O</kbd>
          </button>
        </div>

        {resumableWorkspace ? (
          <button
            type="button"
            className="sutra-continue-card"
            onClick={() => onOpenRecentWorkspace(resumableWorkspace.rootPath)}
          >
            <div className="sutra-continue-text">
              <span className="sutra-continue-label">
                Continue where you left off
              </span>
              <span className="sutra-continue-name">
                {resumableWorkspace.name}
              </span>
              <span className="sutra-continue-path">
                {resumableWorkspace.rootPath}
              </span>
            </div>
            <ArrowRight size={16} strokeWidth={1.8} />
          </button>
        ) : null}

        {!workspace && recentWorkspaces.length > 0 ? (
          <div className="sutra-recent-section">
            <h2 className="sutra-recent-heading">Recent Workspaces</h2>
            <ul className="sutra-recent-list">
              {recentWorkspaces.slice(0, 6).map((item) => {
                const isAvailable = item.exists && item.isAccessible;
                return (
                  <li key={item.rootPath} className="sutra-recent-item">
                    <button
                      type="button"
                      className="sutra-recent-btn"
                      disabled={!isAvailable}
                      title={
                        isAvailable
                          ? item.rootPath
                          : `${item.rootPath} (Missing or inaccessible)`
                      }
                      onClick={() => onOpenRecentWorkspace(item.rootPath)}
                    >
                      <Folder size={14} strokeWidth={1.75} />
                      <span className="sutra-recent-name">{item.name}</span>
                      <span className="sutra-recent-path">{item.rootPath}</span>
                      {!isAvailable ? (
                        <span className="sutra-recent-missing">Missing</span>
                      ) : null}
                    </button>
                    <button
                      type="button"
                      className="sutra-recent-remove"
                      aria-label={`Remove ${item.name} from recent workspaces`}
                      title="Remove from Recent"
                      onClick={() => onRemoveRecentWorkspace(item.rootPath)}
                    >
                      <X size={13} strokeWidth={1.8} />
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>
        ) : null}

        <dl className="sutra-shortcut-grid">
          {SHORTCUT_HINTS.map((hint) => (
            <div key={hint.label} className="sutra-shortcut-row">
              <dt>{hint.label}</dt>
              <dd>
                <kbd>{hint.keys}</kbd>
              </dd>
            </div>
          ))}
        </dl>

        <div className="sutra-empty-runtime">
          {appInfo ? (
            <span>
              Runtime verified: {appInfo.name} v{appInfo.version} ·{" "}
              {appInfo.platform}
            </span>
          ) : backendError ? (
            <span className="is-error">
              Backend IPC unavailable: {backendError}
            </span>
          ) : (
            <span>Connecting to SUTRA runtime...</span>
          )}
        </div>
      </div>
    </section>
  );
}

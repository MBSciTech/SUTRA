import { FilePlus, FolderOpen } from "lucide-react";
import type { AppInfo } from "@/types/app";

interface EditorEmptyStateProps {
  appInfo: AppInfo | null;
  backendError: string | null;
  onNewFile: () => void;
  onOpenFile: () => void;
}

function SutraThreadMark() {
  return (
    <svg
      width="26"
      height="26"
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
    >
      <path
        d="M4 17C8.5 17 8.5 7 13 7C16.5 7 16.5 14 20 14"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
      />
      <circle cx="4" cy="17" r="2" fill="currentColor" />
      <circle cx="13" cy="7" r="2" fill="currentColor" />
      <circle cx="20" cy="14" r="2" fill="currentColor" />
    </svg>
  );
}

const SHORTCUT_HINTS = [
  { label: "New File", keys: "Ctrl+N" },
  { label: "Open File", keys: "Ctrl+O" },
  { label: "Save", keys: "Ctrl+S" },
  { label: "Find / Replace", keys: "Ctrl+F / Ctrl+H" },
  { label: "Toggle Comment", keys: "Ctrl+/" },
  { label: "Switch Tab", keys: "Ctrl+Tab" },
];

export function EditorEmptyState({
  appInfo,
  backendError,
  onNewFile,
  onOpenFile,
}: EditorEmptyStateProps) {
  return (
    <section className="sutra-empty-state" aria-label="SUTRA Editor Empty State">
      <div className="sutra-empty-card">
        <div className="sutra-empty-brand">
          <div className="sutra-empty-mark">
            <SutraThreadMark />
          </div>
          <div>
            <h1 className="sutra-empty-title">
              SUTRA <span className="sutra-empty-sanskrit">सूत्र</span>
            </h1>
            <p className="sutra-empty-subtitle">The Developer Environment</p>
          </div>
        </div>

        <div className="sutra-empty-actions">
          <button
            type="button"
            className="sutra-btn sutra-btn--primary"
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
            <span className="is-error">Backend IPC unavailable: {backendError}</span>
          ) : (
            <span>Connecting to SUTRA runtime...</span>
          )}
        </div>
      </div>
    </section>
  );
}

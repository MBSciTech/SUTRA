import type { AppInfo } from "@/types/app";

interface WelcomeScreenProps {
  appInfo: AppInfo | null;
  isLoading: boolean;
  error: string | null;
  onRetry: () => void;
}

function SutraThreadMark() {
  return (
    <svg
      width="24"
      height="24"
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

export function WelcomeScreen({
  appInfo,
  isLoading,
  error,
  onRetry,
}: WelcomeScreenProps) {
  const statusBadge = isLoading ? (
    <span className="sutra-badge sutra-badge--loading">Connecting...</span>
  ) : error ? (
    <span className="sutra-badge sutra-badge--error">IPC Unavailable</span>
  ) : (
    <span className="sutra-badge sutra-badge--ok">Backend Connected</span>
  );

  return (
    <section className="sutra-welcome" aria-label="Welcome to SUTRA">
      <header className="sutra-brand">
        <div className="sutra-brand-mark">
          <SutraThreadMark />
        </div>
        <div>
          <div className="sutra-brand-title-row">
            <h1 className="sutra-brand-title">SUTRA</h1>
            <span className="sutra-brand-sanskrit" lang="sa">
              सूत्र
            </span>
          </div>
          <p className="sutra-brand-tagline">The Developer Environment</p>
        </div>
      </header>

      <p className="sutra-description">
        Cross-platform desktop foundation built with Tauri 2, Rust, React, and
        TypeScript. Ready for modular workspace, editor, terminal, and language
        intelligence milestones.
      </p>

      <div className="sutra-runtime-panel">
        <div className="sutra-runtime-header">
          <h2 className="sutra-runtime-heading">Runtime Verification</h2>
          {statusBadge}
        </div>

        {error ? (
          <div className="sutra-error-box" role="alert">
            <span>{error}</span>
            <button type="button" className="sutra-button" onClick={onRetry}>
              Retry
            </button>
          </div>
        ) : (
          <dl className="sutra-info-grid">
            <div className="sutra-info-item">
              <dt>Application</dt>
              <dd>{appInfo?.name ?? "—"}</dd>
            </div>
            <div className="sutra-info-item">
              <dt>Version</dt>
              <dd>{appInfo?.version ?? "—"}</dd>
            </div>
            <div className="sutra-info-item">
              <dt>Platform</dt>
              <dd>{appInfo?.platform ?? "—"}</dd>
            </div>
          </dl>
        )}
      </div>
    </section>
  );
}

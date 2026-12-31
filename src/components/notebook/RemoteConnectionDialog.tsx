import {
  AlertTriangle,
  CheckCircle2,
  Cloud,
  Eye,
  EyeOff,
  PlugZap,
  Power,
  RefreshCw,
  ShieldCheck,
  Trash2,
  X,
} from "lucide-react";
import { useEffect, useState } from "react";
import { RuntimeInfoPanel } from "@/components/notebook/RuntimeInfoPanel";
import type {
  RemoteConnectRequest,
  RemoteConnectionStatus,
  RemoteConnectionTestResult,
  RemoteProfileSummary,
  RemoteProviderId,
  RemoteRuntimeInfo,
} from "@/features/notebook/runtime/remoteConnectionTypes";
import { listRemoteRuntimeProviders } from "@/features/notebook/runtime/runtimeRegistry";
import { validateRemoteEndpointClient } from "@/features/notebook/runtime/remoteRuntimeProvider";

interface RemoteConnectionDialogProps {
  isOpen: boolean;
  initialTab?: "connection" | "runtime";
  profiles: RemoteProfileSummary[];
  activeProfileId: string | null;
  connectionStatus: RemoteConnectionStatus;
  runtimeInfo: RemoteRuntimeInfo | null;
  lastError: string | null;
  isBusy: boolean;
  isInspecting: boolean;
  onClose: () => void;
  onTestConnection: (
    providerId: RemoteProviderId,
    url: string,
    token: string,
  ) => Promise<RemoteConnectionTestResult>;
  onConnect: (req: RemoteConnectRequest) => Promise<void>;
  onReconnectSaved: (profile: RemoteProfileSummary) => Promise<void>;
  onDisconnect: (profileId: string) => Promise<void>;
  onDeleteProfile: (profileId: string) => Promise<void>;
  onShutdownRemoteKernel: () => Promise<void>;
  onRefreshInspection: () => void;
}

export function RemoteConnectionDialog({
  isOpen,
  initialTab = "connection",
  profiles,
  activeProfileId,
  connectionStatus,
  runtimeInfo,
  lastError,
  isBusy,
  isInspecting,
  onClose,
  onTestConnection,
  onConnect,
  onReconnectSaved,
  onDisconnect,
  onDeleteProfile,
  onShutdownRemoteKernel,
  onRefreshInspection,
}: RemoteConnectionDialogProps) {
  const providers = listRemoteRuntimeProviders();
  const [activeTab, setActiveTab] = useState<"connection" | "runtime">(
    initialTab,
  );
  const [providerId, setProviderId] = useState<RemoteProviderId>("kaggle");
  const [profileName, setProfileName] = useState("Kaggle GPU Session");
  const [connectionUrl, setConnectionUrl] = useState("");
  const [authToken, setAuthToken] = useState("");
  const [remoteWorkingDir, setRemoteWorkingDir] = useState("working/sutra-project");
  const [showSecretUrl, setShowSecretUrl] = useState(false);
  const [testResult, setTestResult] =
    useState<RemoteConnectionTestResult | null>(null);
  const [localValidationError, setLocalValidationError] = useState<
    string | null
  >(null);
  const [confirmShutdown, setConfirmShutdown] = useState(false);

  useEffect(() => {
    if (!isOpen) return;
    setActiveTab(initialTab);
    setConfirmShutdown(false);
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isOpen, initialTab, onClose]);

  if (!isOpen) return null;

  const activeProvider =
    providers.find((p) => p.descriptor.id === providerId) ?? providers[0]!;

  const activeProfile =
    profiles.find((p) => p.id === activeProfileId) ?? profiles[0] ?? null;

  const handleTest = async () => {
    const validation = validateRemoteEndpointClient(connectionUrl);
    if (validation) {
      setLocalValidationError(validation);
      setTestResult(null);
      return;
    }
    setLocalValidationError(null);
    try {
      const res = await onTestConnection(providerId, connectionUrl, authToken);
      setTestResult(res);
      if (res.detectedWorkingDir) {
        setRemoteWorkingDir(res.detectedWorkingDir);
      }
    } catch (err) {
      setTestResult(null);
      setLocalValidationError(
        err instanceof Error ? err.message : "Connection test failed.",
      );
    }
  };

  const handleConnect = async () => {
    const validation = validateRemoteEndpointClient(connectionUrl);
    if (validation) {
      setLocalValidationError(validation);
      return;
    }
    setLocalValidationError(null);
    await onConnect({
      profileId: `${providerId}:default`,
      providerId,
      profileName: profileName.trim() || "Kaggle GPU Session",
      connectionUrl: connectionUrl.trim(),
      authToken: authToken.trim() ? authToken.trim() : undefined,
      remoteWorkingDir: remoteWorkingDir.trim() || "sutra-project",
      useSavedCredentials: false,
    });
    // Clear sensitive input buffer from component state once stored in OS credential manager
    setConnectionUrl("");
    setAuthToken("");
  };

  const handleClearInputs = () => {
    setConnectionUrl("");
    setAuthToken("");
    setTestResult(null);
    setLocalValidationError(null);
  };

  return (
    <div
      className="sutra-modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Remote Compute Connection"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="sutra-modal sutra-modal--wide sutra-remote-modal">
        <div className="sutra-lsp-modal-head">
          <div className="sutra-lsp-modal-title">
            <Cloud size={15} strokeWidth={1.85} />
            <span>Remote Compute &amp; Kaggle Runtime</span>
            <span className={`sutra-remote-status-pill is-${connectionStatus}`}>
              {connectionStatus}
            </span>
          </div>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            aria-label="Close remote compute modal"
          >
            <X size={14} strokeWidth={1.8} />
          </button>
        </div>

        <div className="sutra-remote-tabs" role="tablist">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "connection"}
            className={`sutra-explorer-tab ${
              activeTab === "connection" ? "is-active" : ""
            }`}
            onClick={() => setActiveTab("connection")}
          >
            Connection Setup
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "runtime"}
            className={`sutra-explorer-tab ${
              activeTab === "runtime" ? "is-active" : ""
            }`}
            onClick={() => setActiveTab("runtime")}
          >
            Runtime &amp; GPU Details
          </button>
        </div>

        {activeTab === "runtime" ? (
          <div className="sutra-remote-modal-body">
            <RuntimeInfoPanel
              connectionStatus={connectionStatus}
              runtimeInfo={runtimeInfo}
              isInspecting={isInspecting}
              onRefreshInspection={onRefreshInspection}
            />
          </div>
        ) : (
          <div className="sutra-remote-modal-body">
            {profiles.length > 0 ? (
              <div className="sutra-remote-saved-box">
                <div className="sutra-remote-section-label">
                  Saved Connection Profiles
                </div>
                {profiles.map((prof) => (
                  <div key={prof.id} className="sutra-remote-profile-row">
                    <div className="sutra-remote-profile-meta">
                      <span className="sutra-remote-profile-name">
                        {prof.profileName}
                      </span>
                      <span className="sutra-remote-profile-sub">
                        {prof.sanitizedEndpoint}
                        {prof.lastRuntimeSummary
                          ? ` · ${prof.lastRuntimeSummary}`
                          : ""}
                      </span>
                    </div>
                    <div className="sutra-remote-profile-actions">
                      {connectionStatus === "connected" &&
                      activeProfileId === prof.id ? (
                        <button
                          type="button"
                          className="sutra-btn sutra-btn--secondary sutra-btn--xs"
                          disabled={isBusy}
                          onClick={() => {
                            void onDisconnect(prof.id);
                          }}
                        >
                          Disconnect
                        </button>
                      ) : (
                        <button
                          type="button"
                          className="sutra-btn sutra-btn--primary sutra-btn--xs"
                          disabled={isBusy || !prof.hasSavedCredential}
                          onClick={() => {
                            void onReconnectSaved(prof);
                          }}
                          title={
                            prof.hasSavedCredential
                              ? "Reconnect using OS keyring credentials"
                              : "Saved session token expired/absent; paste a fresh URL below"
                          }
                        >
                          <RefreshCw size={11} />
                          <span>Reconnect</span>
                        </button>
                      )}
                      <button
                        type="button"
                        className="sutra-icon-btn sutra-icon-btn--compact"
                        disabled={isBusy}
                        onClick={() => {
                          void onDeleteProfile(prof.id);
                        }}
                        title="Forget saved profile & clear OS credentials"
                        aria-label={`Delete profile ${prof.profileName}`}
                      >
                        <Trash2 size={13} />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            ) : null}

            <div className="sutra-remote-form-grid">
              <label className="sutra-remote-field">
                <span>Remote Compute Provider</span>
                <select
                  className="sutra-status-select"
                  aria-label="Remote compute provider"
                  value={providerId}
                  onChange={(e) => {
                    const next = e.target.value as RemoteProviderId;
                    setProviderId(next);
                    setProfileName(
                      next === "kaggle"
                        ? "Kaggle GPU Session"
                        : "Remote Jupyter Server",
                    );
                  }}
                >
                  {providers.map((p) => (
                    <option key={p.descriptor.id} value={p.descriptor.id}>
                      {p.descriptor.label}
                    </option>
                  ))}
                </select>
              </label>

              <label className="sutra-remote-field">
                <span>Profile Label</span>
                <input
                  type="text"
                  className="sutra-sc-commit-input"
                  value={profileName}
                  onChange={(e) => setProfileName(e.target.value)}
                  placeholder="Kaggle GPU Session"
                />
              </label>
            </div>

            <label className="sutra-remote-field">
              <span>
                {providerId === "kaggle"
                  ? "Kaggle VS Code-Compatible Jupyter URL (Sensitive Credential)"
                  : "Remote Jupyter Server URL (https://...)"}
              </span>
              <div className="sutra-remote-secret-row">
                <input
                  type={showSecretUrl ? "text" : "password"}
                  className="sutra-sc-commit-input"
                  aria-label="Remote Jupyter connection URL"
                  value={connectionUrl}
                  onChange={(e) => setConnectionUrl(e.target.value)}
                  placeholder="https://kkb-production.jupyter-proxy.kaggle.net/k/<id>/<token>/proxy"
                  autoComplete="off"
                  spellCheck={false}
                />
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => setShowSecretUrl((v) => !v)}
                  title={showSecretUrl ? "Hide URL" : "Reveal URL"}
                  aria-label={showSecretUrl ? "Hide URL" : "Reveal URL"}
                >
                  {showSecretUrl ? <EyeOff size={14} /> : <Eye size={14} />}
                </button>
              </div>
            </label>

            <div className="sutra-remote-form-grid">
              <label className="sutra-remote-field">
                <span>Optional Separate Jupyter Token</span>
                <input
                  type="password"
                  className="sutra-sc-commit-input"
                  aria-label="Optional Jupyter token"
                  value={authToken}
                  onChange={(e) => setAuthToken(e.target.value)}
                  placeholder="Leave blank if embedded in URL"
                  autoComplete="off"
                />
              </label>

              <label className="sutra-remote-field">
                <span>Remote Project Working Directory</span>
                <input
                  type="text"
                  className="sutra-sc-commit-input"
                  aria-label="Remote working directory"
                  value={remoteWorkingDir}
                  onChange={(e) => setRemoteWorkingDir(e.target.value)}
                  placeholder="working/sutra-project"
                />
              </label>
            </div>

            <div className="sutra-remote-security-note">
              <ShieldCheck size={13} strokeWidth={1.85} />
              <span>
                Connection URLs and tokens are stored in your OS credential manager
                (never written to SQLite, `.ipynb` files, or logs).
              </span>
            </div>

            {localValidationError || lastError ? (
              <div className="sutra-nb-setup-banner is-error" role="alert">
                <AlertTriangle size={14} strokeWidth={1.85} />
                <span>{localValidationError ?? lastError}</span>
              </div>
            ) : null}

            {testResult ? (
              <div className="sutra-remote-test-ok" role="status">
                <CheckCircle2 size={14} strokeWidth={2} />
                <div>
                  <strong>{testResult.message}</strong>
                  <div className="sutra-remote-profile-sub">
                    Server Jupyter {testResult.serverVersion ?? "unknown"} ·{" "}
                    {testResult.kernelspecs.length} kernelspec(s) ·{" "}
                    {testResult.runningKernels.length} active kernel(s)
                    {testResult.readOnlyInputs.length > 0
                      ? ` · ${testResult.readOnlyInputs.length} Kaggle input dataset(s)`
                      : ""}
                  </div>
                </div>
              </div>
            ) : null}

            <div className="sutra-remote-instructions">
              <div className="sutra-remote-section-label">
                How to connect {activeProvider.descriptor.label}
              </div>
              <ul>
                {activeProvider.descriptor.setupInstructions.map((step) => (
                  <li key={step}>{step}</li>
                ))}
              </ul>
            </div>

            <div className="sutra-remote-action-bar">
              <div className="sutra-remote-action-left">
                <button
                  type="button"
                  className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                  disabled={isBusy || !connectionUrl.trim()}
                  onClick={() => {
                    void handleTest();
                  }}
                >
                  Test Connection
                </button>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--ghost sutra-btn--sm"
                  disabled={isBusy}
                  onClick={handleClearInputs}
                >
                  Clear Details
                </button>

                {connectionStatus === "connected" && runtimeInfo?.kernelId ? (
                  confirmShutdown ? (
                    <button
                      type="button"
                      className="sutra-btn sutra-btn--danger sutra-btn--sm"
                      disabled={isBusy}
                      onClick={() => {
                        setConfirmShutdown(false);
                        void onShutdownRemoteKernel();
                      }}
                    >
                      Confirm Shutdown Remote Kernel
                    </button>
                  ) : (
                    <button
                      type="button"
                      className="sutra-btn sutra-btn--ghost sutra-btn--sm"
                      disabled={isBusy}
                      onClick={() => setConfirmShutdown(true)}
                      title="Shut down the remote kernel process on Kaggle"
                    >
                      <Power size={12} />
                      <span>Shutdown Remote Kernel</span>
                    </button>
                  )
                ) : null}
              </div>

              <div className="sutra-remote-action-right">
                {connectionStatus === "connected" && activeProfile ? (
                  <button
                    type="button"
                    className="sutra-btn sutra-btn--secondary"
                    disabled={isBusy}
                    onClick={() => {
                      void onDisconnect(activeProfile.id);
                    }}
                  >
                    Disconnect SUTRA
                  </button>
                ) : null}
                <button
                  type="button"
                  className="sutra-btn sutra-btn--primary"
                  disabled={isBusy || !connectionUrl.trim()}
                  onClick={() => {
                    void handleConnect();
                  }}
                >
                  <PlugZap size={13} />
                  <span>{isBusy ? "Connecting..." : "Connect"}</span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}

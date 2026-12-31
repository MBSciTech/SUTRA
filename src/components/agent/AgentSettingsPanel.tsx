import {
  CheckCircle2,
  FolderPlus,
  KeyRound,
  PlugZap,
  ShieldCheck,
  Trash2,
  XCircle,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  formatAgentEngineLabel,
  type AgentApiKeyStatus,
  type AgentConnectionTestResult,
  type AgentSettings,
  type AiPermissionRuleRecord,
  type AiUsageSummary,
  type AiWorkspaceRootRecord,
  type ThinkingLevel,
} from "@/services/agent/agentTypes";

interface AgentSettingsPanelProps {
  workspaceRoot: string | null;
  apiKeyStatus: AgentApiKeyStatus;
  settings: AgentSettings;
  connectionTest: AgentConnectionTestResult | null;
  isTestingConnection: boolean;
  permissionRules: AiPermissionRuleRecord[];
  authorizedRoots: AiWorkspaceRootRecord[];
  usageSummary: AiUsageSummary;
  onSaveApiKey: (key: string) => Promise<void>;
  onDeleteApiKey: () => Promise<void>;
  onTestConnection: () => Promise<void>;
  onUpdateSettings: (next: AgentSettings) => Promise<void>;
  onAddRoot: (rootPath: string, canRead: boolean, canWrite: boolean) => Promise<void>;
  onRemoveRoot: (rootId: string) => Promise<void>;
  onRevokeRule: (ruleId: string) => Promise<void>;
}

export function AgentSettingsPanel({
  workspaceRoot,
  apiKeyStatus,
  settings,
  connectionTest,
  isTestingConnection,
  permissionRules,
  authorizedRoots,
  usageSummary,
  onSaveApiKey,
  onDeleteApiKey,
  onTestConnection,
  onUpdateSettings,
  onAddRoot,
  onRemoveRoot,
  onRevokeRule,
}: AgentSettingsPanelProps) {
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [newRootDraft, setNewRootDraft] = useState("");
  const [newRootCanWrite, setNewRootCanWrite] = useState(false);
  const [modelDraft, setModelDraft] = useState(settings.model);
  const [sensitiveDraft, setSensitiveDraft] = useState(
    settings.extraSensitivePatterns.join(", "),
  );

  useEffect(() => {
    setModelDraft(settings.model);
  }, [settings.model]);

  const intendedDefaultModel = "gemini-4-neon";
  const isCustomModel = settings.model !== intendedDefaultModel;
  const [showCustomModel, setShowCustomModel] = useState(isCustomModel);

  const credentialStateLabel = !apiKeyStatus.configured
    ? "API Key Missing"
    : isTestingConnection
      ? "Testing Connection..."
      : connectionTest
        ? connectionTest.status === "connected"
          ? "Connection Successful"
          : connectionTest.status === "auth_failed"
            ? "Authentication Failed"
            : connectionTest.status === "model_unavailable"
              ? "Model Unavailable"
              : connectionTest.status === "network_error"
                ? "Network Failure"
                : "Connection Error"
        : "API Key Saved (Connection Not Tested)";

  const handleSaveKey = async () => {
    const cleaned = apiKeyDraft.trim();
    if (!cleaned) return;
    await onSaveApiKey(cleaned);
    // Clear key input from React component state immediately after storage in OS keyring
    setApiKeyDraft("");
  };

  return (
    <div
      className="sutra-agent-settings-pane"
      role="region"
      aria-label="SUTRA Agent Settings"
    >
      <div className="sutra-remote-section-card">
        <div className="sutra-remote-section-label">
          <KeyRound size={13} strokeWidth={1.85} /> SUTRA AI Credentials
        </div>
        <p className="sutra-remote-hint">
          Stored strictly in the OS Credential Manager via Rust (never saved to
          SQLite, browser storage, or plaintext logs). Saving an API key only
          confirms local storage; use Test Connection to verify live API access.
        </p>

        <div className="sutra-setting-row">
          <span>Connection State</span>
          <span
            data-testid="sutra-agent-connection-state"
            className={`sutra-remote-ro-tag ${
              connectionTest?.ok
                ? "is-ok"
                : connectionTest && !connectionTest.ok
                  ? "is-error"
                  : ""
            }`}
          >
            {credentialStateLabel}
          </span>
        </div>

        {apiKeyStatus.configured ? (
          <div className="sutra-agent-key-saved-row">
            <span className="is-mono">
              Saved Key: {apiKeyStatus.maskedPreview} (
              {apiKeyStatus.storedInOsKeyring ? "OS Keyring" : "Session Memory"})
            </span>
            <div className="sutra-agent-key-btns">
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary sutra-btn--xs"
                disabled={isTestingConnection}
                onClick={() => {
                  void onTestConnection();
                }}
              >
                <PlugZap size={12} strokeWidth={1.85} />
                <span>
                  {isTestingConnection ? "Testing..." : "Test Connection"}
                </span>
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                onClick={() => {
                  void onDeleteApiKey();
                }}
              >
                <Trash2 size={12} strokeWidth={1.8} />
                <span>Remove Key</span>
              </button>
            </div>
          </div>
        ) : (
          <div className="sutra-agent-warn-inline">
            <span>
              No API key is configured. Enter your SUTRA AI API key below.
            </span>
          </div>
        )}

        <div className="sutra-lsp-server-path-row">
          <input
            type="password"
            className="sutra-lsp-path-input is-mono"
            placeholder="Paste API key..."
            aria-label="SUTRA AI API key input"
            value={apiKeyDraft}
            onChange={(e) => setApiKeyDraft(e.target.value)}
          />
          <button
            type="button"
            className="sutra-btn sutra-btn--primary sutra-btn--sm"
            disabled={!apiKeyDraft.trim()}
            onClick={() => {
              void handleSaveKey();
            }}
          >
            Save Key
          </button>
        </div>

        {connectionTest ? (
          <div
            className={`sutra-remote-test-box ${
              connectionTest.ok ? "is-ok" : "is-error"
            }`}
          >
            <div className="sutra-remote-test-head">
              {connectionTest.ok ? (
                <CheckCircle2 size={13} strokeWidth={2} />
              ) : (
                <XCircle size={13} strokeWidth={2} />
              )}
              <span>
                [{connectionTest.status}] ({formatAgentEngineLabel(connectionTest.model)}) —{" "}
                {connectionTest.message} ({connectionTest.latencyMs}ms)
              </span>
            </div>
          </div>
        ) : null}
      </div>

      <div className="sutra-remote-section-card">
        <div className="sutra-remote-section-label">
          Model &amp; Balanced Autonomy Configuration
        </div>

        <div className="sutra-setting-row">
          <label htmlFor="sutra-agent-model-preset">AI Engine</label>
          <select
            id="sutra-agent-model-preset"
            className="sutra-setting-select"
            value={showCustomModel || isCustomModel ? "__custom__" : intendedDefaultModel}
            onChange={(e) => {
              if (e.target.value === intendedDefaultModel) {
                setShowCustomModel(false);
                setModelDraft(intendedDefaultModel);
                void onUpdateSettings({
                  ...settings,
                  model: intendedDefaultModel,
                });
              } else {
                setShowCustomModel(true);
                setModelDraft(isCustomModel ? settings.model : "");
              }
            }}
          >
            <option value="gemini-4-neon">SUTRA Standard (Default)</option>
            <option value="__custom__">
              {isCustomModel ? `Custom (${settings.model})` : "Custom engine ID..."}
            </option>
          </select>
        </div>

        {showCustomModel || isCustomModel ? (
          <div className="sutra-remote-setting-block">
            <label htmlFor="sutra-agent-model" className="sutra-remote-setting-label">
              Custom Engine Identifier
            </label>
            <div className="sutra-lsp-server-path-row">
              <input
                id="sutra-agent-model"
                type="text"
                className="sutra-lsp-path-input is-mono"
                value={modelDraft}
                onChange={(e) => setModelDraft(e.target.value)}
              />
              <button
                type="button"
                className="sutra-btn sutra-btn--secondary sutra-btn--sm"
                disabled={!modelDraft.trim() || modelDraft.trim() === settings.model}
                onClick={() =>
                  void onUpdateSettings({
                    ...settings,
                    model: modelDraft.trim(),
                  })
                }
              >
                Apply Engine
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost sutra-btn--sm"
                onClick={() => {
                  setShowCustomModel(false);
                  setModelDraft(intendedDefaultModel);
                  void onUpdateSettings({
                    ...settings,
                    model: intendedDefaultModel,
                  });
                }}
              >
                Reset to Default
              </button>
            </div>
          </div>
        ) : null}

        <div className="sutra-setting-row">
          <label htmlFor="sutra-agent-thinking">Thinking Level</label>
          <select
            id="sutra-agent-thinking"
            className="sutra-setting-select"
            value={settings.thinkingLevel}
            onChange={(e) =>
              void onUpdateSettings({
                ...settings,
                thinkingLevel: e.target.value as ThinkingLevel,
              })
            }
          >
            <option value="low">low</option>
            <option value="medium">medium</option>
            <option value="high">high</option>
            <option value="xhigh">xhigh</option>
          </select>
        </div>

        <div className="sutra-setting-row">
          <label htmlFor="sutra-agent-policy">Autonomy Policy</label>
          <span id="sutra-agent-policy" className="sutra-remote-ro-tag">
            Balanced Autonomy (Mandatory)
          </span>
        </div>

        <div className="sutra-setting-row">
          <label htmlFor="sutra-agent-budget">Context Budget (chars)</label>
          <input
            id="sutra-agent-budget"
            type="number"
            min={4000}
            max={400000}
            className="sutra-setting-select"
            value={settings.contextBudgetChars}
            onChange={(e) =>
              void onUpdateSettings({
                ...settings,
                contextBudgetChars: Math.max(4000, Number(e.target.value) || 120000),
              })
            }
          />
        </div>

        <div className="sutra-setting-row">
          <label htmlFor="sutra-agent-max-tools">Max Tool Calls / Run</label>
          <input
            id="sutra-agent-max-tools"
            type="number"
            min={1}
            max={100}
            className="sutra-setting-select"
            value={settings.maxToolCalls}
            onChange={(e) =>
              void onUpdateSettings({
                ...settings,
                maxToolCalls: Math.max(1, Number(e.target.value) || 24),
              })
            }
          />
        </div>

        <div className="sutra-setting-row">
          <label htmlFor="sutra-agent-max-dur">Max Duration (secs)</label>
          <input
            id="sutra-agent-max-dur"
            type="number"
            min={30}
            max={3600}
            className="sutra-setting-select"
            value={settings.maxDurationSecs}
            onChange={(e) =>
              void onUpdateSettings({
                ...settings,
                maxDurationSecs: Math.max(30, Number(e.target.value) || 600),
              })
            }
          />
        </div>

        <div className="sutra-remote-setting-block">
          <label
            htmlFor="sutra-agent-sensitive"
            className="sutra-remote-setting-label"
          >
            Sensitive File Exclusions (comma-separated)
          </label>
          <div className="sutra-lsp-server-path-row">
            <input
              id="sutra-agent-sensitive"
              type="text"
              className="sutra-lsp-path-input"
              placeholder="*.secret, secrets/"
              value={sensitiveDraft}
              onChange={(e) => setSensitiveDraft(e.target.value)}
            />
            <button
              type="button"
              className="sutra-btn sutra-btn--secondary sutra-btn--sm"
              onClick={() =>
                void onUpdateSettings({
                  ...settings,
                  extraSensitivePatterns: sensitiveDraft
                    .split(",")
                    .map((s) => s.trim())
                    .filter(Boolean),
                })
              }
            >
              Apply
            </button>
          </div>
        </div>
      </div>

      <div className="sutra-remote-section-card">
        <div className="sutra-remote-section-label">
          <ShieldCheck size={13} strokeWidth={1.85} /> Workspace Access &amp;
          Additional Roots
        </div>
        <p className="sutra-remote-hint">
          Active workspace:{" "}
          <span className="is-mono">{workspaceRoot ?? "None"}</span>. Pinned
          Explorer folders do not become agent-accessible unless explicitly
          authorized below.
        </p>

        <div className="sutra-lsp-server-path-row">
          <input
            type="text"
            className="sutra-lsp-path-input is-mono"
            placeholder="Authorize directory outside workspace..."
            aria-label="Additional authorized root path"
            value={newRootDraft}
            onChange={(e) => setNewRootDraft(e.target.value)}
          />
          <label className="sutra-remote-check-row">
            <input
              type="checkbox"
              checked={newRootCanWrite}
              onChange={(e) => setNewRootCanWrite(e.target.checked)}
            />
            <span>Write</span>
          </label>
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => {
              const p = newRootDraft.trim();
              if (!p) return;
              void onAddRoot(p, true, newRootCanWrite).then(() =>
                setNewRootDraft(""),
              );
            }}
          >
            <FolderPlus size={12} strokeWidth={1.85} />
            <span>Authorize</span>
          </button>
        </div>

        {authorizedRoots.map((rt) => (
          <div key={rt.id} className="sutra-trusted-root-row">
            <div className="sutra-trusted-root-info">
              <span className="sutra-trusted-root-path is-mono">
                {rt.rootPath}
              </span>
              <span className="sutra-text-muted">
                {rt.canRead ? "Read" : ""}
                {rt.canRead && rt.canWrite ? " + Write" : ""}
              </span>
            </div>
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={() => void onRemoveRoot(rt.id)}
              aria-label={`Revoke ${rt.rootPath}`}
            >
              <Trash2 size={12} />
            </button>
          </div>
        ))}

        {permissionRules.length > 0 ? (
          <div className="sutra-remote-setting-block">
            <div className="sutra-remote-setting-label">
              Remembered Scoped File Permissions ({permissionRules.length})
            </div>
            {permissionRules.map((r) => (
              <div key={r.id} className="sutra-trusted-root-row">
                <span className="is-mono">
                  {r.category}: {r.targetPattern}
                </span>
                <button
                  type="button"
                  className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                  onClick={() => void onRevokeRule(r.id)}
                >
                  Revoke
                </button>
              </div>
            ))}
          </div>
        ) : null}
      </div>

      <div className="sutra-remote-section-card">
        <div className="sutra-remote-section-label">Token Usage Summary</div>
        <div className="sutra-agent-usage-grid">
          <div>
            <strong>{usageSummary.totalRequests}</strong> Requests
          </div>
          <div>
            <strong>{usageSummary.totalInputTokens}</strong> Input
          </div>
          <div>
            <strong>{usageSummary.totalOutputTokens}</strong> Output
          </div>
          <div>
            <strong>{usageSummary.totalCachedTokens}</strong> Cached
          </div>
          <div>
            <strong>{usageSummary.totalThoughtTokens}</strong> Thought
          </div>
        </div>
      </div>
    </div>
  );
}

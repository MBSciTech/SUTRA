import { Blocks, FolderPlus, Play, RefreshCw, Shield, Trash2 } from "lucide-react";
import type { ExtensionCapability } from "@sutra/plugin-api";
import type {
  ContributedExtensionPanel,
  ExtensionDescriptor,
  ExtensionRuntimeState,
  RegisteredExtensionCommand,
} from "@/services/extensions/extensionTypes";

interface ExtensionsSidebarProps {
  extensions: readonly ExtensionDescriptor[];
  commands: readonly RegisteredExtensionCommand[];
  panels: readonly ContributedExtensionPanel[];
  runtimeStates: Record<string, ExtensionRuntimeState>;
  onRefresh: () => void;
  onInstallFromFolder: () => void;
  onToggleEnabled: (extensionId: string, enabled: boolean) => void;
  onTogglePermission: (
    extensionId: string,
    cap: ExtensionCapability,
    granted: readonly ExtensionCapability[],
  ) => void;
  onUninstall: (extensionId: string) => void;
  onRunCommand: (commandId: string) => void;
}

export function ExtensionsSidebar({
  extensions,
  commands,
  panels,
  runtimeStates,
  onRefresh,
  onInstallFromFolder,
  onToggleEnabled,
  onTogglePermission,
  onUninstall,
  onRunCommand,
}: ExtensionsSidebarProps) {
  return (
    <div className="sutra-ext-sidebar" aria-label="Extensions Sidebar">
      <div className="sutra-sidebar-header">
        <div className="sutra-sidebar-title-wrap">
          <span className="sutra-sidebar-kicker">Extensions</span>
          <span className="sutra-dock-badge">{extensions.length}</span>
        </div>
        <div className="sutra-sidebar-actions">
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onInstallFromFolder}
            title="Install Extension from Folder"
            aria-label="Install Extension from Folder"
          >
            <FolderPlus size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onRefresh}
            title="Refresh Extensions"
            aria-label="Refresh Extensions"
          >
            <RefreshCw size={13} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <div className="sutra-ext-list">
        {extensions.length === 0 ? (
          <div className="sutra-sidebar-empty">
            <Blocks size={18} strokeWidth={1.6} />
            <p>No extensions discovered.</p>
          </div>
        ) : (
          extensions.map((ext) => {
            const id = ext.manifest.id;
            const rt = runtimeStates[id];
            const status = ext.validationError
              ? "error"
              : (rt?.status ?? (ext.enabled ? "active" : "inactive"));
            const errMsg = ext.validationError ?? rt?.errorMessage ?? null;
            const extCommands = commands.filter((c) => c.extensionId === id);

            return (
              <article key={id} className="sutra-ext-card">
                <div className="sutra-ext-card-head">
                  <div className="sutra-ext-title-group">
                    <span className="sutra-ext-name">{ext.manifest.name}</span>
                    <span className="sutra-ext-meta is-mono">
                      v{ext.manifest.version} · {ext.manifest.publisher}
                      {ext.builtin ? " · Built-in Reference" : ""}
                    </span>
                  </div>
                  <span className={`sutra-debug-status-pill is-${status}`}>
                    {status}
                  </span>
                </div>

                {ext.manifest.description ? (
                  <p className="sutra-ext-desc">{ext.manifest.description}</p>
                ) : null}

                {errMsg ? (
                  <div className="sutra-nb-setup-banner is-error">{errMsg}</div>
                ) : null}

                <div className="sutra-ext-perms">
                  <div className="sutra-ext-perms-label">
                    <Shield size={11} strokeWidth={1.8} />
                    <span>Capabilities</span>
                  </div>
                  <div className="sutra-ext-perm-chips">
                    {ext.manifest.permissions.map((perm) => {
                      const granted = ext.grantedPermissions.includes(perm);
                      return (
                        <button
                          key={perm}
                          type="button"
                          className={`sutra-ext-perm-chip ${
                            granted ? "is-granted" : "is-revoked"
                          }`}
                          onClick={() =>
                            onTogglePermission(id, perm, ext.grantedPermissions)
                          }
                          title={
                            granted
                              ? `Revoke ${perm}`
                              : `Grant ${perm}`
                          }
                        >
                          {perm}
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="sutra-ext-actions">
                  <button
                    type="button"
                    className="sutra-btn sutra-btn--secondary sutra-btn--xs"
                    onClick={() => onToggleEnabled(id, !ext.enabled)}
                  >
                    {ext.enabled ? "Disable" : "Enable"}
                  </button>

                  {extCommands.map((cmd) => (
                    <button
                      key={cmd.commandId}
                      type="button"
                      className="sutra-btn sutra-btn--primary sutra-btn--xs"
                      onClick={() => onRunCommand(cmd.commandId)}
                    >
                      <Play size={10} strokeWidth={2} />
                      <span>{cmd.title}</span>
                    </button>
                  ))}

                  {!ext.builtin ? (
                    <button
                      type="button"
                      className="sutra-icon-btn sutra-icon-btn--compact"
                      onClick={() => onUninstall(id)}
                      aria-label={`Uninstall ${ext.manifest.name}`}
                      title="Uninstall Extension"
                    >
                      <Trash2 size={12} />
                    </button>
                  ) : null}
                </div>
              </article>
            );
          })
        )}

        {panels.length > 0 ? (
          <div className="sutra-ext-panels" aria-label="Extension Contributed Panels">
            {panels.map((p) => (
              <section key={p.panelId} className="sutra-ext-panel-card">
                <div className="sutra-ext-panel-head">
                  <span>{p.model.heading}</span>
                  <span className="sutra-text-muted is-mono">{p.extensionId}</span>
                </div>
                <p className="sutra-ext-desc">{p.model.summary}</p>
                <div className="sutra-ext-metrics">
                  {p.model.metrics.map((m, i) => (
                    <div key={i} className="sutra-ext-metric-row">
                      <span className="sutra-text-muted">{m.label}</span>
                      <span className="is-mono">{m.value}</span>
                    </div>
                  ))}
                </div>
              </section>
            ))}
          </div>
        ) : null}
      </div>
    </div>
  );
}

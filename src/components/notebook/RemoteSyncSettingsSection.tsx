import { FolderPlus, ShieldCheck, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type {
  ConflictPolicy,
  RemoteAutoSyncPreferences,
  TrustedLocalRoot,
} from "@/features/notebook/runtime/remoteConnectionTypes";
import {
  addTrustedRoot,
  getAutoSyncPrefs,
  listTrustedRoots,
  removeTrustedRoot,
  saveAutoSyncPrefs,
} from "@/features/notebook/runtime/runtimeService";

interface RemoteSyncSettingsSectionProps {
  workspaceRoot: string | null;
  onNotify?: (tone: "error" | "info", message: string) => void;
}

export function RemoteSyncSettingsSection({
  workspaceRoot,
  onNotify,
}: RemoteSyncSettingsSectionProps) {
  const [trustedRoots, setTrustedRoots] = useState<TrustedLocalRoot[]>([]);
  const [prefs, setPrefs] = useState<RemoteAutoSyncPreferences | null>(null);
  const [newRootDraft, setNewRootDraft] = useState("");
  const [exclusionsDraft, setExclusionsDraft] = useState("");
  const [outputDirDraft, setOutputDirDraft] = useState("");

  const refresh = useCallback(() => {
    listTrustedRoots()
      .then((roots) => {
        if (Array.isArray(roots)) setTrustedRoots(roots);
      })
      .catch(() => {});

    getAutoSyncPrefs()
      .then((loaded) => {
        if (!loaded) return;
        setPrefs(loaded);
        setExclusionsDraft(loaded.exclusions.join(", "));
        setOutputDirDraft(loaded.outputDestinationDir ?? "");
      })
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const updatePrefs = (next: RemoteAutoSyncPreferences) => {
    setPrefs(next);
    void saveAutoSyncPrefs(next).catch((err) => {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed saving remote sync settings.",
      );
    });
  };

  const handleAddRoot = async () => {
    const cleaned = newRootDraft.trim();
    if (!cleaned) return;
    try {
      const added = await addTrustedRoot(cleaned);
      setTrustedRoots((prev) =>
        prev.some((r) => r.id === added.id) ? prev : [...prev, added],
      );
      setNewRootDraft("");
      onNotify?.("info", `Trusted local root: ${added.rootPath}`);
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed adding trusted folder.",
      );
    }
  };

  const handleRemoveRoot = async (rootId: string) => {
    try {
      await removeTrustedRoot(rootId);
      setTrustedRoots((prev) => prev.filter((r) => r.id !== rootId));
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed revoking trusted folder.",
      );
    }
  };

  if (!prefs) {
    return null;
  }

  return (
    <div className="sutra-lsp-settings">
      <div className="sutra-lsp-settings-title">
        Remote Compute &amp; Transparent Paths
      </div>

      <div className="sutra-setting-row">
        <label htmlFor="sutra-setting-auto-sync-paths">
          Auto-Sync Local Paths
        </label>
        <input
          id="sutra-setting-auto-sync-paths"
          type="checkbox"
          checked={prefs.autoSyncEnabled}
          onChange={(e) =>
            updatePrefs({ ...prefs, autoSyncEnabled: e.target.checked })
          }
        />
      </div>

      <div className="sutra-setting-row">
        <label htmlFor="sutra-setting-auto-retrieve">
          Auto-Retrieve Outputs
        </label>
        <input
          id="sutra-setting-auto-retrieve"
          type="checkbox"
          checked={prefs.autoRetrieveOutputs}
          onChange={(e) =>
            updatePrefs({ ...prefs, autoRetrieveOutputs: e.target.checked })
          }
        />
      </div>

      <div className="sutra-setting-row">
        <label htmlFor="sutra-setting-large-threshold">
          Large Upload Prompt (MB)
        </label>
        <input
          id="sutra-setting-large-threshold"
          type="number"
          min={1}
          max={4096}
          className="sutra-setting-select"
          value={prefs.largeFileConfirmMb}
          onChange={(e) =>
            updatePrefs({
              ...prefs,
              largeFileConfirmMb: Math.max(1, Number(e.target.value) || 250),
            })
          }
        />
      </div>

      <div className="sutra-setting-row">
        <label htmlFor="sutra-setting-conflict-policy">
          Output Conflict Policy
        </label>
        <select
          id="sutra-setting-conflict-policy"
          className="sutra-setting-select"
          value={prefs.conflictPolicy}
          onChange={(e) =>
            updatePrefs({
              ...prefs,
              conflictPolicy: e.target.value as ConflictPolicy,
            })
          }
        >
          <option value="keep-both">Keep Both</option>
          <option value="replace">Replace</option>
          <option value="skip">Skip Existing</option>
        </select>
      </div>

      <div className="sutra-remote-setting-block">
        <label
          htmlFor="sutra-setting-output-dest"
          className="sutra-remote-setting-label"
        >
          Output Destination Folder
        </label>
        <div className="sutra-lsp-server-path-row">
          <input
            id="sutra-setting-output-dest"
            type="text"
            className="sutra-lsp-path-input"
            placeholder={
              workspaceRoot ? `${workspaceRoot}/outputs` : "Workspace /outputs"
            }
            value={outputDirDraft}
            onChange={(e) => setOutputDirDraft(e.target.value)}
          />
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() =>
              updatePrefs({
                ...prefs,
                outputDestinationDir: outputDirDraft.trim() || null,
              })
            }
          >
            Save
          </button>
        </div>
      </div>

      <div className="sutra-remote-setting-block">
        <label
          htmlFor="sutra-setting-exclusions"
          className="sutra-remote-setting-label"
        >
          Sync Exclusions (comma-separated)
        </label>
        <div className="sutra-lsp-server-path-row">
          <input
            id="sutra-setting-exclusions"
            type="text"
            className="sutra-lsp-path-input"
            value={exclusionsDraft}
            onChange={(e) => setExclusionsDraft(e.target.value)}
          />
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() =>
              updatePrefs({
                ...prefs,
                exclusions: exclusionsDraft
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

      <div className="sutra-remote-setting-block">
        <div className="sutra-remote-setting-label">
          <ShieldCheck size={12} strokeWidth={1.85} /> Trusted Local Roots (
          {trustedRoots.length})
        </div>
        <div className="sutra-lsp-server-path-row">
          <input
            type="text"
            className="sutra-lsp-path-input is-mono"
            placeholder="e.g. C:\Users\name\RDD"
            aria-label="Add trusted local root path"
            value={newRootDraft}
            onChange={(e) => setNewRootDraft(e.target.value)}
          />
          <button
            type="button"
            className="sutra-btn sutra-btn--secondary sutra-btn--sm"
            onClick={() => {
              void handleAddRoot();
            }}
          >
            <FolderPlus size={12} strokeWidth={1.85} />
            <span>Trust</span>
          </button>
        </div>

        {trustedRoots.length === 0 ? (
          <div className="sutra-remote-empty-hint">
            No external folders trusted beyond the active workspace.
          </div>
        ) : (
          <div className="sutra-trusted-roots-list">
            {trustedRoots.map((root) => (
              <div key={root.id} className="sutra-trusted-root-row">
                <div className="sutra-trusted-root-info">
                  <span className="sutra-trusted-root-label">{root.label}</span>
                  <span className="sutra-trusted-root-path is-mono">
                    {root.rootPath}
                  </span>
                </div>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => {
                    void handleRemoveRoot(root.id);
                  }}
                  title="Revoke trusted folder"
                  aria-label={`Revoke trust for ${root.rootPath}`}
                >
                  <Trash2 size={12} strokeWidth={1.8} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

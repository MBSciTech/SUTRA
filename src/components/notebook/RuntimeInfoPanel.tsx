import { Cpu, HardDrive, RefreshCw, ShieldAlert } from "lucide-react";
import { formatKaggleGpuSummary } from "@/features/notebook/runtime/kaggleRuntimeProvider";
import type {
  RemoteConnectionStatus,
  RemoteRuntimeInfo,
} from "@/features/notebook/runtime/remoteConnectionTypes";

interface RuntimeInfoPanelProps {
  connectionStatus: RemoteConnectionStatus;
  runtimeInfo: RemoteRuntimeInfo | null;
  isInspecting: boolean;
  onRefreshInspection: () => void;
}

function formatMb(mb: number | null): string {
  if (mb === null || Number.isNaN(mb)) return "Unavailable";
  if (mb >= 1024) {
    return `${(mb / 1024).toFixed(1)} GB (${mb} MB)`;
  }
  return `${mb} MB`;
}

export function RuntimeInfoPanel({
  connectionStatus,
  runtimeInfo,
  isInspecting,
  onRefreshInspection,
}: RuntimeInfoPanelProps) {
  if (!runtimeInfo) {
    return (
      <div className="sutra-remote-empty-card">
        <Cpu size={18} strokeWidth={1.75} />
        <p>
          Connect to a Kaggle or remote Jupyter session and start a kernel to
          inspect Python, GPU, CUDA, and memory details.
        </p>
      </div>
    );
  }

  return (
    <div className="sutra-remote-info-grid">
      <div className="sutra-remote-info-head">
        <div className="sutra-remote-info-badge-row">
          <span className={`sutra-remote-status-pill is-${connectionStatus}`}>
            {connectionStatus}
          </span>
          <span className="sutra-remote-provider-tag">
            {runtimeInfo.providerId === "kaggle" ? "Kaggle" : "Jupyter Server"}
          </span>
        </div>

        <button
          type="button"
          className="sutra-btn sutra-btn--secondary sutra-btn--sm"
          onClick={onRefreshInspection}
          disabled={isInspecting || connectionStatus !== "connected" || !runtimeInfo.kernelId}
          title="Probe remote Python, GPU, CUDA, and memory"
        >
          <RefreshCw
            size={12}
            strokeWidth={1.85}
            className={isInspecting ? "is-spinning" : ""}
          />
          <span>{isInspecting ? "Inspecting..." : "Refresh Hardware Info"}</span>
        </button>
      </div>

      <dl className="sutra-remote-kv-list">
        <dt>GPU Hardware</dt>
        <dd>{formatKaggleGpuSummary(runtimeInfo)}</dd>

        {runtimeInfo.gpus.map((gpu) => (
          <div key={gpu.index} className="sutra-remote-kv-subrow">
            <dt>GPU #{gpu.index}</dt>
            <dd>
              {gpu.name}
              {gpu.freeMemoryMb !== null && gpu.totalMemoryMb !== null
                ? ` — Free ${formatMb(gpu.freeMemoryMb)} / ${formatMb(gpu.totalMemoryMb)}`
                : gpu.totalMemoryMb !== null
                  ? ` — ${formatMb(gpu.totalMemoryMb)}`
                  : ""}
            </dd>
          </div>
        ))}

        <dt>CUDA</dt>
        <dd>
          {runtimeInfo.cudaAvailable
            ? `Available${runtimeInfo.cudaVersion ? ` (CUDA ${runtimeInfo.cudaVersion})` : ""}`
            : runtimeInfo.kernelId
              ? "Not available"
              : "Pending kernel start"}
        </dd>

        <dt>PyTorch</dt>
        <dd>{runtimeInfo.torchVersion ?? (runtimeInfo.kernelId ? "Not installed" : "Pending kernel start")}</dd>

        <dt>Python</dt>
        <dd>
          {runtimeInfo.pythonVersion
            ? `Python ${runtimeInfo.pythonVersion}`
            : "Pending kernel start"}
          {runtimeInfo.pythonExecutable ? ` (${runtimeInfo.pythonExecutable})` : ""}
        </dd>

        <dt>Jupyter Kernel</dt>
        <dd>
          {runtimeInfo.kernelName ?? "None"}
          {runtimeInfo.kernelId ? ` · ID ${runtimeInfo.kernelId.slice(0, 8)}` : ""}
        </dd>

        <dt>System Memory</dt>
        <dd>
          {runtimeInfo.systemMemoryTotalMb !== null
            ? `${formatMb(runtimeInfo.systemMemoryAvailableMb)} free / ${formatMb(runtimeInfo.systemMemoryTotalMb)}`
            : "Unavailable"}
        </dd>

        <dt>Remote Working Dir</dt>
        <dd className="is-mono">{runtimeInfo.remoteWorkingDir}</dd>

        {runtimeInfo.remoteCwd ? (
          <>
            <dt>Kernel CWD</dt>
            <dd className="is-mono">{runtimeInfo.remoteCwd}</dd>
          </>
        ) : null}

        <dt>Platform</dt>
        <dd>{runtimeInfo.platformInfo ?? "Remote Linux container"}</dd>

        <dt>Session State</dt>
        <dd>{runtimeInfo.sessionStatus}</dd>

        <dt>Endpoint</dt>
        <dd className="is-mono">{runtimeInfo.sanitizedEndpoint}</dd>
      </dl>

      {runtimeInfo.readOnlyInputs.length > 0 ? (
        <div className="sutra-remote-inputs-box">
          <div className="sutra-remote-inputs-title">
            <HardDrive size={13} strokeWidth={1.8} />
            <span>Attached Kaggle Inputs (Read-Only)</span>
          </div>
          <ul>
            {runtimeInfo.readOnlyInputs.map((inp) => (
              <li key={inp} className="is-mono">
                {inp}
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      {runtimeInfo.lastError ? (
        <div className="sutra-nb-setup-banner is-error" role="alert">
          <ShieldAlert size={14} strokeWidth={1.85} />
          <span>{runtimeInfo.lastError}</span>
        </div>
      ) : null}
    </div>
  );
}

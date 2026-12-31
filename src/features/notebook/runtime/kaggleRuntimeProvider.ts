import { createRemoteProvider } from "@/features/notebook/runtime/remoteRuntimeProvider";
import type { RemoteRuntimeInfo } from "@/features/notebook/runtime/remoteConnectionTypes";

export const KAGGLE_PROVIDER_ID = "kaggle" as const;

export const kaggleRuntimeProvider = createRemoteProvider({
  id: KAGGLE_PROVIDER_ID,
  label: "Kaggle GPU / Notebook Session",
  description:
    "Connect to a live interactive Kaggle notebook via Kaggle's VS Code-Compatible Jupyter Server URL.",
  mode: "remote",
  setupInstructions: [
    "1. Open your notebook on Kaggle.com and turn on your desired Accelerator (e.g., GPU T4 x2 / P100) and Internet access in Session Options.",
    "2. Start the interactive session on Kaggle so the container is running.",
    "3. In Kaggle's top menu, click Run → Kaggle Jupyter Server → Manually Connect and copy the VS Code Compatible URL.",
    "4. Paste that URL below (it embeds a temporary proxy session JWT — treat it like a password). Attached Kaggle datasets appear read-only under /kaggle/input.",
  ],
});

export function formatKaggleGpuSummary(runtime: RemoteRuntimeInfo | null): string {
  if (!runtime) return "Not connected";
  if (runtime.gpuAvailable && runtime.gpus.length > 0) {
    const primary = runtime.gpus[0]!;
    const mem =
      primary.totalMemoryMb !== null
        ? ` (${Math.round(primary.totalMemoryMb / 1024)} GB VRAM)`
        : "";
    return runtime.gpuCount > 1
      ? `${runtime.gpuCount}× ${primary.name}${mem}`
      : `${primary.name}${mem}`;
  }
  return runtime.kernelId ? "CPU only (no CUDA GPU detected)" : "Pending kernel inspection";
}

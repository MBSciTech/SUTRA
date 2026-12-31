import {
  disconnectRemoteProfile,
  executeRemoteCell,
  interruptRemoteKernel,
  restartRemoteKernel,
  shutdownRemoteKernel,
  startRemoteKernel,
} from "@/features/notebook/runtime/runtimeService";
import type {
  NotebookRuntimeProvider,
  RuntimeProviderDescriptor,
} from "@/features/notebook/runtime/runtimeTypes";

export function validateRemoteEndpointClient(rawUrl: string): string | null {
  const trimmed = rawUrl.trim();
  if (!trimmed) {
    return "Paste your Kaggle VS Code-Compatible URL or Jupyter Server URL.";
  }
  try {
    const parsed = new URL(trimmed);
    const scheme = parsed.protocol.toLowerCase();
    const host = parsed.hostname.toLowerCase();
    const isLoopback =
      host === "127.0.0.1" || host === "localhost" || host === "::1";
    if (scheme !== "https:" && !(scheme === "http:" && isLoopback)) {
      return "Only https:// URLs are permitted for remote sessions (http:// is allowed only on localhost/127.0.0.1).";
    }
    if (parsed.username || parsed.password) {
      return "Embedded URL username/password credentials are not permitted. Use token authentication instead.";
    }
    return null;
  } catch {
    return "Invalid URL syntax. Paste the complete https:// connection URL.";
  }
}

export function createRemoteProvider(
  descriptor: RuntimeProviderDescriptor,
): NotebookRuntimeProvider {
  return {
    descriptor,
    validateEndpointUrl: validateRemoteEndpointClient,

    formatStatusBadge: ({ connectionStatus, runtimeInfo }) => {
      const label = descriptor.id === "kaggle" ? "Kaggle" : "Remote Jupyter";
      if (connectionStatus === "connecting") return `${label} · Connecting`;
      if (connectionStatus === "reconnecting") return `${label} · Reconnecting`;
      if (connectionStatus === "expired") return `${label} · Session Expired`;
      if (connectionStatus === "error") return `${label} · Error`;
      if (connectionStatus !== "connected" || !runtimeInfo) {
        return `${label} · Disconnected`;
      }
      if (runtimeInfo.gpuAvailable && runtimeInfo.gpus.length > 0) {
        const gpuName = runtimeInfo.gpus[0]!.name.replace(/^NVIDIA\s+/i, "");
        return `${label} · ${gpuName}`;
      }
      if (runtimeInfo.pythonVersion) {
        return `${label} · Python ${runtimeInfo.pythonVersion}`;
      }
      return `${label} · Connected`;
    },

    startKernel: async ({
      sessionKey,
      profileId,
      kernelOption,
      reuseKernelId,
    }) => {
      if (!profileId) {
        throw new Error("Connect to a remote compute profile first.");
      }
      return startRemoteKernel(
        profileId,
        sessionKey,
        kernelOption.name,
        reuseKernelId ?? null,
      );
    },

    executeCell: async ({ sessionKey, profileId, requestId, cellId, code }) => {
      if (!profileId) {
        throw new Error("Remote compute profile is not connected.");
      }
      await executeRemoteCell(profileId, sessionKey, requestId, cellId, code);
    },

    interruptKernel: async ({ sessionKey, profileId }) => {
      if (!profileId) {
        throw new Error("Remote compute profile is not connected.");
      }
      await interruptRemoteKernel(profileId, sessionKey);
    },

    restartKernel: async ({ sessionKey, profileId }) => {
      if (!profileId) {
        throw new Error("Remote compute profile is not connected.");
      }
      await restartRemoteKernel(profileId, sessionKey);
    },

    shutdownOrDisconnectKernel: async ({
      sessionKey,
      profileId,
      confirmRemoteShutdown,
    }) => {
      if (!profileId) return;
      if (confirmRemoteShutdown) {
        await shutdownRemoteKernel(profileId, sessionKey);
      } else {
        await disconnectRemoteProfile(profileId);
      }
    },
  };
}

export const genericRemoteJupyterProvider = createRemoteProvider({
  id: "jupyter",
  label: "Remote Jupyter Server",
  description:
    "Connect to any token-authenticated remote Jupyter Server over HTTPS + WSS.",
  mode: "remote",
  setupInstructions: [
    "Start Jupyter Server remotely with HTTPS and token authentication enabled.",
    "Paste the server base URL (including `?token=...`) or supply the token separately.",
  ],
});

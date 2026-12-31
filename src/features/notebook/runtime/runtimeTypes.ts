import type {
  RemoteConnectionStatus,
  RemoteProviderId,
  RemoteRuntimeInfo,
} from "@/features/notebook/runtime/remoteConnectionTypes";
import type { NotebookKernelSpec } from "@/services/notebook/notebookTypes";

export type NotebookRuntimeMode = "local" | "remote";

export interface RuntimeKernelOption {
  id: string;
  name: string;
  displayName: string;
  language: string;
  mode: NotebookRuntimeMode;
  providerId: "local" | RemoteProviderId;
  pythonExecutable: string | null;
  isReady: boolean;
  rawLocalSpec?: NotebookKernelSpec;
}

export interface RuntimeProviderDescriptor {
  id: "local" | RemoteProviderId;
  label: string;
  description: string;
  mode: NotebookRuntimeMode;
  setupInstructions: string[];
}

export interface NotebookRuntimeProvider {
  descriptor: RuntimeProviderDescriptor;
  validateEndpointUrl?: (rawUrl: string) => string | null;
  formatStatusBadge: (opts: {
    connectionStatus: RemoteConnectionStatus;
    runtimeInfo: RemoteRuntimeInfo | null;
    localKernel: RuntimeKernelOption | null;
  }) => string;
  startKernel: (params: {
    sessionKey: string;
    profileId?: string;
    kernelOption: RuntimeKernelOption;
    notebookDir: string | null;
    reuseKernelId?: string | null;
  }) => Promise<RemoteRuntimeInfo | null>;
  executeCell: (params: {
    sessionKey: string;
    profileId?: string;
    requestId: string;
    cellId: string;
    code: string;
  }) => Promise<void>;
  interruptKernel: (params: {
    sessionKey: string;
    profileId?: string;
  }) => Promise<void>;
  restartKernel: (params: {
    sessionKey: string;
    profileId?: string;
  }) => Promise<void>;
  shutdownOrDisconnectKernel: (params: {
    sessionKey: string;
    profileId?: string;
    confirmRemoteShutdown?: boolean;
  }) => Promise<void>;
}

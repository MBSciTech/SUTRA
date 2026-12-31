import { kaggleRuntimeProvider } from "@/features/notebook/runtime/kaggleRuntimeProvider";
import { localRuntimeProvider } from "@/features/notebook/runtime/localRuntimeProvider";
import { genericRemoteJupyterProvider } from "@/features/notebook/runtime/remoteRuntimeProvider";
import type { RemoteProviderId } from "@/features/notebook/runtime/remoteConnectionTypes";
import type { NotebookRuntimeProvider } from "@/features/notebook/runtime/runtimeTypes";

const PROVIDERS = new Map<string, NotebookRuntimeProvider>([
  ["local", localRuntimeProvider],
  ["kaggle", kaggleRuntimeProvider],
  ["jupyter", genericRemoteJupyterProvider],
]);

export function getRuntimeProvider(
  providerId: "local" | RemoteProviderId,
): NotebookRuntimeProvider {
  return PROVIDERS.get(providerId) ?? localRuntimeProvider;
}

export function listRemoteRuntimeProviders(): NotebookRuntimeProvider[] {
  return [kaggleRuntimeProvider, genericRemoteJupyterProvider];
}

export function registerRuntimeProvider(
  provider: NotebookRuntimeProvider,
): void {
  PROVIDERS.set(provider.descriptor.id, provider);
}

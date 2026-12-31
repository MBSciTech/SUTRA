import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  KernelStatusEvent,
  NotebookEnvironmentStatus,
  NotebookExecutionEvent,
} from "@/services/notebook/notebookTypes";

export function discoverNotebookKernels(
  workspaceRoot: string | null,
): Promise<NotebookEnvironmentStatus> {
  return invoke<NotebookEnvironmentStatus>("notebook_discover_kernels", {
    workspaceRoot,
  });
}

export function startNotebookKernel(
  sessionKey: string,
  kernelName: string,
  pythonExecutable: string | null,
  cwd: string | null,
): Promise<void> {
  return invoke<void>("notebook_start_kernel", {
    sessionKey,
    kernelName,
    pythonExecutable,
    cwd,
  });
}

export function executeNotebookCell(
  sessionKey: string,
  requestId: string,
  cellId: string,
  code: string,
): Promise<void> {
  return invoke<void>("notebook_execute_cell", {
    sessionKey,
    requestId,
    cellId,
    code,
  });
}

export function interruptNotebookKernel(sessionKey: string): Promise<void> {
  return invoke<void>("notebook_interrupt_kernel", { sessionKey });
}

export function restartNotebookKernel(sessionKey: string): Promise<void> {
  return invoke<void>("notebook_restart_kernel", { sessionKey });
}

export function stopNotebookKernel(sessionKey: string): Promise<void> {
  return invoke<void>("notebook_stop_kernel", { sessionKey });
}

export function onKernelStatus(
  handler: (event: KernelStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<KernelStatusEvent>("notebook://kernel-status", (ev) => {
    handler(ev.payload);
  });
}

export function onNotebookExecutionEvent(
  handler: (event: NotebookExecutionEvent) => void,
): Promise<UnlistenFn> {
  return listen<NotebookExecutionEvent>("notebook://execution-event", (ev) => {
    handler(ev.payload);
  });
}

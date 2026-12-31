import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  DapAdapterDiscoveryInfo,
  DapAdapterUserConfig,
  DapBreakpointResult,
  DapBreakpointSpec,
  DapContinuedEvent,
  DapEvaluateResult,
  DapLaunchConfig,
  DapOutputEvent,
  DapScope,
  DapSessionStatusEvent,
  DapStackFrame,
  DapStoppedEvent,
  DapTerminatedEvent,
  DapThread,
  DapVariable,
} from "@/services/debugging/dapTypes";

export function discoverDebugAdapters(
  workspaceRoot: string | null,
): Promise<DapAdapterDiscoveryInfo[]> {
  return invoke<DapAdapterDiscoveryInfo[]>("dap_discover_adapters", {
    workspaceRoot,
  });
}

export function updateDebugAdapterConfig(
  adapterId: string,
  config: DapAdapterUserConfig,
): Promise<void> {
  return invoke<void>("dap_update_adapter_config", { adapterId, config });
}

export function startDebugSession(
  workspaceRoot: string | null,
  config: DapLaunchConfig,
  breakpointsByPath: Record<string, DapBreakpointSpec[]>,
): Promise<string> {
  return invoke<string>("dap_start_session", {
    workspaceRoot,
    config,
    breakpointsByPath,
  });
}

export function stopDebugSession(workspaceRoot: string | null): Promise<void> {
  return invoke<void>("dap_stop_session", { workspaceRoot });
}

export function setDebugBreakpoints(
  workspaceRoot: string | null,
  sourcePath: string,
  breakpoints: DapBreakpointSpec[],
): Promise<DapBreakpointResult[]> {
  return invoke<DapBreakpointResult[]>("dap_set_breakpoints", {
    workspaceRoot,
    sourcePath,
    breakpoints,
  });
}

export function continueDebugSession(
  workspaceRoot: string | null,
  threadId: number,
): Promise<void> {
  return invoke<void>("dap_continue", { workspaceRoot, threadId });
}

export function stepOverDebugSession(
  workspaceRoot: string | null,
  threadId: number,
): Promise<void> {
  return invoke<void>("dap_step_over", { workspaceRoot, threadId });
}

export function stepInDebugSession(
  workspaceRoot: string | null,
  threadId: number,
): Promise<void> {
  return invoke<void>("dap_step_in", { workspaceRoot, threadId });
}

export function stepOutDebugSession(
  workspaceRoot: string | null,
  threadId: number,
): Promise<void> {
  return invoke<void>("dap_step_out", { workspaceRoot, threadId });
}

export function pauseDebugSession(
  workspaceRoot: string | null,
  threadId: number,
): Promise<void> {
  return invoke<void>("dap_pause", { workspaceRoot, threadId });
}

export function getDebugThreads(
  workspaceRoot: string | null,
): Promise<DapThread[]> {
  return invoke<DapThread[]>("dap_get_threads", { workspaceRoot });
}

export function getDebugStackTrace(
  workspaceRoot: string | null,
  threadId: number,
  levels?: number,
): Promise<DapStackFrame[]> {
  return invoke<DapStackFrame[]>("dap_get_stack_trace", {
    workspaceRoot,
    threadId,
    levels: levels ?? null,
  });
}

export function getDebugScopes(
  workspaceRoot: string | null,
  frameId: number,
): Promise<DapScope[]> {
  return invoke<DapScope[]>("dap_get_scopes", { workspaceRoot, frameId });
}

export function getDebugVariables(
  workspaceRoot: string | null,
  variablesReference: number,
): Promise<DapVariable[]> {
  return invoke<DapVariable[]>("dap_get_variables", {
    workspaceRoot,
    variablesReference,
  });
}

export function evaluateDebugExpression(
  workspaceRoot: string | null,
  expression: string,
  frameId: number | null,
  context: "repl" | "watch" | "hover" = "repl",
): Promise<DapEvaluateResult> {
  return invoke<DapEvaluateResult>("dap_evaluate", {
    workspaceRoot,
    expression,
    frameId,
    context,
  });
}

export function onDapStatus(
  handler: (ev: DapSessionStatusEvent) => void,
): Promise<UnlistenFn> {
  return listen<DapSessionStatusEvent>("dap://status", (e) => handler(e.payload));
}

export function onDapStopped(
  handler: (ev: DapStoppedEvent) => void,
): Promise<UnlistenFn> {
  return listen<DapStoppedEvent>("dap://stopped", (e) => handler(e.payload));
}

export function onDapContinued(
  handler: (ev: DapContinuedEvent) => void,
): Promise<UnlistenFn> {
  return listen<DapContinuedEvent>("dap://continued", (e) => handler(e.payload));
}

export function onDapOutput(
  handler: (ev: DapOutputEvent) => void,
): Promise<UnlistenFn> {
  return listen<DapOutputEvent>("dap://output", (e) => handler(e.payload));
}

export function onDapTerminated(
  handler: (ev: DapTerminatedEvent) => void,
): Promise<UnlistenFn> {
  return listen<DapTerminatedEvent>("dap://terminated", (e) =>
    handler(e.payload),
  );
}

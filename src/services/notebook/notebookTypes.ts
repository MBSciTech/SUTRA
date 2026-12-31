export interface NotebookKernelSpec {
  id: string;
  name: string;
  displayName: string;
  language: string;
  pythonExecutable: string | null;
  argv: string[];
  resourceDir: string | null;
  source: string;
  hasIpykernel: boolean;
  hasJupyterClient: boolean;
  isReady: boolean;
}

export interface NotebookEnvironmentStatus {
  kernels: NotebookKernelSpec[];
  bridgePython: string | null;
  jupyterReady: boolean;
  guidance: string[];
}

export type KernelStatusValue =
  | "stopped"
  | "starting"
  | "idle"
  | "busy"
  | "restarting"
  | "error";

export interface KernelStatusEvent {
  sessionKey: string;
  status: KernelStatusValue;
  kernelName: string | null;
  message: string | null;
}

export interface NotebookStreamOutput {
  output_type: "stream";
  name: "stdout" | "stderr" | string;
  text: string | string[];
  [key: string]: unknown;
}

export interface NotebookRichOutput {
  output_type: "execute_result" | "display_data";
  data: Record<string, unknown>;
  metadata?: Record<string, unknown>;
  execution_count?: number | null;
  [key: string]: unknown;
}

export interface NotebookErrorOutput {
  output_type: "error";
  ename: string;
  evalue: string;
  traceback: string[];
  [key: string]: unknown;
}

export type NotebookCellOutput =
  | NotebookStreamOutput
  | NotebookRichOutput
  | NotebookErrorOutput;

export interface NotebookExecutionEvent {
  sessionKey: string;
  kind: "output" | "clear_output" | "execute_reply";
  requestId: string;
  cellId: string;
  output?: NotebookCellOutput | null;
  executionCount?: number | null;
  status?: string | null;
  error?: string | null;
  wait?: boolean | null;
}

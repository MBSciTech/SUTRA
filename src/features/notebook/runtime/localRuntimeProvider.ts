import type { NotebookRuntimeProvider } from "@/features/notebook/runtime/runtimeTypes";
import {
  executeNotebookCell,
  interruptNotebookKernel,
  restartNotebookKernel,
  startNotebookKernel,
  stopNotebookKernel,
} from "@/services/notebook/notebookService";

export const localRuntimeProvider: NotebookRuntimeProvider = {
  descriptor: {
    id: "local",
    label: "Local Python",
    description: "Execute notebook cells using a local Python / Jupyter environment.",
    mode: "local",
    setupInstructions: [
      "Install Python 3 along with `ipykernel` and `jupyter_client` (`pip install ipykernel jupyter_client`).",
      "Select any discovered local Python interpreter or Jupyter kernelspec from the kernel picker.",
    ],
  },

  formatStatusBadge: ({ localKernel }) => {
    if (!localKernel) return "Local · Select Kernel";
    return `Local · ${localKernel.displayName}`;
  },

  startKernel: async ({ sessionKey, kernelOption, notebookDir }) => {
    await startNotebookKernel(
      sessionKey,
      kernelOption.name,
      kernelOption.pythonExecutable,
      notebookDir,
    );
    return null;
  },

  executeCell: async ({ sessionKey, requestId, cellId, code }) => {
    await executeNotebookCell(sessionKey, requestId, cellId, code);
  },

  interruptKernel: async ({ sessionKey }) => {
    await interruptNotebookKernel(sessionKey);
  },

  restartKernel: async ({ sessionKey }) => {
    await restartNotebookKernel(sessionKey);
  },

  shutdownOrDisconnectKernel: async ({ sessionKey }) => {
    await stopNotebookKernel(sessionKey);
  },
};

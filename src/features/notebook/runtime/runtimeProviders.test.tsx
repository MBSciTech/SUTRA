import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { NotebookEditor } from "@/components/notebook/NotebookEditor";
import { sanitizeNotebookSvg } from "@/features/notebook/markdownRenderer";
import { serializeNotebookJson, createEmptyNotebook } from "@/features/notebook/notebookFormat";
import { kaggleRuntimeProvider } from "@/features/notebook/runtime/kaggleRuntimeProvider";
import { validateRemoteEndpointClient } from "@/features/notebook/runtime/remoteRuntimeProvider";
import { getRuntimeProvider, listRemoteRuntimeProviders } from "@/features/notebook/runtime/runtimeRegistry";
import type { EditorDocument } from "@/features/editor/types/editor";
import type { KernelStatusEvent, NotebookExecutionEvent } from "@/services/notebook/notebookTypes";

const mockInvoke = vi.fn();
const kernelStatusListeners = new Set<(ev: { payload: KernelStatusEvent }) => void>();
const execEventListeners = new Set<(ev: { payload: NotebookExecutionEvent }) => void>();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (eventName: string, cb: (ev: { payload: never }) => void) => {
    if (eventName === "notebook://kernel-status") {
      kernelStatusListeners.add(cb as (ev: { payload: KernelStatusEvent }) => void);
    } else if (eventName === "notebook://execution-event") {
      execEventListeners.add(cb as (ev: { payload: NotebookExecutionEvent }) => void);
    }
    return () => {
      kernelStatusListeners.delete(cb as (ev: { payload: KernelStatusEvent }) => void);
      execEventListeners.delete(cb as (ev: { payload: NotebookExecutionEvent }) => void);
    };
  }),
}));

describe("SUTRA Remote Compute Providers & Notebook Integration", () => {
  beforeEach(() => {
    mockInvoke.mockReset();
    kernelStatusListeners.clear();
    execEventListeners.clear();
  });

  it("validates remote URLs securely, exposes provider registry, and sanitizes SVG outputs", () => {
    expect(validateRemoteEndpointClient("http://example.com/proxy")).toContain("https://");
    expect(validateRemoteEndpointClient("ftp://kaggle.net/proxy")).toContain("https://");
    expect(
      validateRemoteEndpointClient("https://user:pass@kkb-production.jupyter-proxy.kaggle.net/proxy"),
    ).toContain("username/password");
    expect(
      validateRemoteEndpointClient("https://kkb-production.jupyter-proxy.kaggle.net/k/123/jwt/proxy"),
    ).toBeNull();
    expect(validateRemoteEndpointClient("http://127.0.0.1:8888/?token=abc")).toBeNull();

    expect(getRuntimeProvider("local").descriptor.mode).toBe("local");
    expect(getRuntimeProvider("kaggle").descriptor.id).toBe("kaggle");
    expect(listRemoteRuntimeProviders().map((p) => p.descriptor.id)).toContain("kaggle");

    expect(
      kaggleRuntimeProvider.formatStatusBadge({
        connectionStatus: "connected",
        runtimeInfo: {
          profileId: "kaggle:default",
          providerId: "kaggle",
          connectionStatus: "connected",
          sanitizedEndpoint: "https://kkb-production.jupyter-proxy.kaggle.net/k/1/***/proxy",
          serverVersion: "2.14.0",
          kernelId: "k1",
          kernelName: "python3",
          pythonVersion: "3.10.12",
          pythonExecutable: "/opt/conda/bin/python",
          platformInfo: "Linux",
          gpuAvailable: true,
          gpuCount: 1,
          gpus: [{ index: 0, name: "Tesla T4", totalMemoryMb: 15102, freeMemoryMb: 14900 }],
          cudaAvailable: true,
          cudaVersion: "12.1",
          torchVersion: "2.3.0",
          systemMemoryTotalMb: 30000,
          systemMemoryAvailableMb: 26000,
          remoteWorkingDir: "working/sutra-project",
          remoteCwd: "/kaggle/working",
          readOnlyInputs: [],
          sessionStatus: "Idle",
          lastError: null,
        },
        localKernel: null,
      }),
    ).toBe("Kaggle · Tesla T4");

    const dirtySvg = `<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script><rect width="10" height="10" onload="evil()"/></svg>`;
    const cleanSvg = sanitizeNotebookSvg(dirtySvg);
    expect(cleanSvg).not.toContain("<script");
    expect(cleanSvg).not.toContain("onload");
    expect(cleanSvg).toContain("<rect");
  });

  it("connects to Kaggle remote runtime, displays GPU hardware info, runs cell remotely, syncs files, and downloads artifacts", async () => {
    const user = userEvent.setup();
    const initialModel = createEmptyNotebook();
    initialModel.cells[0]!.source = "import torch; print(torch.cuda.get_device_name(0))";
    const content = serializeNotebookJson(initialModel);

    const doc: EditorDocument = {
      id: "nb-remote-1",
      name: "train.ipynb",
      path: "C:\\ws\\train.ipynb",
      documentKind: "notebook",
      language: "json",
      content,
      savedContent: content,
      isDirty: false,
      isUntitled: false,
      isPreview: false,
      isReadOnly: false,
      externalStatus: "ok",
      encoding: "UTF-8",
      lineEnding: "LF",
      cursorPosition: { line: 1, column: 1 },
      selectionCount: 0,
      scrollTop: 0,
      scrollLeft: 0,
      externalRevision: 0,
    };

    const remoteRuntime = {
      profileId: "kaggle:default",
      providerId: "kaggle",
      connectionStatus: "connected",
      sanitizedEndpoint: "https://kkb-production.jupyter-proxy.kaggle.net/k/55/***/proxy",
      serverVersion: "2.14.0",
      kernelId: "remote-kern-1",
      kernelName: "python3",
      pythonVersion: "3.10.12",
      pythonExecutable: "/opt/conda/bin/python",
      platformInfo: "Linux 6.6 (x86_64)",
      gpuAvailable: true,
      gpuCount: 1,
      gpus: [{ index: 0, name: "Tesla T4", totalMemoryMb: 15102, freeMemoryMb: 14800 }],
      cudaAvailable: true,
      cudaVersion: "12.1",
      torchVersion: "2.3.0",
      systemMemoryTotalMb: 30000,
      systemMemoryAvailableMb: 25000,
      remoteWorkingDir: "working/sutra-project",
      remoteCwd: "/kaggle/working",
      readOnlyInputs: ["input/cifar10"],
      sessionStatus: "Idle",
      lastError: null,
    };

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "notebook_discover_kernels") {
        return { kernels: [], bridgePython: null, jupyterReady: false, guidance: [] };
      }
      if (cmd === "remote_list_profiles") return [];
      if (cmd === "remote_get_notebook_binding") return null;
      if (cmd === "remote_get_sync_config") {
        return {
          scopeKey: "C:\\ws",
          profileId: "kaggle:default",
          remoteWorkingDir: "working/sutra-project",
          selectedPaths: ["src"],
          exclusions: [".git", ".env"],
          maxFileSizeMb: 100,
          autoSyncNotebook: true,
          paused: false,
          allowSensitivePaths: [],
          lastSyncedAt: null,
          manifest: {},
        };
      }
      if (cmd === "remote_connect") {
        return { ...remoteRuntime, kernelId: null, gpuAvailable: false, gpus: [] };
      }
      if (cmd === "remote_list_kernels") {
        return {
          reachable: true,
          providerId: "kaggle",
          sanitizedEndpoint: remoteRuntime.sanitizedEndpoint,
          serverVersion: "2.14.0",
          kernelspecs: [{ name: "python3", displayName: "Python 3 (Kaggle)", language: "python" }],
          runningKernels: [],
          detectedWorkingDir: "working/sutra-project",
          readOnlyInputs: ["input/cifar10"],
          message: "Connected",
        };
      }
      if (cmd === "remote_start_kernel") {
        for (const cb of kernelStatusListeners) {
          cb({
            payload: {
              sessionKey: String(args?.sessionKey),
              status: "idle",
              kernelName: "python3",
              message: null,
            },
          });
        }
        return remoteRuntime;
      }
      if (cmd === "remote_execute_cell") {
        const sk = String(args?.sessionKey);
        const rid = String(args?.requestId);
        const cid = String(args?.cellId);
        queueMicrotask(() => {
          for (const cb of execEventListeners) {
            cb({
              payload: {
                sessionKey: sk,
                kind: "output",
                requestId: rid,
                cellId: cid,
                output: { output_type: "stream", name: "stdout", text: "Tesla T4\n" },
              },
            });
            cb({
              payload: {
                sessionKey: sk,
                kind: "execute_reply",
                requestId: rid,
                cellId: cid,
                executionCount: 1,
                status: "ok",
              },
            });
          }
        });
        return null;
      }
      if (cmd === "list_directory") {
        return [
          {
            name: "src",
            path: "C:\\ws\\src",
            parentPath: "C:\\ws",
            isDir: true,
            isHidden: false,
            isSymlink: false,
            hasChildren: true,
          },
        ];
      }
      if (cmd === "remote_plan_sync") {
        return {
          totalFiles: 1,
          uploadCount: 1,
          uploadBytes: 120,
          unchangedCount: 0,
          excludedCount: 0,
          sensitiveWarnings: [],
          oversizedItems: [],
          items: [
            {
              relativePath: "src/train.py",
              localPath: "C:\\ws\\src\\train.py",
              remotePath: "working/sutra-project/src/train.py",
              sizeBytes: 120,
              sha256: "abc",
              disposition: "upload",
              reason: "New file",
            },
          ],
        };
      }
      if (cmd === "remote_run_sync") {
        return [
          {
            transferId: "sync-1",
            uploadedFiles: ["src/train.py"],
            skippedUnchanged: 0,
            failedFiles: [],
            cancelled: false,
            totalBytesUploaded: 120,
            completedAt: 1765000500,
          },
          args?.config,
        ];
      }
      if (cmd === "remote_list_files") {
        return [
          {
            name: "model.pt",
            path: "working/model.pt",
            kind: "file",
            size: 4096,
            lastModified: null,
            writable: true,
            isKaggleInput: false,
          },
        ];
      }
      if (cmd === "remote_download_artifacts") {
        return {
          transferId: "dl-1",
          items: [
            {
              remotePath: "working/model.pt",
              localPath: "C:\\ws\\outputs\\model.pt",
              sizeBytes: 4096,
              sha256: "deadbeef",
              resolution: "written",
            },
          ],
          failed: [],
          cancelled: false,
          totalBytesDownloaded: 4096,
        };
      }
      return null;
    });

    const onContentChange = vi.fn();
    render(
      <NotebookEditor
        document={doc}
        workspaceRoot="C:\\ws"
        theme="dark"
        onContentChange={onContentChange}
      />,
    );

    // Switch runtime mode to Kaggle GPU (Remote) -> opens connection dialog
    await user.selectOptions(
      await screen.findByLabelText("Select runtime mode"),
      "remote:kaggle",
    );

    const dialog = await screen.findByRole("dialog", {
      name: "Remote Compute Connection",
    });
    const urlInput = within(dialog).getByLabelText("Remote Jupyter connection URL");
    await user.type(
      urlInput,
      "https://kkb-production.jupyter-proxy.kaggle.net/k/55/secretjwt/proxy",
    );
    await user.click(within(dialog).getByRole("button", { name: /^Connect$/i }));

    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "remote_connect",
        expect.anything(),
      );
    });

    await user.click(within(dialog).getByRole("button", { name: "Close remote compute modal" }));

    // Execute cell on remote Kaggle runtime -> starts remote kernel & renders Tesla T4 output
    await user.click(screen.getByRole("button", { name: /Run cell 1/i }));
    expect(await screen.findByText(/Tesla T4/, { selector: "pre" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Runtime Kaggle · Tesla T4/i })).toBeInTheDocument();

    // Open Sync & Remote Artifacts modal -> run upload sync and download artifact
    await user.click(screen.getByRole("button", { name: "Sync and Remote Artifacts" }));
    const syncDialog = await screen.findByRole("dialog", {
      name: "Remote Synchronization and Artifacts",
    });
    await user.click(within(syncDialog).getByRole("button", { name: /Sync Now/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("remote_run_sync", expect.anything());
    });

    await user.click(within(syncDialog).getByRole("tab", { name: /Remote → Local Artifacts/i }));
    const modelCheck = await within(syncDialog).findByLabelText("Select model.pt");
    await user.click(modelCheck);
    await user.click(within(syncDialog).getByRole("button", { name: /Download All Selected/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith(
        "remote_download_artifacts",
        expect.objectContaining({
          request: expect.objectContaining({
            remotePaths: ["working/model.pt"],
          }),
        }),
      );
    });
  });

  it("prompts trust approval for external local paths, transforms remote execution copy while keeping local paths in notebook, and shows sync details", async () => {
    const user = userEvent.setup();
    const ptPath = "C:\\Users\\MaharshiJB\\RDD\\models\\potholes\\pothole_detection_v1.pt";
    const mp4Path = "C:\\Users\\MaharshiJB\\RDD\\inputs\\WithGPX\\road_73\\road_footage_73.mp4";
    const cellSource = [
      "from ultralytics import YOLO",
      `model = YOLO(r"${ptPath}")`,
      `results = model.predict(r"${mp4Path}", conf=0.25)`,
    ].join("\n");

    const rddContent = JSON.stringify(
      {
        nbformat: 4,
        nbformat_minor: 5,
        metadata: {
          kernelspec: { name: "python3", display_name: "Python 3" },
        },
        cells: [
          {
            cell_type: "code",
            id: "cell-rdd-1",
            metadata: {},
            execution_count: null,
            outputs: [],
            source: cellSource,
          },
        ],
      },
      null,
      2,
    );

    const doc: EditorDocument = {
      id: "doc-rdd-1",
      name: "rdd_train.ipynb",
      path: "C:\\ws\\rdd_train.ipynb",
      content: rddContent,
      savedContent: rddContent,
      language: "json",
      documentKind: "notebook",
      lineEnding: "LF",
      encoding: "UTF-8",
      isUntitled: false,
      isDirty: false,
      isReadOnly: false,
      isPreview: false,
      externalStatus: "ok",
      cursorPosition: { line: 1, column: 1 },
      selectionCount: 0,
      scrollTop: 0,
      scrollLeft: 0,
      externalRevision: 0,
    };

    const trustedRoots: string[] = [];
    const executedCodes: string[] = [];
    let execCount = 0;

    mockInvoke.mockImplementation(async (cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "notebook_discover_kernels") {
        return { kernels: [], pythonPath: null, jupyterReady: true, guidance: [] };
      }
      if (cmd === "remote_list_profiles") {
        return [
          {
            id: "kaggle:default",
            providerId: "kaggle",
            profileName: "Kaggle GPU Session",
            sanitizedEndpoint: "https://kkb-production.jupyter-proxy.kaggle.net/k/55/***/proxy",
            credentialKey: "sutra.remote.kaggle:default",
            hasSavedCredential: true,
            remoteWorkingDir: "working/sutra-project",
            lastConnectedAt: 1765000000,
            lastRuntimeSummary: "Tesla T4",
            lastStatus: "connected",
          },
        ];
      }
      if (cmd === "remote_get_notebook_binding") {
        return {
          notebookKey: "C:\\ws\\rdd_train.ipynb",
          runtimeMode: "remote",
          profileId: "kaggle:default",
          remoteKernelId: "kern-rdd",
          remoteKernelName: "python3",
        };
      }
      if (cmd === "remote_get_runtime_info") {
        return {
          profileId: "kaggle:default",
          providerId: "kaggle",
          connectionStatus: "connected",
          sanitizedEndpoint: "https://kkb-production.jupyter-proxy.kaggle.net/k/55/***/proxy",
          serverVersion: "2.14.0",
          kernelId: "kern-rdd",
          kernelName: "python3",
          pythonVersion: "3.10.12",
          pythonExecutable: "/opt/conda/bin/python",
          platformInfo: "Linux 6.6",
          gpuAvailable: true,
          gpuCount: 1,
          gpus: [{ index: 0, name: "Tesla T4", totalMemoryMb: 15102, freeMemoryMb: 14900 }],
          cudaAvailable: true,
          cudaVersion: "12.1",
          torchVersion: "2.3.0",
          systemMemoryTotalMb: 30000,
          systemMemoryAvailableMb: 26000,
          remoteWorkingDir: "working/sutra-project",
          remoteCwd: "/kaggle/working",
          readOnlyInputs: [],
          sessionStatus: "Kernel ready",
          lastError: null,
        };
      }
      if (cmd === "remote_get_sync_config") {
        return {
          scopeKey: "C:\\ws",
          profileId: "kaggle:default",
          remoteWorkingDir: "working/sutra-project",
          selectedPaths: [],
          exclusions: [".git"],
          maxFileSizeMb: 250,
          autoSyncNotebook: false,
          paused: false,
          allowSensitivePaths: [],
          lastSyncedAt: null,
          manifest: {},
        };
      }
      if (cmd === "remote_add_trusted_root") {
        const rp = String(args?.rootPath ?? "");
        trustedRoots.push(rp);
        return {
          id: "root-rdd",
          rootPath: rp,
          label: "RDD",
          remoteSubdir: "RDD",
          addedAt: 1765000000,
        };
      }
      if (cmd === "remote_prepare_cell_execution") {
        if (trustedRoots.length === 0) {
          return {
            ready: false,
            transformedCode: cellSource,
            originalCodePreserved: true,
            statusLabel: "Approval required",
            references: [
              {
                originalText: ptPath,
                localPath: ptPath,
                remotePath: "",
                remoteContentsPath: "",
                kind: "file",
                sizeBytes: 12000000,
                sha256: null,
                status: "needs-trust",
                changeState: "blocked",
                lastSyncedAt: null,
                lineNumber: 2,
                error: "Outside workspace",
              },
            ],
            uploadedCount: 0,
            reusedCount: 0,
            totalUploadedBytes: 0,
            needsTrustRoots: [
              {
                suggestedRoot: "C:\\Users\\MaharshiJB\\RDD",
                label: "RDD",
                referencedPaths: [ptPath, mp4Path],
                reason: "Approve external folder C:\\Users\\MaharshiJB\\RDD",
              },
            ],
            needsSensitivePaths: [],
            needsLargeConfirm: [],
            warnings: [],
            errorMessage: null,
          };
        }
        const transformed = [
          "from ultralytics import YOLO",
          'model = YOLO("/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt")',
          'results = model.predict("/kaggle/working/sutra-project/RDD/inputs/WithGPX/road_73/road_footage_73.mp4", conf=0.25)',
        ].join("\n");
        return {
          ready: true,
          transformedCode: transformed,
          originalCodePreserved: true,
          statusLabel: "Sync complete",
          references: [
            {
              originalText: ptPath,
              localPath: ptPath,
              remotePath: "/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt",
              remoteContentsPath: "working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt",
              kind: "file",
              sizeBytes: 12000000,
              sha256: "deadbeef12345678",
              status: "uploaded",
              changeState: "new",
              lastSyncedAt: 1765000100,
              lineNumber: 2,
              error: null,
            },
          ],
          uploadedCount: 2,
          reusedCount: 0,
          totalUploadedBytes: 24000000,
          needsTrustRoots: [],
          needsSensitivePaths: [],
          needsLargeConfirm: [],
          warnings: [],
          errorMessage: null,
        };
      }
      if (cmd === "remote_snapshot_artifacts") {
        return [];
      }
      if (cmd === "remote_start_kernel") {
        queueMicrotask(() => {
          for (const cb of kernelStatusListeners) {
            cb({
              payload: {
                sessionKey: "C:\\ws\\rdd_train.ipynb",
                status: "idle",
                kernelName: "python3",
                message: null,
              },
            });
          }
        });
        return null;
      }
      if (cmd === "remote_execute_cell") {
        executedCodes.push(String(args?.code ?? ""));
        const reqId = String(args?.requestId ?? "");
        const cellId = String(args?.cellId ?? "");
        execCount += 1;
        queueMicrotask(() => {
          for (const cb of execEventListeners) {
            cb({
              payload: {
                sessionKey: "C:\\ws\\rdd_train.ipynb",
                kind: "output",
                requestId: reqId,
                cellId,
                output: {
                  output_type: "stream",
                  name: "stdout",
                  text: "YOLO inference finished\n",
                },
              },
            });
            cb({
              payload: {
                sessionKey: "C:\\ws\\rdd_train.ipynb",
                kind: "execute_reply",
                requestId: reqId,
                cellId,
                executionCount: execCount,
                status: "ok",
              },
            });
          }
        });
        return null;
      }
      if (cmd === "remote_collect_generated_artifacts") {
        return {
          detectedCount: 1,
          downloaded: [
            {
              remotePath: "working/sutra-project/runs/pred.mp4",
              localPath: "C:\\ws\\outputs\\runs\\pred.mp4",
              sizeBytes: 2048,
              sha256: "abc123",
              resolution: "written",
            },
          ],
          failed: [],
          pendingManual: [],
          message: null,
        };
      }
      return null;
    });

    const onContentChange = vi.fn();
    render(
      <NotebookEditor
        document={doc}
        workspaceRoot="C:\\ws"
        theme="dark"
        onContentChange={onContentChange}
      />,
    );

    // Wait for remote binding hydration
    const pill = await screen.findByRole("button", { name: /Transparent file sync/i });
    expect(pill).toBeInTheDocument();

    // Run cell -> opens trust approval modal because C:\Users\MaharshiJB\RDD is outside C:\ws
    await user.click(screen.getByRole("button", { name: /Run cell 1/i }));
    const approvalModal = await screen.findByRole("dialog", {
      name: "Approve Remote File Synchronization",
    });
    expect(within(approvalModal).getByDisplayValue("C:\\Users\\MaharshiJB\\RDD")).toBeInTheDocument();

    await user.click(within(approvalModal).getByRole("button", { name: /Approve & Trust Folder/i }));

    // Executes transformed Kaggle path code remotely while preserving Windows path in saved notebook
    expect(await screen.findByText(/YOLO inference finished/, { selector: "pre" })).toBeInTheDocument();
    expect(executedCodes[0]).toContain(
      "/kaggle/working/sutra-project/RDD/models/potholes/pothole_detection_v1.pt",
    );
    const latestSavedJson = onContentChange.mock.calls.at(-1)?.[1] as string;
    expect(latestSavedJson).toContain("pothole_detection_v1.pt");
    expect(latestSavedJson).toContain("C:\\\\Users\\\\MaharshiJB\\\\RDD");
    expect(latestSavedJson).not.toContain("/kaggle/working/sutra-project");

    // Open transparent sync details popover and verify path + SHA + retrieved output appear
    await user.click(screen.getByRole("button", { name: /Transparent file sync/i }));
    const detailsDialog = await screen.findByRole("dialog", {
      name: "Synchronized Path Details",
    });
    expect(within(detailsDialog).getByText(/deadbeef/)).toBeInTheDocument();
    expect(within(detailsDialog).getByText(/Retrieved Outputs/i)).toBeInTheDocument();
  });
});

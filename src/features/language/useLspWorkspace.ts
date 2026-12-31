import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { normalizePathKey } from "@/features/editor/state/editorReducer";
import type { EditorDocument } from "@/features/editor/types/editor";
import { applyLspTextEdits } from "@/features/language/codemirrorLspExtension";
import {
  lspApplyUnopenedFileEdits,
  lspCancelRequests,
  lspCodeActions,
  lspCompletion,
  lspDidChange,
  lspDidClose,
  lspDidOpen,
  lspDidSave,
  lspDiscoverServers,
  lspDocumentSymbols,
  lspExecuteCommand,
  lspFormatDocument,
  lspGoto,
  lspHover,
  lspReferences,
  lspRename,
  lspRestartServer,
  lspSemanticTokens,
  lspStopWorkspaceServers,
  lspUpdateServerConfig,
  lspWorkspaceSymbols,
  onLspDiagnostics,
  onLspLog,
  onLspStatus,
} from "@/services/language/languageService";
import type {
  LspCodeActionItem,
  LspCompletionItem,
  LspDiagnosticItem,
  LspDiagnosticsEvent,
  LspFileEditBatch,
  LspGotoKind,
  LspLocationItem,
  LspPosition,
  LspRange,
  LspSemanticToken,
  LspServerDiscoveryInfo,
  LspServerUserConfig,
  LspStatusEvent,
  LspSymbolItem,
} from "@/services/language/languageTypes";

export interface WorkspaceProblemItem {
  id: string;
  uri: string;
  path: string;
  serverId: string;
  diagnostic: LspDiagnosticItem;
}

export type LspPickerState =
  | {
      kind: "locations";
      title: string;
      items: LspLocationItem[];
    }
  | {
      kind: "symbols";
      title: string;
      items: LspSymbolItem[];
      allowWorkspaceQuery?: boolean;
    }
  | {
      kind: "code-actions";
      title: string;
      docRef: string;
      items: LspCodeActionItem[];
    }
  | {
      kind: "rename";
      docRef: string;
      position: LspPosition;
      initialName: string;
    };

interface UseLspWorkspaceOptions {
  workspaceRoot: string | null;
  documents: readonly EditorDocument[];
  activeDocument: EditorDocument | null;
  tabSize: number;
  insertSpaces: boolean;
  onApplyDocumentContent: (docId: string, nextContent: string) => void;
  onJumpToLocation: (
    path: string,
    line: number,
    column: number,
  ) => Promise<void>;
  onLog: (source: string, message: string, level?: "info" | "error") => void;
  onNotify: (tone: "error" | "info", message: string) => void;
}

function getDocRef(doc: EditorDocument): string {
  return doc.path ?? `untitled:///${doc.id}/${encodeURIComponent(doc.name)}`;
}

export function useLspWorkspace({
  workspaceRoot,
  documents,
  activeDocument,
  tabSize,
  insertSpaces,
  onApplyDocumentContent,
  onJumpToLocation,
  onLog,
  onNotify,
}: UseLspWorkspaceOptions) {
  const [servers, setServers] = useState<LspServerDiscoveryInfo[]>([]);
  const [statusByServerId, setStatusByServerId] = useState<
    Record<string, LspStatusEvent>
  >({});
  const [diagnosticsByUri, setDiagnosticsByUri] = useState<
    Record<string, LspDiagnosticsEvent>
  >({});
  const [semanticTokensByDocRef, setSemanticTokensByDocRef] = useState<
    Record<string, LspSemanticToken[]>
  >({});
  const [pickerState, setPickerState] = useState<LspPickerState | null>(null);

  const syncedDocsRef = useRef<
    Map<
      string,
      {
        docRef: string;
        language: string;
        version: number;
        lastContent: string;
        wasDirty: boolean;
      }
    >
  >(new Map());
  const prevWorkspaceRef = useRef<string | null>(workspaceRoot);
  const documentsRef = useRef(documents);
  documentsRef.current = documents;
  const activeDocRef = useRef(activeDocument);
  activeDocRef.current = activeDocument;
  const onLogRef = useRef(onLog);
  onLogRef.current = onLog;
  const onNotifyRef = useRef(onNotify);
  onNotifyRef.current = onNotify;

  const refreshServers = useCallback(async () => {
    try {
      const list = await lspDiscoverServers();
      if (Array.isArray(list)) {
        setServers(list);
      }
    } catch {
      // Non-Tauri environment
    }
  }, []);

  useEffect(() => {
    void refreshServers();
  }, [refreshServers]);

  // Listen to backend LSP events
  useEffect(() => {
    let unDiag: (() => void) | null = null;
    let unStatus: (() => void) | null = null;
    let unLog: (() => void) | null = null;

    onLspDiagnostics((ev) => {
      const key = ev.path ? normalizePathKey(ev.path) : ev.uri;
      setDiagnosticsByUri((prev) => ({
        ...prev,
        [key]: ev,
      }));
    })
      .then((fn) => {
        unDiag = fn;
      })
      .catch(() => {});

    onLspStatus((ev) => {
      setStatusByServerId((prev) => ({
        ...prev,
        [ev.serverId]: ev,
      }));
      if (ev.status === "error" && ev.message) {
        onLogRef.current("LSP", `[${ev.serverId}] ${ev.message}`, "error");
      } else if (ev.status === "ready") {
        onLogRef.current("LSP", `[${ev.serverId}] Ready`, "info");
      }
    })
      .then((fn) => {
        unStatus = fn;
      })
      .catch(() => {});

    onLspLog((ev) => {
      onLogRef.current("LSP", `[${ev.serverId}] ${ev.message}`, "info");
    })
      .then((fn) => {
        unLog = fn;
      })
      .catch(() => {});

    return () => {
      unDiag?.();
      unStatus?.();
      unLog?.();
    };
  }, []);

  // Stop previous workspace servers on workspace transition
  useEffect(() => {
    const prevWs = prevWorkspaceRef.current;
    if (prevWs !== workspaceRoot) {
      prevWorkspaceRef.current = workspaceRoot;
      if (prevWs) {
        void lspStopWorkspaceServers(prevWs).catch(() => {});
      }
      syncedDocsRef.current.clear();
      setStatusByServerId({});
      setDiagnosticsByUri({});
      setSemanticTokensByDocRef({});
    }
  }, [workspaceRoot]);

  const fetchSemanticTokens = useCallback(
    async (docRef: string) => {
      try {
        const tokens = await lspSemanticTokens(docRef);
        setSemanticTokensByDocRef((prev) => ({
          ...prev,
          [normalizePathKey(docRef)]: tokens,
        }));
      } catch {
        // Ignore if server doesn't advertise semantic tokens
      }
    },
    [],
  );

  // Synchronize open text documents (`didOpen`, `didChange`, `didSave`, `didClose`)
  useEffect(() => {
    const currentTextDocs = documents.filter(
      (doc) => doc.documentKind !== "notebook",
    );
    const activeIds = new Set(currentTextDocs.map((d) => d.id));

    for (const [docId, tracked] of Array.from(syncedDocsRef.current.entries())) {
      if (!activeIds.has(docId)) {
        syncedDocsRef.current.delete(docId);
        void lspDidClose(tracked.docRef).catch(() => {});
      }
    }

    for (const doc of currentTextDocs) {
      const docRef = getDocRef(doc);
      const existing = syncedDocsRef.current.get(doc.id);

      if (
        !existing ||
        existing.docRef !== docRef ||
        existing.language !== doc.language
      ) {
        if (existing) {
          void lspDidClose(existing.docRef).catch(() => {});
        }
        const entry = {
          docRef,
          language: doc.language,
          version: 1,
          lastContent: doc.content,
          wasDirty: doc.isDirty,
        };
        syncedDocsRef.current.set(doc.id, entry);

        void lspDidOpen(
          workspaceRoot,
          docRef,
          doc.language,
          1,
          doc.content,
        )
          .then((status) => {
            if (status) {
              setStatusByServerId((prev) => ({
                ...prev,
                [status.serverId]: status,
              }));
              if (status.status === "ready") {
                void fetchSemanticTokens(docRef);
              }
            }
          })
          .catch(() => {});
        continue;
      }

      if (existing.lastContent !== doc.content) {
        const nextVersion = existing.version + 1;
        existing.version = nextVersion;
        existing.lastContent = doc.content;
        void lspDidChange(
          docRef,
          nextVersion,
          [{ range: null, text: doc.content }],
          doc.content,
        )
          .then(() => {
            void fetchSemanticTokens(docRef);
          })
          .catch(() => {});
      }

      if (existing.wasDirty && !doc.isDirty) {
        void lspDidSave(docRef, doc.content).catch(() => {});
      }
      existing.wasDirty = doc.isDirty;
    }
  }, [documents, workspaceRoot, fetchSemanticTokens]);

  const activeServerStatus = useMemo((): LspStatusEvent | null => {
    if (!activeDocument || activeDocument.documentKind === "notebook") {
      return null;
    }
    const lang = activeDocument.language.toLowerCase();
    for (const st of Object.values(statusByServerId)) {
      if (st.languages.includes(lang)) {
        return st;
      }
    }
    const spec = servers.find((s) => s.languages.includes(lang));
    if (!spec) return null;
    return {
      workspaceKey: workspaceRoot ?? "__global__",
      serverId: spec.id,
      languages: spec.languages,
      status: !spec.enabled
        ? "stopped"
        : spec.available
          ? "stopped"
          : "unavailable",
      message: !spec.available
        ? `Install ${spec.command}: ${spec.installHint}`
        : null,
      capabilities: null,
    };
  }, [activeDocument, servers, statusByServerId, workspaceRoot]);

  const getDiagnosticsForDoc = useCallback(
    (docRef: string): LspDiagnosticItem[] => {
      const key = normalizePathKey(docRef);
      return diagnosticsByUri[key]?.diagnostics ?? [];
    },
    [diagnosticsByUri],
  );

  const allProblems = useMemo<WorkspaceProblemItem[]>(() => {
    const list: WorkspaceProblemItem[] = [];
    for (const ev of Object.values(diagnosticsByUri)) {
      const filePath = ev.path ?? ev.uri;
      ev.diagnostics.forEach((diagnostic, idx) => {
        list.push({
          id: `${ev.uri}:${idx}:${diagnostic.range.start.line}:${diagnostic.range.start.character}`,
          uri: ev.uri,
          path: filePath,
          serverId: ev.serverId,
          diagnostic,
        });
      });
    }
    return list.sort(
      (a, b) =>
        a.diagnostic.severity - b.diagnostic.severity ||
        a.path.localeCompare(b.path) ||
        a.diagnostic.range.start.line - b.diagnostic.range.start.line,
    );
  }, [diagnosticsByUri]);

  const applyFileEditBatches = useCallback(
    async (batches: LspFileEditBatch[]) => {
      for (const batch of batches) {
        const targetPath = batch.path;
        if (!targetPath) continue;
        const normTarget = normalizePathKey(targetPath);
        const openDoc = documentsRef.current.find(
          (d) =>
            d.path !== null && normalizePathKey(d.path) === normTarget,
        );
        if (openDoc) {
          const nextContent = applyLspTextEdits(openDoc.content, batch.edits);
          onApplyDocumentContent(openDoc.id, nextContent);
        } else {
          await lspApplyUnopenedFileEdits(
            workspaceRoot,
            targetPath,
            batch.edits,
          );
        }
      }
    },
    [onApplyDocumentContent, workspaceRoot],
  );

  const triggerGoto = useCallback(
    async (kind: LspGotoKind, pos: LspPosition) => {
      const doc = activeDocRef.current;
      if (!doc || doc.documentKind === "notebook") return;
      const docRef = getDocRef(doc);
      try {
        const locs = await lspGoto(docRef, pos.line, pos.character, kind);
        if (locs.length === 0) {
          onNotifyRef.current("info", `No ${kind} location found.`);
          return;
        }
        if (locs.length === 1 && locs[0]!.path) {
          await onJumpToLocation(
            locs[0]!.path,
            locs[0]!.range.start.line + 1,
            locs[0]!.range.start.character + 1,
          );
          return;
        }
        setPickerState({
          kind: "locations",
          title: `Select ${kind} target`,
          items: locs,
        });
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : `Failed ${kind} lookup.`,
        );
      }
    },
    [onJumpToLocation],
  );

  const triggerReferences = useCallback(async (pos: LspPosition) => {
    const doc = activeDocRef.current;
    if (!doc || doc.documentKind === "notebook") return;
    const docRef = getDocRef(doc);
    try {
      const locs = await lspReferences(docRef, pos.line, pos.character, true);
      if (locs.length === 0) {
        onNotifyRef.current("info", "No references found.");
        return;
      }
      setPickerState({
        kind: "locations",
        title: `References (${locs.length})`,
        items: locs,
      });
    } catch (err) {
      onNotifyRef.current(
        "error",
        err instanceof Error ? err.message : "Failed to find references.",
      );
    }
  }, []);

  const triggerDocumentSymbols = useCallback(async () => {
    const doc = activeDocRef.current;
    if (!doc || doc.documentKind === "notebook") return;
    const docRef = getDocRef(doc);
    try {
      const syms = await lspDocumentSymbols(docRef);
      setPickerState({
        kind: "symbols",
        title: `Symbols in ${doc.name}`,
        items: syms,
        allowWorkspaceQuery: true,
      });
    } catch (err) {
      onNotifyRef.current(
        "error",
        err instanceof Error ? err.message : "Failed to list symbols.",
      );
    }
  }, []);

  const queryWorkspaceSymbols = useCallback(async (query: string) => {
    const doc = activeDocRef.current;
    if (!doc || doc.documentKind === "notebook") return;
    const docRef = getDocRef(doc);
    try {
      const syms = await lspWorkspaceSymbols(docRef, query);
      setPickerState({
        kind: "symbols",
        title: "Workspace Symbols",
        items: syms,
        allowWorkspaceQuery: true,
      });
    } catch (err) {
      onNotifyRef.current(
        "error",
        err instanceof Error ? err.message : "Failed workspace symbol search.",
      );
    }
  }, []);

  const openRenamePrompt = useCallback(
    (pos: LspPosition, currentWord = "") => {
      const doc = activeDocRef.current;
      if (!doc || doc.documentKind === "notebook" || doc.isReadOnly) return;
      setPickerState({
        kind: "rename",
        docRef: getDocRef(doc),
        position: pos,
        initialName: currentWord,
      });
    },
    [],
  );

  const performRename = useCallback(
    async (docRef: string, pos: LspPosition, newName: string) => {
      try {
        const batches = await lspRename(
          docRef,
          pos.line,
          pos.character,
          newName,
        );
        await applyFileEditBatches(batches);
        setPickerState(null);
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : "Rename failed.",
        );
      }
    },
    [applyFileEditBatches],
  );

  const triggerCodeActions = useCallback(
    async (range: LspRange) => {
      const doc = activeDocRef.current;
      if (!doc || doc.documentKind === "notebook") return;
      const docRef = getDocRef(doc);
      const localDiags = getDiagnosticsForDoc(docRef);
      try {
        const actions = await lspCodeActions(docRef, range, localDiags);
        if (actions.length === 0) {
          onNotifyRef.current("info", "No code actions available at cursor.");
          return;
        }
        setPickerState({
          kind: "code-actions",
          title: "Code Actions & Quick Fixes",
          docRef,
          items: actions,
        });
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : "Failed to load code actions.",
        );
      }
    },
    [getDiagnosticsForDoc],
  );

  const applyCodeAction = useCallback(
    async (docRef: string, action: LspCodeActionItem) => {
      try {
        if (action.edits.length > 0) {
          await applyFileEditBatches(action.edits);
        }
        if (action.command && typeof action.command === "object") {
          const cmdObj = action.command as Record<string, unknown>;
          if (typeof cmdObj.command === "string") {
            await lspExecuteCommand(
              docRef,
              cmdObj.command,
              Array.isArray(cmdObj.arguments) ? cmdObj.arguments : null,
            );
          }
        }
        setPickerState(null);
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : "Failed to apply code action.",
        );
      }
    },
    [applyFileEditBatches],
  );

  const triggerFormat = useCallback(
    async (range: LspRange | null) => {
      const doc = activeDocRef.current;
      if (!doc || doc.documentKind === "notebook" || doc.isReadOnly) return;
      const docRef = getDocRef(doc);
      try {
        const edits = await lspFormatDocument(
          docRef,
          range,
          tabSize,
          insertSpaces,
        );
        if (edits.length > 0) {
          const next = applyLspTextEdits(doc.content, edits);
          onApplyDocumentContent(doc.id, next);
        }
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : "Format failed.",
        );
      }
    },
    [insertSpaces, onApplyDocumentContent, tabSize],
  );

  const updateServerConfig = useCallback(
    async (serverId: string, config: LspServerUserConfig) => {
      try {
        const updated = await lspUpdateServerConfig(
          serverId,
          config,
          workspaceRoot,
        );
        if (Array.isArray(updated)) {
          setServers(updated);
        }
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : "Failed to update LSP config.",
        );
      }
    },
    [workspaceRoot],
  );

  const restartActiveOrServer = useCallback(
    async (languageId: string, serverId: string) => {
      try {
        const status = await lspRestartServer(
          workspaceRoot,
          languageId,
          serverId,
        );
        if (status) {
          setStatusByServerId((prev) => ({
            ...prev,
            [status.serverId]: status,
          }));
        }
        // Re-synchronize open docs belonging to this server
        for (const doc of documentsRef.current) {
          if (doc.documentKind !== "notebook") {
            const docRef = getDocRef(doc);
            syncedDocsRef.current.delete(doc.id);
            void lspDidOpen(
              workspaceRoot,
              docRef,
              doc.language,
              1,
              doc.content,
            );
          }
        }
      } catch (err) {
        onNotifyRef.current(
          "error",
          err instanceof Error ? err.message : "Failed to restart server.",
        );
      }
    },
    [workspaceRoot],
  );

  const activeDocDiagnostics = useMemo((): LspDiagnosticItem[] => {
    if (!activeDocument || activeDocument.documentKind === "notebook") return [];
    return getDiagnosticsForDoc(getDocRef(activeDocument));
  }, [activeDocument, getDiagnosticsForDoc]);

  const activeDocSemanticTokens = useMemo((): LspSemanticToken[] => {
    if (!activeDocument || activeDocument.documentKind === "notebook") return [];
    return semanticTokensByDocRef[normalizePathKey(getDocRef(activeDocument))] ?? [];
  }, [activeDocument, semanticTokensByDocRef]);

  const requestCompletionForEditor = useCallback(
    async (
      docRef: string,
      line: number,
      character: number,
      triggerChar: string | null,
    ): Promise<LspCompletionItem[]> => {
      return lspCompletion(docRef, line, character, triggerChar);
    },
    [],
  );

  const requestHoverForEditor = useCallback(
    async (
      docRef: string,
      line: number,
      character: number,
    ): Promise<string | null> => {
      const hover = await lspHover(docRef, line, character);
      return hover?.contents ?? null;
    },
    [],
  );

  const cancelDocRequestsForEditor = useCallback((docRef: string) => {
    void lspCancelRequests(docRef).catch(() => {});
  }, []);

  return {
    servers,
    statusByServerId,
    activeServerStatus,
    allProblems,
    activeDocDiagnostics,
    activeDocSemanticTokens,
    pickerState,
    setPickerState,
    refreshServers,
    updateServerConfig,
    restartServer: restartActiveOrServer,
    getDiagnosticsForDoc,
    requestCompletionForEditor,
    requestHoverForEditor,
    cancelDocRequestsForEditor,
    triggerGoto,
    triggerReferences,
    triggerDocumentSymbols,
    queryWorkspaceSymbols,
    openRenamePrompt,
    performRename,
    triggerCodeActions,
    applyCodeAction,
    triggerFormat,
  };
}

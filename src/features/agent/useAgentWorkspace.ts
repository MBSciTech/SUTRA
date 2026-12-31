import { useCallback, useEffect, useRef, useState } from "react";
import {
  addAgentWorkspaceRoot,
  cancelAgentTask,
  createAgentConversation,
  deleteAgentApiKey,
  deleteAgentConversation,
  getAgentApiKeyStatus,
  getAgentSettings,
  listAgentConversations,
  listAgentPermissionRules,
  listAgentWorkspaceRoots,
  loadAgentConversationBundle,
  onAgentApprovalRequest,
  onAgentJournalUpdated,
  onAgentRunState,
  onAgentStreamDelta,
  onAgentTaskPlan,
  onAgentTerminalOutput,
  onAgentToolCall,
  onAgentUsageUpdated,
  previewAgentContext,
  removeAgentWorkspaceRoot,
  renameAgentConversation,
  resolveAgentApproval,
  revertAgentJournalEntry,
  revokeAgentPermissionRule,
  saveAgentApiKey,
  saveAgentSettings,
  sendAgentPrompt,
  setAgentActiveWorkspace,
  testAgentConnection,
} from "@/services/agent/agentService";
import type {
  ActiveEditorContext,
  AgentApiKeyStatus,
  AgentConnectionTestResult,
  AgentPhaseTraceEntry,
  AgentRunEvent,
  AgentSettings,
  AgentTerminalOutputEvent,
  AiApprovalRecord,
  AiChangeJournalRecord,
  AiConversationRecord,
  AiMessageRecord,
  AiPermissionRuleRecord,
  AiTaskRecord,
  AiTaskStepRecord,
  AiToolCallRecord,
  AiUsageSummary,
  AiWorkspaceRootRecord,
  ApprovalDecision,
  ApprovalRequestPayload,
  ContextAttachment,
  ContextBuildPreview,
  ThinkingLevel,
} from "@/services/agent/agentTypes";

export interface AgentStreamingBuffer {
  taskId: string;
  messageId: string;
  text: string;
  thinking: string;
}

const MAX_TERMINAL_LOG_LINES = 400;

export function useAgentWorkspace(params: {
  workspaceRoot: string | null;
  activeFilePath: string | null;
  selectedText: string | null;
  diagnosticsSummary: string | null;
  getActiveEditorContext?: () => ActiveEditorContext | null;
  onWorkspaceMutated?: () => void;
  onNotify?: (tone: "error" | "info", message: string) => void;
}) {
  const {
    workspaceRoot,
    activeFilePath,
    selectedText,
    diagnosticsSummary,
    getActiveEditorContext,
    onWorkspaceMutated,
    onNotify,
  } = params;

  const [apiKeyStatus, setApiKeyStatus] = useState<AgentApiKeyStatus>({
    configured: false,
    storedInOsKeyring: false,
    maskedPreview: null,
  });
  const [settings, setSettings] = useState<AgentSettings>({
    model: "gemini-4-neon",
    thinkingLevel: "medium",
    autonomyPolicy: "balanced",
    contextBudgetChars: 120_000,
    maxToolCalls: 24,
    maxDurationSecs: 600,
    maxRetries: 2,
    requestTimeoutSecs: 120,
    extraSensitivePatterns: [],
  });
  const [conversations, setConversations] = useState<AiConversationRecord[]>([]);
  const [searchQuery, setSearchQuery] = useState("");
  const [activeConversationId, setActiveConversationId] = useState<string | null>(
    null,
  );
  const [messages, setMessages] = useState<AiMessageRecord[]>([]);
  const [tasks, setTasks] = useState<AiTaskRecord[]>([]);
  const [stepsByTask, setStepsByTask] = useState<
    Record<string, AiTaskStepRecord[]>
  >({});
  const [toolCallsByTask, setToolCallsByTask] = useState<
    Record<string, AiToolCallRecord[]>
  >({});
  const [approvalsByTask, setApprovalsByTask] = useState<
    Record<string, AiApprovalRecord[]>
  >({});
  const [changeJournal, setChangeJournal] = useState<AiChangeJournalRecord[]>(
    [],
  );
  const [usageSummary, setUsageSummary] = useState<AiUsageSummary>({
    totalRequests: 0,
    totalInputTokens: 0,
    totalOutputTokens: 0,
    totalCachedTokens: 0,
    totalThoughtTokens: 0,
  });

  const [runState, setRunState] = useState<AgentRunEvent | null>(null);
  const [phaseTraceByTask, setPhaseTraceByTask] = useState<
    Record<string, AgentPhaseTraceEntry[]>
  >({});
  const [streaming, setStreaming] = useState<AgentStreamingBuffer | null>(null);
  const [pendingApproval, setPendingApproval] =
    useState<ApprovalRequestPayload | null>(null);
  const [terminalEvents, setTerminalEvents] = useState<
    AgentTerminalOutputEvent[]
  >([]);
  const [attachments, setAttachments] = useState<ContextAttachment[]>([]);
  const [contextPreview, setContextPreview] =
    useState<ContextBuildPreview | null>(null);
  const [permissionRules, setPermissionRules] = useState<
    AiPermissionRuleRecord[]
  >([]);
  const [authorizedRoots, setAuthorizedRoots] = useState<
    AiWorkspaceRootRecord[]
  >([]);
  const [connectionTest, setConnectionTest] =
    useState<AgentConnectionTestResult | null>(null);
  const [isTestingConnection, setIsTestingConnection] = useState(false);

  const activeConvRef = useRef(activeConversationId);
  activeConvRef.current = activeConversationId;
  const skipNextEffectLoadForRef = useRef<string | null>(null);
  const getEditorCtxRef = useRef(getActiveEditorContext);
  getEditorCtxRef.current = getActiveEditorContext;
  const onWorkspaceMutatedRef = useRef(onWorkspaceMutated);
  onWorkspaceMutatedRef.current = onWorkspaceMutated;

  useEffect(() => {
    setPendingApproval(null);
    setRunState(null);
    void setAgentActiveWorkspace(workspaceRoot).catch(() => {});
  }, [workspaceRoot]);

  const loadBundle = useCallback(async (convId: string) => {
    try {
      const bundle = await loadAgentConversationBundle(convId);
      if (!bundle) return;
      setMessages(bundle.messages);
      setTasks(bundle.tasks);
      setStepsByTask(bundle.stepsByTask);
      setToolCallsByTask(bundle.toolCallsByTask);
      setApprovalsByTask(bundle.approvalsByTask);
      setChangeJournal(bundle.changeJournal);
      setUsageSummary(bundle.usageSummary);
    } catch {
      // Ignore if deleted
    }
  }, []);

  const refreshMetadata = useCallback(async () => {
    const [keySt, cfg, convs, rules, roots] = await Promise.all([
      getAgentApiKeyStatus().catch(() => null),
      getAgentSettings().catch(() => null),
      listAgentConversations(workspaceRoot, searchQuery).catch(() => null),
      listAgentPermissionRules(workspaceRoot).catch(() => null),
      listAgentWorkspaceRoots(workspaceRoot).catch(() => null),
    ]);
    if (keySt) setApiKeyStatus(keySt);
    if (cfg) setSettings(cfg);
    if (Array.isArray(convs)) {
      setConversations(convs);
      if (
        activeConvRef.current &&
        !convs.some((c) => c.id === activeConvRef.current)
      ) {
        setActiveConversationId(convs[0]?.id ?? null);
      } else if (!activeConvRef.current && convs.length > 0) {
        setActiveConversationId(convs[0]!.id);
      }
    }
    if (Array.isArray(rules)) setPermissionRules(rules);
    if (Array.isArray(roots)) setAuthorizedRoots(roots);
  }, [searchQuery, workspaceRoot]);

  useEffect(() => {
    void refreshMetadata();
  }, [refreshMetadata]);

  useEffect(() => {
    if (!activeConversationId) {
      setMessages([]);
      setTasks([]);
      setStepsByTask({});
      setToolCallsByTask({});
      setApprovalsByTask({});
      setChangeJournal([]);
      setUsageSummary({
        totalRequests: 0,
        totalInputTokens: 0,
        totalOutputTokens: 0,
        totalCachedTokens: 0,
        totalThoughtTokens: 0,
      });
      return;
    }
    if (skipNextEffectLoadForRef.current === activeConversationId) {
      skipNextEffectLoadForRef.current = null;
      return;
    }
    void loadBundle(activeConversationId);
  }, [activeConversationId, loadBundle]);

  useEffect(() => {
    let active = true;
    previewAgentContext({
      workspaceRoot,
      attachments,
      activeFilePath,
      selectedText,
      diagnosticsSummary,
    })
      .then((p) => {
        if (active && p) setContextPreview(p);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [
    workspaceRoot,
    attachments,
    activeFilePath,
    selectedText,
    diagnosticsSummary,
  ]);

  // Subscribe to structured Rust agent events
  useEffect(() => {
    const unsubs: Array<() => void> = [];

    void onAgentRunState((ev) => {
      setRunState(ev);
      setPhaseTraceByTask((prev) => {
        const list = prev[ev.taskId] ?? [];
        const last = list[list.length - 1];
        if (
          last &&
          last.status === ev.status &&
          last.phaseLabel === ev.phaseLabel
        ) {
          return prev;
        }
        return {
          ...prev,
          [ev.taskId]: [
            ...list,
            {
              status: ev.status,
              phaseLabel: ev.phaseLabel,
              timestampMs: Date.now(),
            },
          ],
        };
      });
      if (
        ev.status === "completed" ||
        ev.status === "failed" ||
        ev.status === "cancelled"
      ) {
        setStreaming(null);
        setPendingApproval((prev) =>
          prev?.taskId === ev.taskId ? null : prev,
        );
        if (ev.conversationId === activeConvRef.current) {
          void loadBundle(ev.conversationId);
        }
        void refreshMetadata();
      }
    }).then((u) => unsubs.push(u));

    void onAgentStreamDelta((ev) => {
      if (ev.kind === "text_delta") {
        setStreaming((prev) =>
          prev && prev.messageId === ev.messageId
            ? { ...prev, text: prev.text + ev.delta }
            : {
                taskId: ev.taskId,
                messageId: ev.messageId,
                text: ev.delta,
                thinking: "",
              },
        );
      } else if (ev.kind === "thought_delta") {
        setStreaming((prev) =>
          prev && prev.messageId === ev.messageId
            ? { ...prev, thinking: prev.thinking + ev.delta }
            : {
                taskId: ev.taskId,
                messageId: ev.messageId,
                text: "",
                thinking: ev.delta,
              },
        );
      } else if (ev.kind === "message_done") {
        setStreaming(null);
        if (ev.conversationId === activeConvRef.current) {
          void loadBundle(ev.conversationId);
        }
      }
    }).then((u) => unsubs.push(u));

    void onAgentTaskPlan((ev) => {
      const mapped: AiTaskStepRecord[] = ev.steps.map((s, idx) => ({
        taskId: ev.taskId,
        stepIndex: idx,
        title: s.title,
        status: s.status,
        details: s.details,
      }));
      setStepsByTask((prev) => ({ ...prev, [ev.taskId]: mapped }));
      setTasks((prev) =>
        prev.map((t) =>
          t.id === ev.taskId ? { ...t, planTitle: ev.planTitle } : t,
        ),
      );
    }).then((u) => unsubs.push(u));

    void onAgentToolCall((rec) => {
      setToolCallsByTask((prev) => {
        const list = prev[rec.taskId] ?? [];
        const idx = list.findIndex((x) => x.id === rec.id);
        const next =
          idx >= 0
            ? list.map((x, i) => (i === idx ? rec : x))
            : [...list, rec];
        return { ...prev, [rec.taskId]: next };
      });
    }).then((u) => unsubs.push(u));

    void onAgentApprovalRequest((apr) => {
      setPendingApproval(apr);
    }).then((u) => unsubs.push(u));

    void onAgentTerminalOutput((ev) => {
      setTerminalEvents((prev) => {
        const next = [...prev, ev];
        return next.length > MAX_TERMINAL_LOG_LINES
          ? next.slice(next.length - MAX_TERMINAL_LOG_LINES)
          : next;
      });
    }).then((u) => unsubs.push(u));

    void onAgentJournalUpdated((ev) => {
      setChangeJournal((prev) => [ev.entry, ...prev]);
      if (!ev.entry.operation.startsWith("editor_")) {
        onWorkspaceMutatedRef.current?.();
      }
    }).then((u) => unsubs.push(u));

    void onAgentUsageUpdated((ev) => {
      if (ev.conversationId === activeConvRef.current) {
        setUsageSummary(ev.summary);
      }
    }).then((u) => unsubs.push(u));

    return () => {
      for (const u of unsubs) {
        try {
          u();
        } catch {
          // ignore
        }
      }
    };
  }, [loadBundle, refreshMetadata]);

  const isRunning =
    runState !== null &&
    !["completed", "failed", "cancelled"].includes(runState.status);

  const sendPrompt = useCallback(
    async (promptText: string, thinkingOverride?: ThinkingLevel) => {
      const trimmed = promptText.trim();
      if (!trimmed || isRunning) return;
      setTerminalEvents([]);

      const nowMs = Date.now();
      const nowSecs = Math.floor(nowMs / 1000);
      const optimisticConvId = activeConvRef.current ?? "__pending__";
      const optimisticMsgId = `optimistic-user-${nowMs}`;
      const optimisticTaskId = `optimistic-task-${nowMs}`;

      const optimisticUserMsg: AiMessageRecord = {
        id: optimisticMsgId,
        conversationId: optimisticConvId,
        role: "user",
        content: trimmed,
        thinkingSummary: null,
        interactionId: null,
        attachmentsJson: JSON.stringify(attachments),
        status: "pending",
        createdAt: nowSecs,
      };
      const optimisticTask: AiTaskRecord = {
        id: optimisticTaskId,
        conversationId: optimisticConvId,
        goal: trimmed,
        status: "planning",
        planTitle: null,
        errorMessage: null,
        toolCallCount: 0,
        startedAt: nowSecs,
        completedAt: null,
        updatedAt: nowSecs,
      };

      setMessages((prev) => [...prev, optimisticUserMsg]);
      setTasks((prev) => [optimisticTask, ...prev]);
      setRunState({
        conversationId: optimisticConvId,
        taskId: optimisticTaskId,
        status: "planning",
        phaseLabel: "Sending prompt...",
        errorMessage: null,
        toolCallCount: 0,
      });
      setPhaseTraceByTask((prev) => ({
        ...prev,
        [optimisticTaskId]: [
          {
            status: "planning",
            phaseLabel: "Sending prompt...",
            timestampMs: nowMs,
          },
        ],
      }));

      const liveEditorContext = getEditorCtxRef.current?.() ?? null;
      const effectivePath = liveEditorContext?.filePath ?? activeFilePath;
      const effectiveSelected = liveEditorContext?.hasSelection
        ? liveEditorContext.selectedText
        : selectedText;

      try {
        const [conv, task] = await sendAgentPrompt(
          {
            conversationId: activeConvRef.current,
            workspaceRoot,
            prompt: trimmed,
            model: settings.model,
            thinkingLevel: thinkingOverride ?? settings.thinkingLevel,
            attachments,
            activeFilePath: effectivePath,
            selectedText: effectiveSelected,
            activeNotebookCells: null,
            activeEditorContext: liveEditorContext,
          },
          diagnosticsSummary,
        );

        activeConvRef.current = conv.id;
        skipNextEffectLoadForRef.current = conv.id;
        setActiveConversationId(conv.id);

        setPhaseTraceByTask((prev) => {
          const optTrace = prev[optimisticTaskId] ?? [];
          const realTrace = prev[task.id] ?? [];
          const merged = [...optTrace];
          for (const entry of realTrace) {
            const last = merged[merged.length - 1];
            if (
              !last ||
              last.status !== entry.status ||
              last.phaseLabel !== entry.phaseLabel
            ) {
              merged.push(entry);
            }
          }
          const next = { ...prev, [task.id]: merged };
          delete next[optimisticTaskId];
          return next;
        });

        await loadBundle(conv.id);

        // Preserve prompt & active task even if test mock returns an empty bundle
        setMessages((prev) => {
          const cleaned = prev.filter((m) => m.id !== optimisticMsgId);
          const hasUserPrompt = cleaned.some(
            (m) => m.role === "user" && m.content === trimmed,
          );
          if (hasUserPrompt) return cleaned;
          return [
            ...cleaned,
            {
              ...optimisticUserMsg,
              conversationId: conv.id,
              status: "completed",
            },
          ];
        });
        setTasks((prev) => [
          task,
          ...prev.filter(
            (existing) =>
              existing.id !== task.id && existing.id !== optimisticTaskId,
          ),
        ]);
        setRunState((prev) =>
          prev && prev.taskId === task.id
            ? prev
            : {
                conversationId: conv.id,
                taskId: task.id,
                status: "planning",
                phaseLabel: "Preparing workspace context...",
                errorMessage: null,
                toolCallCount: 0,
              },
        );
        void refreshMetadata();
      } catch (err) {
        const msg =
          err instanceof Error ? err.message : "Agent request failed.";
        onNotify?.("error", msg);
        setTasks((prev) =>
          prev.map((t) =>
            t.id === optimisticTaskId
              ? { ...t, status: "failed", errorMessage: msg }
              : t,
          ),
        );
        setRunState({
          conversationId: optimisticConvId,
          taskId: optimisticTaskId,
          status: "failed",
          phaseLabel: "Failed",
          errorMessage: msg,
          toolCallCount: 0,
        });
        setPhaseTraceByTask((prev) => ({
          ...prev,
          [optimisticTaskId]: [
            ...(prev[optimisticTaskId] ?? []),
            { status: "failed", phaseLabel: msg, timestampMs: Date.now() },
          ],
        }));
      }
    },
    [
      activeFilePath,
      attachments,
      diagnosticsSummary,
      isRunning,
      loadBundle,
      onNotify,
      refreshMetadata,
      selectedText,
      settings.model,
      settings.thinkingLevel,
      workspaceRoot,
    ],
  );

  const regenerateLastPrompt = useCallback(async () => {
    const lastUser = [...messages].reverse().find((m) => m.role === "user");
    if (lastUser) {
      await sendPrompt(lastUser.content);
    }
  }, [messages, sendPrompt]);

  const stopGeneration = useCallback(async () => {
    if (!runState) return;
    await cancelAgentTask(runState.taskId);
  }, [runState]);

  const decideApproval = useCallback(
    async (approvalId: string, decision: ApprovalDecision) => {
      setPendingApproval(null);
      try {
        await resolveAgentApproval(approvalId, decision);
        void refreshMetadata();
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed sending approval decision.",
        );
      }
    },
    [onNotify, refreshMetadata],
  );

  const startNewConversation = useCallback(async () => {
    try {
      const created = await createAgentConversation({
        workspaceRoot,
        model: settings.model,
        thinkingLevel: settings.thinkingLevel,
      });
      setActiveConversationId(created.id);
      setMessages([]);
      setTasks([]);
      setTerminalEvents([]);
      await refreshMetadata();
    } catch (err) {
      onNotify?.(
        "error",
        err instanceof Error ? err.message : "Failed creating conversation.",
      );
    }
  }, [onNotify, refreshMetadata, settings.model, settings.thinkingLevel, workspaceRoot]);

  const renameActiveConversation = useCallback(
    async (conversationId: string, nextTitle: string) => {
      try {
        await renameAgentConversation(conversationId, nextTitle);
        await refreshMetadata();
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed renaming conversation.",
        );
      }
    },
    [onNotify, refreshMetadata],
  );

  const removeConversation = useCallback(
    async (conversationId: string) => {
      try {
        await deleteAgentConversation(conversationId);
        if (activeConvRef.current === conversationId) {
          setActiveConversationId(null);
        }
        await refreshMetadata();
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed deleting conversation.",
        );
      }
    },
    [onNotify, refreshMetadata],
  );

  const revertJournalChange = useCallback(
    async (entryId: string) => {
      try {
        await revertAgentJournalEntry(entryId);
        if (activeConvRef.current) {
          await loadBundle(activeConvRef.current);
        }
        onWorkspaceMutatedRef.current?.();
        onNotify?.("info", "Reverted agent file modification cleanly.");
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed reverting agent edit.",
        );
      }
    },
    [loadBundle, onNotify],
  );

  const saveApiKey = useCallback(
    async (key: string) => {
      try {
        const status = await saveAgentApiKey(key);
        setApiKeyStatus(status);
        setConnectionTest(null);
        onNotify?.(
          "info",
          status.storedInOsKeyring
            ? "SUTRA AI API key saved securely in OS Credential Store."
            : "SUTRA AI API key saved in session memory (OS keyring unavailable).",
        );
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed saving AI API key.",
        );
      }
    },
    [onNotify],
  );

  const removeApiKey = useCallback(async () => {
    const status = await deleteAgentApiKey();
    setApiKeyStatus(status);
    setConnectionTest(null);
  }, []);

  const runConnectionTest = useCallback(async () => {
    setIsTestingConnection(true);
    try {
      const res = await testAgentConnection(settings.model);
      setConnectionTest(res);
    } catch (err) {
      const msg =
        err instanceof Error ? err.message : "Connection test failed.";
      setConnectionTest({
        ok: false,
        status: "network_error",
        model: settings.model,
        latencyMs: 0,
        interactionId: null,
        message: msg,
      });
    } finally {
      setIsTestingConnection(false);
    }
  }, [settings.model]);

  const updateSettings = useCallback(
    async (next: AgentSettings) => {
      if (next.model !== settings.model) {
        setConnectionTest(null);
      }
      setSettings(next);
      try {
        await saveAgentSettings(next);
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed saving settings.",
        );
      }
    },
    [onNotify, settings.model],
  );

  const addAttachment = useCallback((att: ContextAttachment) => {
    setAttachments((prev) => {
      if (att.path && prev.some((x) => x.path === att.path && x.kind === att.kind)) {
        return prev;
      }
      return [...prev, att];
    });
  }, []);

  const removeAttachment = useCallback((idx: number) => {
    setAttachments((prev) => prev.filter((_, i) => i !== idx));
  }, []);

  const addExtraRoot = useCallback(
    async (rootPath: string, canRead: boolean, canWrite: boolean) => {
      try {
        await addAgentWorkspaceRoot({
          workspaceRoot,
          rootPath,
          canRead,
          canWrite,
        });
        await refreshMetadata();
      } catch (err) {
        onNotify?.(
          "error",
          err instanceof Error ? err.message : "Failed adding authorized root.",
        );
      }
    },
    [onNotify, refreshMetadata, workspaceRoot],
  );

  const deleteExtraRoot = useCallback(
    async (rootId: string) => {
      await removeAgentWorkspaceRoot(rootId);
      await refreshMetadata();
    },
    [refreshMetadata],
  );

  const revokeRule = useCallback(
    async (ruleId: string) => {
      await revokeAgentPermissionRule(ruleId);
      await refreshMetadata();
    },
    [refreshMetadata],
  );

  return {
    apiKeyStatus,
    settings,
    conversations,
    searchQuery,
    setSearchQuery,
    activeConversationId,
    setActiveConversationId,
    messages,
    tasks,
    stepsByTask,
    toolCallsByTask,
    approvalsByTask,
    changeJournal,
    usageSummary,
    runState,
    phaseTraceByTask,
    streaming,
    pendingApproval,
    terminalEvents,
    attachments,
    contextPreview,
    permissionRules,
    authorizedRoots,
    connectionTest,
    isTestingConnection,
    isRunning,
    sendPrompt,
    regenerateLastPrompt,
    stopGeneration,
    decideApproval,
    startNewConversation,
    renameActiveConversation,
    removeConversation,
    revertJournalChange,
    saveApiKey,
    removeApiKey,
    runConnectionTest,
    updateSettings,
    addAttachment,
    removeAttachment,
    addExtraRoot,
    deleteExtraRoot,
    revokeRule,
  };
}

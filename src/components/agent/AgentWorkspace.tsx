import {
  Activity,
  Bot,
  Maximize2,
  MessageSquare,
  Minimize2,
  Settings,
  ShieldAlert,
  X,
} from "lucide-react";
import { useState } from "react";
import { AgentActivityView } from "@/components/agent/AgentActivityView";
import { AgentApprovalPanel } from "@/components/agent/AgentApprovalPanel";
import { AgentConversationView } from "@/components/agent/AgentConversationView";
import { AgentSettingsPanel } from "@/components/agent/AgentSettingsPanel";
import type { useAgentWorkspace } from "@/features/agent/useAgentWorkspace";
import { formatAgentEngineLabel } from "@/services/agent/agentTypes";
import type { SutraTheme } from "@/services/settings/themeService";

type AgentWorkspaceHook = ReturnType<typeof useAgentWorkspace>;

interface AgentWorkspaceProps {
  agent: AgentWorkspaceHook;
  workspaceRoot: string | null;
  activeFilePath: string | null;
  selectedText: string | null;
  theme: SutraTheme;
  expanded: boolean;
  onToggleExpanded: () => void;
  onClose: () => void;
  onOpenFile?: (filePath: string) => void;
  onUndoEditor?: () => void;
}

export function AgentWorkspace({
  agent,
  workspaceRoot,
  activeFilePath,
  selectedText,
  theme,
  expanded,
  onToggleExpanded,
  onClose,
  onOpenFile,
  onUndoEditor,
}: AgentWorkspaceProps) {
  const [activeTab, setActiveTab] = useState<
    "conversation" | "activity" | "approvals" | "settings"
  >("conversation");

  const activeTask =
    (agent.runState
      ? agent.tasks.find((t) => t.id === agent.runState?.taskId)
      : null) ??
    agent.tasks[0] ??
    null;
  const approvalsHistory = activeTask
    ? (agent.approvalsByTask[activeTask.id] ?? [])
    : [];

  // Switch automatically to Approvals tab cleanly in compact mode when an approval arrives
  const pendingCount = agent.pendingApproval ? 1 : 0;

  return (
    <section
      className={`sutra-agent-workspace ${
        expanded ? "is-expanded" : "is-docked"
      }`}
      data-testid="sutra-agent-workspace"
      aria-label="SUTRA AI Agent Workspace"
    >
      <header className="sutra-agent-header">
        <div className="sutra-agent-header-left">
          <Bot size={15} strokeWidth={1.85} />
          <span className="sutra-agent-header-title">SUTRA Agent</span>
          <span
            className="sutra-remote-ro-tag"
            data-testid="sutra-agent-header-model"
            title="Active SUTRA AI Engine"
          >
            {formatAgentEngineLabel(agent.settings.model)}
          </span>
          {agent.runState ? (
            <span
              className={`sutra-agent-status-badge is-${agent.runState.status}`}
            >
              {agent.runState.phaseLabel}
            </span>
          ) : null}
        </div>

        <div className="sutra-agent-header-actions">
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() =>
              setActiveTab((prev) =>
                prev === "settings" ? "conversation" : "settings",
              )
            }
            aria-label="Toggle Agent Settings"
            title="Agent Settings"
          >
            <Settings size={13} strokeWidth={1.8} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onToggleExpanded}
            aria-label={
              expanded ? "Collapse Agent Workspace" : "Expand Agent Workspace"
            }
            title={expanded ? "Dock Side-by-Side" : "Expand Agent Workspace"}
          >
            {expanded ? (
              <Minimize2 size={13} strokeWidth={1.8} />
            ) : (
              <Maximize2 size={13} strokeWidth={1.8} />
            )}
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            aria-label="Close SUTRA Agent"
          >
            <X size={13} strokeWidth={1.8} />
          </button>
        </div>
      </header>

      {activeTab === "settings" ? (
        <AgentSettingsPanel
          workspaceRoot={workspaceRoot}
          apiKeyStatus={agent.apiKeyStatus}
          settings={agent.settings}
          connectionTest={agent.connectionTest}
          isTestingConnection={agent.isTestingConnection}
          permissionRules={agent.permissionRules}
          authorizedRoots={agent.authorizedRoots}
          usageSummary={agent.usageSummary}
          onSaveApiKey={agent.saveApiKey}
          onDeleteApiKey={agent.removeApiKey}
          onTestConnection={agent.runConnectionTest}
          onUpdateSettings={agent.updateSettings}
          onAddRoot={agent.addExtraRoot}
          onRemoveRoot={agent.deleteExtraRoot}
          onRevokeRule={agent.revokeRule}
        />
      ) : expanded ? (
        <div className="sutra-agent-three-col">
          <div className="sutra-agent-col-conv">
            <AgentConversationView
              workspaceRoot={workspaceRoot}
              activeFilePath={activeFilePath}
              selectedText={selectedText}
              apiKeyStatus={agent.apiKeyStatus}
              settings={agent.settings}
              conversations={agent.conversations}
              searchQuery={agent.searchQuery}
              onChangeSearchQuery={agent.setSearchQuery}
              activeConversationId={agent.activeConversationId}
              messages={agent.messages}
              tasks={agent.tasks}
              stepsByTask={agent.stepsByTask}
              toolCallsByTask={agent.toolCallsByTask}
              phaseTraceByTask={agent.phaseTraceByTask}
              terminalEvents={agent.terminalEvents}
              pendingApproval={agent.pendingApproval}
              compactTraceSummary={true}
              streaming={agent.streaming}
              runState={agent.runState}
              isRunning={agent.isRunning}
              attachments={agent.attachments}
              contextPreview={agent.contextPreview}
              onSelectConversation={agent.setActiveConversationId}
              onNewConversation={() => {
                void agent.startNewConversation();
              }}
              onRenameConversation={(id, title) => {
                void agent.renameActiveConversation(id, title);
              }}
              onDeleteConversation={(id) => {
                void agent.removeConversation(id);
              }}
              onSendPrompt={(prompt, th) => {
                void agent.sendPrompt(prompt, th);
              }}
              onRegenerate={() => {
                void agent.regenerateLastPrompt();
              }}
              onStop={() => {
                void agent.stopGeneration();
              }}
              onAddAttachment={agent.addAttachment}
              onRemoveAttachment={agent.removeAttachment}
              onOpenSettings={() => setActiveTab("settings")}
              onOpenFile={onOpenFile}
              onOpenApprovals={() => setActiveTab("approvals")}
            />
          </div>

          <div className="sutra-agent-col-side">
            <AgentActivityView
              workspaceRoot={workspaceRoot}
              runState={agent.runState}
              tasks={agent.tasks}
              stepsByTask={agent.stepsByTask}
              toolCallsByTask={agent.toolCallsByTask}
              terminalEvents={agent.terminalEvents}
              changeJournal={agent.changeJournal}
              onOpenFile={onOpenFile}
              onRevertJournal={(eid) => {
                void agent.revertJournalChange(eid);
              }}
              onUndoEditor={onUndoEditor}
            />
          </div>

          <div className="sutra-agent-col-side">
            <AgentApprovalPanel
              theme={theme}
              workspaceRoot={workspaceRoot}
              pendingApproval={agent.pendingApproval}
              approvalsHistory={approvalsHistory}
              changeJournal={agent.changeJournal}
              onDecide={(id, dec) => {
                void agent.decideApproval(id, dec);
              }}
              onRevertJournal={(eid) => {
                void agent.revertJournalChange(eid);
              }}
              onOpenFile={onOpenFile}
              onUndoEditor={onUndoEditor}
            />
          </div>
        </div>
      ) : (
        <div className="sutra-agent-compact-shell">
          <div className="sutra-agent-subtabs" role="tablist">
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "conversation"}
              className={`sutra-explorer-tab ${
                activeTab === "conversation" ? "is-active" : ""
              }`}
              onClick={() => setActiveTab("conversation")}
            >
              <MessageSquare size={12} strokeWidth={1.8} />
              <span>Chat</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "activity"}
              className={`sutra-explorer-tab ${
                activeTab === "activity" ? "is-active" : ""
              }`}
              onClick={() => setActiveTab("activity")}
            >
              <Activity size={12} strokeWidth={1.8} />
              <span>Activity</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={activeTab === "approvals"}
              className={`sutra-explorer-tab ${
                activeTab === "approvals" ? "is-active" : ""
              }`}
              onClick={() => setActiveTab("approvals")}
            >
              <ShieldAlert size={12} strokeWidth={1.8} />
              <span>
                Approvals{pendingCount > 0 ? ` (${pendingCount})` : ""}
              </span>
            </button>
          </div>

          {agent.pendingApproval && activeTab !== "approvals" ? (
            <button
              type="button"
              className="sutra-agent-approval-alert-strip"
              onClick={() => setActiveTab("approvals")}
            >
              <ShieldAlert size={13} strokeWidth={1.9} />
              <span>
                Action awaiting approval: {agent.pendingApproval.operationKind}
              </span>
              <span className="sutra-agent-review-link">Review →</span>
            </button>
          ) : null}

          {activeTab === "conversation" ? (
            <AgentConversationView
              workspaceRoot={workspaceRoot}
              activeFilePath={activeFilePath}
              selectedText={selectedText}
              apiKeyStatus={agent.apiKeyStatus}
              settings={agent.settings}
              conversations={agent.conversations}
              searchQuery={agent.searchQuery}
              onChangeSearchQuery={agent.setSearchQuery}
              activeConversationId={agent.activeConversationId}
              messages={agent.messages}
              tasks={agent.tasks}
              stepsByTask={agent.stepsByTask}
              toolCallsByTask={agent.toolCallsByTask}
              phaseTraceByTask={agent.phaseTraceByTask}
              terminalEvents={agent.terminalEvents}
              pendingApproval={agent.pendingApproval}
              compactTraceSummary={false}
              streaming={agent.streaming}
              runState={agent.runState}
              isRunning={agent.isRunning}
              attachments={agent.attachments}
              contextPreview={agent.contextPreview}
              onSelectConversation={agent.setActiveConversationId}
              onNewConversation={() => {
                void agent.startNewConversation();
              }}
              onRenameConversation={(id, title) => {
                void agent.renameActiveConversation(id, title);
              }}
              onDeleteConversation={(id) => {
                void agent.removeConversation(id);
              }}
              onSendPrompt={(prompt, th) => {
                void agent.sendPrompt(prompt, th);
              }}
              onRegenerate={() => {
                void agent.regenerateLastPrompt();
              }}
              onStop={() => {
                void agent.stopGeneration();
              }}
              onAddAttachment={agent.addAttachment}
              onRemoveAttachment={agent.removeAttachment}
              onOpenSettings={() => setActiveTab("settings")}
              onOpenFile={onOpenFile}
              onOpenApprovals={() => setActiveTab("approvals")}
              onOpenActivity={() => setActiveTab("activity")}
            />
          ) : activeTab === "activity" ? (
            <AgentActivityView
              workspaceRoot={workspaceRoot}
              runState={agent.runState}
              tasks={agent.tasks}
              stepsByTask={agent.stepsByTask}
              toolCallsByTask={agent.toolCallsByTask}
              terminalEvents={agent.terminalEvents}
              changeJournal={agent.changeJournal}
              onOpenFile={onOpenFile}
              onRevertJournal={(eid) => {
                void agent.revertJournalChange(eid);
              }}
              onUndoEditor={onUndoEditor}
            />
          ) : (
            <AgentApprovalPanel
              theme={theme}
              workspaceRoot={workspaceRoot}
              pendingApproval={agent.pendingApproval}
              approvalsHistory={approvalsHistory}
              changeJournal={agent.changeJournal}
              onDecide={(id, dec) => {
                void agent.decideApproval(id, dec);
              }}
              onRevertJournal={(eid) => {
                void agent.revertJournalChange(eid);
              }}
              onOpenFile={onOpenFile}
              onUndoEditor={onUndoEditor}
            />
          )}
        </div>
      )}
    </section>
  );
}

import { Blocks, Bot, Bug, Files, GitBranch, Search, Settings } from "lucide-react";
import type { ActivityPanel } from "@/services/workspace/workspaceTypes";

interface ActivityBarProps {
  activePanel: ActivityPanel;
  sidebarVisible: boolean;
  gitChangeCount?: number;
  gitConflictedCount?: number;
  debugActive?: boolean;
  debugBreakpointCount?: number;
  agentOpen?: boolean;
  agentPendingApprovalCount?: number;
  onSelectPanel: (panel: ActivityPanel) => void;
  onToggleAgent?: () => void;
}

const ACTIVITY_ITEMS: Array<{
  id: ActivityPanel;
  label: string;
  Icon: typeof Files;
  implemented: boolean;
}> = [
  { id: "explorer", label: "Explorer", Icon: Files, implemented: true },
  {
    id: "search",
    label: "Workspace Search — Ctrl+Shift+F",
    Icon: Search,
    implemented: true,
  },
  {
    id: "git",
    label: "Source Control",
    Icon: GitBranch,
    implemented: true,
  },
  {
    id: "debug",
    label: "Run & Debug — Ctrl+Shift+D",
    Icon: Bug,
    implemented: true,
  },
  {
    id: "agent",
    label: "SUTRA Agent — Ctrl+Shift+A",
    Icon: Bot,
    implemented: true,
  },
  {
    id: "extensions",
    label: "Extensions",
    Icon: Blocks,
    implemented: true,
  },
  { id: "settings", label: "Settings", Icon: Settings, implemented: true },
];

export function ActivityBar({
  activePanel,
  sidebarVisible,
  gitChangeCount = 0,
  gitConflictedCount = 0,
  debugActive = false,
  debugBreakpointCount = 0,
  agentOpen = false,
  agentPendingApprovalCount = 0,
  onSelectPanel,
  onToggleAgent,
}: ActivityBarProps) {
  const topItems = ACTIVITY_ITEMS.slice(0, 6);
  const bottomItems = ACTIVITY_ITEMS.slice(6);

  const renderItem = (item: (typeof ACTIVITY_ITEMS)[number]) => {
    const isActive =
      item.id === "agent"
        ? agentOpen
        : sidebarVisible && activePanel === item.id;
    const { Icon } = item;
    const showGitBadge = item.id === "git" && gitChangeCount > 0;
    const showDebugBadge =
      item.id === "debug" && (debugActive || debugBreakpointCount > 0);
    const showAgentBadge =
      item.id === "agent" && agentPendingApprovalCount > 0;

    return (
      <button
        key={item.id}
        type="button"
        className={`sutra-activity-btn ${isActive ? "is-active" : ""} ${
          !item.implemented ? "is-planned" : ""
        }`}
        onClick={() => {
          if (item.id === "agent" && onToggleAgent) {
            onToggleAgent();
          } else {
            onSelectPanel(item.id);
          }
        }}
        title={item.label}
        aria-label={item.label}
        aria-pressed={isActive}
      >
        <Icon size={18} strokeWidth={1.75} />
        {showGitBadge ? (
          <span
            className={`sutra-activity-badge ${
              gitConflictedCount > 0 ? "is-conflict" : ""
            }`}
          >
            {gitChangeCount > 99 ? "99+" : gitChangeCount}
          </span>
        ) : null}
        {showDebugBadge ? (
          <span
            className={`sutra-activity-badge ${
              debugActive ? "is-conflict" : ""
            }`}
          >
            {debugActive ? "●" : debugBreakpointCount > 9 ? "9+" : debugBreakpointCount}
          </span>
        ) : null}
        {showAgentBadge ? (
          <span className="sutra-activity-badge is-conflict">
            {agentPendingApprovalCount > 9 ? "9+" : agentPendingApprovalCount}
          </span>
        ) : null}
      </button>
    );
  };

  return (
    <nav className="sutra-activity-bar" aria-label="Activity Bar">
      <div className="sutra-activity-group">{topItems.map(renderItem)}</div>
      <div className="sutra-activity-group">{bottomItems.map(renderItem)}</div>
    </nav>
  );
}

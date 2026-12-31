import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  Download,
  FileDiff,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  History,
  Minus,
  Plus,
  RefreshCw,
  RotateCcw,
  Trash2,
  Upload,
} from "lucide-react";
import { useState } from "react";
import type {
  GitBranchList,
  GitCommitSummary,
  GitDiffScope,
  GitFileChange,
  GitRepositoryStatus,
  GitSwitchBranchResult,
} from "@/services/git/gitTypes";
import type { WorkspaceInfo } from "@/services/workspace/workspaceTypes";

interface SourceControlSidebarProps {
  workspace: WorkspaceInfo | null;
  status: GitRepositoryStatus | null;
  branches: GitBranchList | null;
  recentCommits?: GitCommitSummary[];
  isHistoryOpen?: boolean;
  isLoading: boolean;
  commitMessage: string;
  isCommitting: boolean;
  onChangeCommitMessage: (next: string) => void;
  onCommit: (pushAfter: boolean) => Promise<boolean>;
  onRefresh: () => void;
  onInitRepository: () => void;
  onStageFile: (path: string) => void;
  onUnstageFile: (path: string) => void;
  onStageAll: () => void;
  onUnstageAll: () => void;
  onDiscardFile: (path: string, isUntracked: boolean) => void;
  onOpenDiff: (path: string, scope: GitDiffScope) => void;
  onOpenConflict: (path: string) => void;
  onOpenHistory: (
    filterFilePath?: string | null,
    preferredCommitHash?: string | null,
  ) => void;
  onCreateBranch: (name: string, checkout: boolean) => Promise<boolean>;
  onSwitchBranch: (
    name: string,
    confirmDirty: boolean,
  ) => Promise<GitSwitchBranchResult | null>;
  onDeleteBranch: (name: string, force: boolean) => void;
  onMergeBranch: (name: string) => void;
  onAbortMerge: () => void;
  onFetch: () => void;
  onPull: () => void;
  onPush: () => void;
  onClone: (url: string, parentDir: string, folderName?: string) => void;
}

export function SourceControlSidebar({
  workspace,
  status,
  branches,
  recentCommits = [],
  isHistoryOpen = false,
  isLoading,
  commitMessage,
  isCommitting,
  onChangeCommitMessage,
  onCommit,
  onRefresh,
  onInitRepository,
  onStageFile,
  onUnstageFile,
  onStageAll,
  onUnstageAll,
  onDiscardFile,
  onOpenDiff,
  onOpenConflict,
  onOpenHistory,
  onCreateBranch,
  onSwitchBranch,
  onDeleteBranch,
  onMergeBranch,
  onAbortMerge,
  onFetch,
  onPull,
  onPush,
  onClone,
}: SourceControlSidebarProps) {
  const [branchPanelOpen, setBranchPanelOpen] = useState(false);
  const [newBranchName, setNewBranchName] = useState("");
  const [cloneOpen, setCloneOpen] = useState(false);
  const [cloneUrl, setCloneUrl] = useState("");
  const [cloneFolder, setCloneFolder] = useState("");
  const [pendingDiscard, setPendingDiscard] = useState<GitFileChange | null>(
    null,
  );
  const [pendingSwitchConfirm, setPendingSwitchConfirm] = useState<{
    branch: string;
    message: string;
  } | null>(null);
  const [commitValidation, setCommitValidation] = useState<string | null>(null);

  if (!workspace) {
    return (
      <div className="sutra-sidebar-empty">
        <p>Open a workspace folder to use Source Control.</p>
      </div>
    );
  }

  if (status && !status.git.available) {
    return (
      <div className="sutra-sidebar-empty">
        <p>Git executable not found on this machine.</p>
        <p className="sutra-sidebar-hint">
          Install Git and ensure it is on PATH to enable Source Control.
        </p>
      </div>
    );
  }

  if (!status || !status.isRepository) {
    return (
      <div className="sutra-sc-uninit">
        <p className="sutra-sc-uninit-text">
          The workspace <strong>{workspace.name}</strong> is not a Git
          repository.
        </p>
        <button
          type="button"
          className="sutra-btn sutra-btn--primary"
          onClick={onInitRepository}
        >
          <GitBranch size={14} strokeWidth={1.75} />
          <span>Initialize Git Repository</span>
        </button>

        <button
          type="button"
          className="sutra-btn sutra-btn--ghost"
          onClick={() => setCloneOpen((prev) => !prev)}
        >
          Clone Repository into Workspace
        </button>

        {cloneOpen ? (
          <div className="sutra-sc-clone-box">
            <input
              type="text"
              className="sutra-sc-input"
              placeholder="Repository URL (https:// or git@...)"
              value={cloneUrl}
              onChange={(e) => setCloneUrl(e.target.value)}
            />
            <input
              type="text"
              className="sutra-sc-input"
              placeholder="Optional folder name"
              value={cloneFolder}
              onChange={(e) => setCloneFolder(e.target.value)}
            />
            <button
              type="button"
              className="sutra-btn sutra-btn--primary"
              disabled={!cloneUrl.trim()}
              onClick={() => {
                onClone(cloneUrl.trim(), workspace.rootPath, cloneFolder.trim() || undefined);
                setCloneOpen(false);
                setCloneUrl("");
                setCloneFolder("");
              }}
            >
              Clone
            </button>
          </div>
        ) : null}
      </div>
    );
  }

  const conflicted = status.changes.filter((c) => c.conflicted);
  const staged = status.changes.filter((c) => c.staged && !c.conflicted);
  const unstaged = status.changes.filter((c) => c.unstaged && !c.conflicted);
  const untracked = status.changes.filter((c) => c.untracked && !c.conflicted);

  const handleCommitClick = async (pushAfter: boolean) => {
    if (!commitMessage.trim()) {
      setCommitValidation("Enter a commit message before committing.");
      return;
    }
    if (staged.length === 0 && !status.isMerging) {
      setCommitValidation("Stage at least one change before committing.");
      return;
    }
    setCommitValidation(null);
    await onCommit(pushAfter);
  };

  const handleBranchSwitch = async (branchName: string) => {
    const res = await onSwitchBranch(branchName, false);
    if (res?.requiresConfirmation) {
      setPendingSwitchConfirm({ branch: branchName, message: res.message });
    } else if (res?.switched) {
      setBranchPanelOpen(false);
    }
  };

  const localBranches = (branches?.branches ?? []).filter((b) => !b.isRemote);

  return (
    <div className="sutra-sc-container">
      <div className="sutra-sc-branch-bar">
        <button
          type="button"
          className="sutra-sc-branch-btn"
          onClick={() => setBranchPanelOpen((prev) => !prev)}
          title={`Current branch: ${status.currentBranch ?? "HEAD"} (${status.repoState})`}
        >
          <GitBranch size={13} strokeWidth={1.75} />
          <span className="sutra-sc-branch-name">
            {status.currentBranch ?? "HEAD"}
          </span>
          {status.ahead > 0 || status.behind > 0 ? (
            <span className="sutra-sc-ab">
              {status.ahead > 0 ? (
                <span>
                  <ArrowUp size={10} />
                  {status.ahead}
                </span>
              ) : null}
              {status.behind > 0 ? (
                <span>
                  <ArrowDown size={10} />
                  {status.behind}
                </span>
              ) : null}
            </span>
          ) : null}
        </button>

        <div className="sutra-sc-toolbar-icons">
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onFetch}
            title="Fetch"
            aria-label="Git Fetch"
          >
            <RefreshCw size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onPull}
            title="Pull"
            aria-label="Git Pull"
          >
            <Download size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onPush}
            title="Push"
            aria-label="Git Push"
          >
            <Upload size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={() => onOpenHistory(null)}
            title="Git History Graph"
            aria-label="Open Git History"
          >
            <History size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onRefresh}
            title="Refresh Git Status"
            aria-label="Refresh Git Status"
          >
            <RotateCcw
              size={13}
              strokeWidth={1.75}
              className={isLoading ? "is-spinning" : ""}
            />
          </button>
        </div>
      </div>

      <div className="sutra-sc-nav-bar">
        <button
          type="button"
          className={`sutra-sc-nav-btn ${isHistoryOpen ? "is-active" : ""}`}
          onClick={() => onOpenHistory(null)}
          title="Open Visual Git History Graph"
        >
          <History size={13} strokeWidth={1.75} />
          <span>History Graph</span>
        </button>
        <button
          type="button"
          className={`sutra-sc-nav-btn ${branchPanelOpen ? "is-active" : ""}`}
          onClick={() => setBranchPanelOpen((prev) => !prev)}
          title="Manage Branches"
        >
          <GitBranch size={13} strokeWidth={1.75} />
          <span>Branches ({localBranches.length})</span>
        </button>
      </div>

      {branchPanelOpen ? (
        <div className="sutra-sc-branch-drawer" aria-label="Branch Manager">
          <div className="sutra-sc-branch-create">
            <input
              type="text"
              className="sutra-sc-input"
              placeholder="New branch name..."
              value={newBranchName}
              onChange={(e) => setNewBranchName(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && newBranchName.trim()) {
                  void onCreateBranch(newBranchName.trim(), true).then((ok) => {
                    if (ok) setNewBranchName("");
                  });
                }
              }}
            />
            <button
              type="button"
              className="sutra-btn sutra-btn--primary sutra-btn--xs"
              disabled={!newBranchName.trim()}
              onClick={() => {
                void onCreateBranch(newBranchName.trim(), true).then((ok) => {
                  if (ok) setNewBranchName("");
                });
              }}
            >
              Create
            </button>
          </div>

          <div className="sutra-sc-branch-list">
            {localBranches.map((branch) => (
              <div
                key={branch.name}
                className={`sutra-sc-branch-item ${
                  branch.isCurrent ? "is-current" : ""
                }`}
              >
                <button
                  type="button"
                  className="sutra-sc-branch-switch"
                  disabled={branch.isCurrent}
                  onClick={() => {
                    void handleBranchSwitch(branch.name);
                  }}
                  title={
                    branch.isCurrent
                      ? "Current branch"
                      : `Switch to ${branch.name}`
                  }
                >
                  <span>{branch.name}</span>
                  {branch.isCurrent ? (
                    <span className="sutra-sc-current-tag">current</span>
                  ) : null}
                </button>
                {!branch.isCurrent ? (
                  <div className="sutra-sc-branch-ops">
                    <button
                      type="button"
                      className="sutra-icon-btn sutra-icon-btn--compact"
                      onClick={() => onMergeBranch(branch.name)}
                      title={`Merge ${branch.name} into current`}
                      aria-label={`Merge ${branch.name}`}
                    >
                      <GitMerge size={12} strokeWidth={1.75} />
                    </button>
                    <button
                      type="button"
                      className="sutra-icon-btn sutra-icon-btn--compact"
                      onClick={() => onDeleteBranch(branch.name, false)}
                      title={`Delete ${branch.name}`}
                      aria-label={`Delete ${branch.name}`}
                    >
                      <Trash2 size={12} strokeWidth={1.75} />
                    </button>
                  </div>
                ) : null}
              </div>
            ))}
          </div>
        </div>
      ) : null}

      {status.isMerging ? (
        <div className="sutra-sc-merge-banner">
          <div className="sutra-sc-merge-state">
            <GitMerge size={13} strokeWidth={1.75} />
            <span>Merge in progress ({conflicted.length} conflicted)</span>
          </div>
          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--xs"
            onClick={onAbortMerge}
          >
            Abort Merge
          </button>
        </div>
      ) : null}

      <div className="sutra-sc-composer">
        <textarea
          className="sutra-sc-commit-input"
          rows={3}
          placeholder="Commit message (uses native Git hooks)"
          aria-label="Commit message"
          value={commitMessage}
          onChange={(e) => {
            setCommitValidation(null);
            onChangeCommitMessage(e.target.value);
          }}
        />
        {commitValidation ? (
          <div className="sutra-sc-validation" role="alert">
            {commitValidation}
          </div>
        ) : null}
        <div className="sutra-sc-commit-actions">
          <button
            type="button"
            className="sutra-btn sutra-btn--primary sutra-sc-commit-btn"
            disabled={isCommitting}
            onClick={() => {
              void handleCommitClick(false);
            }}
          >
            <GitCommitHorizontal size={13} strokeWidth={1.75} />
            <span>Commit ({staged.length})</span>
          </button>
          <button
            type="button"
            className="sutra-btn sutra-btn--ghost sutra-btn--xs"
            disabled={isCommitting}
            onClick={() => {
              void handleCommitClick(true);
            }}
            title="Commit staged changes and push to remote"
          >
            Commit & Push
          </button>
        </div>
      </div>

      <div className="sutra-sc-changes-scroll">
        {conflicted.length > 0 ? (
          <div className="sutra-sc-group">
            <div className="sutra-sc-group-header is-conflict">
              <span>Merge Conflicts ({conflicted.length})</span>
            </div>
            {conflicted.map((item) => (
              <div key={`conf-${item.path}`} className="sutra-sc-file-row">
                <button
                  type="button"
                  className="sutra-sc-file-main"
                  onClick={() => onOpenConflict(item.path)}
                  title="Open Visual Merge Conflict Editor"
                >
                  <AlertTriangle size={13} strokeWidth={1.75} />
                  <span className="sutra-sc-file-name">{item.path}</span>
                  <span className="sutra-sc-badge is-conflict">!</span>
                </button>
              </div>
            ))}
          </div>
        ) : null}

        <div className="sutra-sc-group">
          <div className="sutra-sc-group-header">
            <span>Staged Changes ({staged.length})</span>
            {staged.length > 0 ? (
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={onUnstageAll}
                title="Unstage All"
                aria-label="Unstage All"
              >
                <Minus size={12} strokeWidth={1.75} />
              </button>
            ) : null}
          </div>
          {staged.map((item) => (
            <div key={`staged-${item.path}`} className="sutra-sc-file-row">
              <button
                type="button"
                className="sutra-sc-file-main"
                onClick={() => onOpenDiff(item.path, "staged")}
                title={`${item.path} (Index vs HEAD)`}
              >
                <span className="sutra-sc-file-name">{item.path}</span>
                <span className="sutra-sc-badge is-staged">
                  {item.indexStatus ?? "M"}
                </span>
              </button>
              <div className="sutra-sc-file-actions">
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => onOpenHistory(item.path)}
                  title="File History"
                  aria-label={`Staged History ${item.path}`}
                >
                  <History size={12} strokeWidth={1.75} />
                </button>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => onOpenDiff(item.path, "staged")}
                  title="View Staged Diff"
                  aria-label={`Diff ${item.path}`}
                >
                  <FileDiff size={12} strokeWidth={1.75} />
                </button>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => onUnstageFile(item.path)}
                  title="Unstage File"
                  aria-label={`Unstage ${item.path}`}
                >
                  <Minus size={12} strokeWidth={1.75} />
                </button>
              </div>
            </div>
          ))}
        </div>

        <div className="sutra-sc-group">
          <div className="sutra-sc-group-header">
            <span>Changes ({unstaged.length + untracked.length})</span>
            {unstaged.length + untracked.length > 0 ? (
              <button
                type="button"
                className="sutra-icon-btn sutra-icon-btn--compact"
                onClick={onStageAll}
                title="Stage All Changes"
                aria-label="Stage All Changes"
              >
                <Plus size={12} strokeWidth={1.75} />
              </button>
            ) : null}
          </div>
          {[...unstaged, ...untracked].map((item) => (
            <div key={`wt-${item.path}`} className="sutra-sc-file-row">
              <button
                type="button"
                className="sutra-sc-file-main"
                onClick={() => onOpenDiff(item.path, "working")}
                title={`${item.path} (Working Tree vs Index)`}
              >
                <span className="sutra-sc-file-name">{item.path}</span>
                <span
                  className={`sutra-sc-badge ${
                    item.untracked ? "is-untracked" : "is-modified"
                  }`}
                >
                  {item.untracked ? "U" : (item.worktreeStatus ?? "M")}
                </span>
              </button>
              <div className="sutra-sc-file-actions">
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => onOpenHistory(item.path)}
                  title="File History"
                  aria-label={`History ${item.path}`}
                >
                  <History size={12} strokeWidth={1.75} />
                </button>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => setPendingDiscard(item)}
                  title={
                    item.untracked ? "Move to Trash" : "Discard Changes"
                  }
                  aria-label={`Discard ${item.path}`}
                >
                  <RotateCcw size={12} strokeWidth={1.75} />
                </button>
                <button
                  type="button"
                  className="sutra-icon-btn sutra-icon-btn--compact"
                  onClick={() => onStageFile(item.path)}
                  title="Stage File"
                  aria-label={`Stage ${item.path}`}
                >
                  <Plus size={12} strokeWidth={1.75} />
                </button>
              </div>
            </div>
          ))}

          {status.changes.length === 0 ? (
            <div className="sutra-sc-clean">
              <Check size={13} strokeWidth={2} />
              <span>Working tree clean</span>
            </div>
          ) : null}
        </div>

        {status.hasCommits ? (
          <div className="sutra-sc-group">
            <div className="sutra-sc-group-header">
              <span>Commits ({recentCommits.length})</span>
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost sutra-btn--xs"
                onClick={() => onOpenHistory(null)}
              >
                Open Graph
              </button>
            </div>
            {recentCommits.map((commit) => (
              <button
                key={commit.hash}
                type="button"
                className="sutra-sc-commit-row"
                onClick={() => onOpenHistory(null, commit.hash)}
                title={`${commit.shortHash} — ${commit.subject} (${commit.authorName})`}
              >
                <GitCommitHorizontal size={12} strokeWidth={1.75} />
                <span className="sutra-sc-commit-subject">{commit.subject}</span>
                <code className="sutra-sc-commit-hash">{commit.shortHash}</code>
              </button>
            ))}
          </div>
        ) : null}
      </div>

      {pendingDiscard ? (
        <div className="sutra-modal-backdrop" role="presentation">
          <div
            className="sutra-modal"
            role="dialog"
            aria-modal="true"
            aria-label="Confirm Discard Changes"
          >
            <h2 className="sutra-modal-title">
              {pendingDiscard.untracked
                ? "Move untracked file to Trash?"
                : "Discard changes?"}
            </h2>
            <p className="sutra-modal-body">
              {pendingDiscard.untracked
                ? `'${pendingDiscard.path}' will be moved to the system Trash.`
                : `Unstaged edits to '${pendingDiscard.path}' will be restored from the Git index and cannot be recovered.`}
            </p>
            <div className="sutra-modal-actions">
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost"
                onClick={() => setPendingDiscard(null)}
              >
                Cancel
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--danger"
                onClick={() => {
                  const target = pendingDiscard;
                  setPendingDiscard(null);
                  onDiscardFile(target.path, target.untracked);
                }}
              >
                {pendingDiscard.untracked ? "Move to Trash" : "Discard Changes"}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {pendingSwitchConfirm ? (
        <div className="sutra-modal-backdrop" role="presentation">
          <div
            className="sutra-modal"
            role="dialog"
            aria-modal="true"
            aria-label="Confirm Branch Switch"
          >
            <h2 className="sutra-modal-title">
              Switch to {pendingSwitchConfirm.branch}?
            </h2>
            <p className="sutra-modal-body">{pendingSwitchConfirm.message}</p>
            <div className="sutra-modal-actions">
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost"
                onClick={() => setPendingSwitchConfirm(null)}
              >
                Cancel
              </button>
              <button
                type="button"
                className="sutra-btn sutra-btn--primary"
                onClick={() => {
                  const target = pendingSwitchConfirm.branch;
                  setPendingSwitchConfirm(null);
                  void onSwitchBranch(target, true).then((res) => {
                    if (res?.switched) setBranchPanelOpen(false);
                  });
                }}
              >
                Switch Branch
              </button>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

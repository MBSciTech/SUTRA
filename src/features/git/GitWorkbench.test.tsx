import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { GitDiffView } from "@/components/git/GitDiffView";
import { GitHistoryView } from "@/components/git/GitHistoryView";
import { GitMergeView } from "@/components/git/GitMergeView";
import { SourceControlSidebar } from "@/components/git/SourceControlSidebar";
import { useGitWorkspace } from "@/features/git/useGitWorkspace";
import type {
  GitConflictFilePayload,
  GitFileDiffPayload,
  GitRepositoryStatus,
} from "@/services/git/gitTypes";

const mockInvoke = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => mockInvoke(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async () => () => {}),
}));

function GitWorkbenchHarness() {
  const git = useGitWorkspace({
    workspaceRoot: "/workspace/repo",
    onLog: () => {},
    onNotify: () => {},
  });

  return (
    <div>
      <SourceControlSidebar
        workspace={{ rootPath: "/workspace/repo", name: "repo" }}
        status={git.status}
        branches={git.branches}
        recentCommits={git.recentCommits}
        isHistoryOpen={git.activeSurface?.kind === "history"}
        isLoading={git.isLoadingStatus}
        commitMessage={git.commitMessage}
        isCommitting={git.isCommitting}
        onChangeCommitMessage={git.setCommitMessage}
        onCommit={git.commit}
        onRefresh={() => {
          void git.refreshStatus();
        }}
        onInitRepository={() => {
          void git.initializeRepository();
        }}
        onStageFile={(p) => {
          void git.stageFile(p);
        }}
        onUnstageFile={(p) => {
          void git.unstageFile(p);
        }}
        onStageAll={() => {
          void git.stageAll();
        }}
        onUnstageAll={() => {
          void git.unstageAll();
        }}
        onDiscardFile={(p, u) => {
          void git.discardFile(p, u);
        }}
        onOpenDiff={(p, scope) => {
          void git.openDiff(p, scope);
        }}
        onOpenConflict={(p) => {
          void git.openConflictEditor(p);
        }}
        onOpenHistory={(p, h) => {
          void git.openHistory(p, h);
        }}
        onCreateBranch={git.createBranch}
        onSwitchBranch={git.switchBranch}
        onDeleteBranch={(n, f) => {
          void git.deleteBranch(n, f);
        }}
        onMergeBranch={(n) => {
          void git.mergeBranch(n);
        }}
        onAbortMerge={() => {
          void git.abortActiveMerge();
        }}
        onFetch={() => {
          void git.fetchRemote();
        }}
        onPull={() => {
          void git.pullRemote();
        }}
        onPush={() => {
          void git.pushRemote();
        }}
        onClone={() => {}}
      />

      {git.activeSurface?.kind === "diff" && git.activeDiff ? (
        <GitDiffView
          diff={git.activeDiff}
          mode={git.diffMode}
          theme="dark"
          onChangeMode={git.setDiffMode}
          onChangeScope={(scope) => {
            if (git.activeDiff) {
              void git.openDiff(git.activeDiff.filePath, scope);
            }
          }}
          onApplyHunk={(patch, reverse) => {
            void git.applyHunk(patch, reverse);
          }}
          onBackToHistory={
            git.activeDiff.scope === "commit"
              ? () => {
                  void git.openHistory(
                    null,
                    git.selectedCommitDetails?.hash ?? null,
                  );
                }
              : undefined
          }
          onClose={() => git.setActiveSurface(null)}
        />
      ) : null}

      {git.activeSurface?.kind === "history" ? (
        <GitHistoryView
          historyPage={git.historyPage}
          selectedDetails={git.selectedCommitDetails}
          filterFilePath={git.activeSurface.filterFilePath ?? null}
          isLoading={git.isLoadingHistory}
          onSelectCommit={(hash) => {
            void git.selectCommit(hash);
          }}
          onLoadMore={() => {
            void git.loadHistory(false, null);
          }}
          onClearFilter={() => {
            void git.openHistory(null);
          }}
          onOpenCommitFileDiff={(commitHash, filePath) => {
            void git.openDiff(filePath, "commit", commitHash);
          }}
          onClose={() => git.setActiveSurface(null)}
        />
      ) : null}

      {git.activeSurface?.kind === "merge" && git.activeConflict ? (
        <GitMergeView
          conflict={git.activeConflict}
          theme="dark"
          onSaveResolution={git.saveConflictResolution}
          onClose={() => git.setActiveSurface(null)}
        />
      ) : null}
    </div>
  );
}

describe("SUTRA Git Source Control, Diff, Branch & Merge UI", () => {
  let currentStatus: GitRepositoryStatus;
  let diffPayload: GitFileDiffPayload;
  let conflictPayload: GitConflictFilePayload;

  beforeEach(() => {
    mockInvoke.mockReset();

    currentStatus = {
      git: { available: true, executable: "git", version: "git version 2.47.0" },
      isRepository: true,
      workspaceRoot: "/workspace/repo",
      repoRoot: "/workspace/repo",
      gitDir: "/workspace/repo/.git",
      currentBranch: "main",
      upstreamBranch: "origin/main",
      headOid: "abc1234",
      ahead: 1,
      behind: 0,
      hasCommits: true,
      repoState: "merging (conflicts)",
      isMerging: true,
      changes: [
        {
          path: "src/app.ts",
          origPath: null,
          indexStatus: "M",
          worktreeStatus: null,
          staged: true,
          unstaged: false,
          untracked: false,
          conflicted: false,
          statusKind: "modified",
        },
        {
          path: "README.md",
          origPath: null,
          indexStatus: null,
          worktreeStatus: "M",
          staged: false,
          unstaged: true,
          untracked: false,
          conflicted: false,
          statusKind: "modified",
        },
        {
          path: "conflict.txt",
          origPath: null,
          indexStatus: "U",
          worktreeStatus: "U",
          staged: false,
          unstaged: false,
          untracked: false,
          conflicted: true,
          statusKind: "conflicted",
        },
      ],
      error: null,
    };

    diffPayload = {
      filePath: "README.md",
      scope: "working",
      isBinary: false,
      isNew: false,
      isDeleted: false,
      originalContent: "line 1\nline 2\n",
      modifiedContent: "line 1\nline 2 updated\n",
      hunks: [
        {
          id: 0,
          header: "@@ -1,2 +1,2 @@",
          oldStart: 1,
          oldCount: 2,
          newStart: 1,
          newCount: 2,
          lines: [
            { kind: "context", text: "line 1", oldLine: 1, newLine: 1 },
            { kind: "del", text: "line 2", oldLine: 2, newLine: null },
            { kind: "add", text: "line 2 updated", oldLine: null, newLine: 2 },
          ],
          patch:
            "diff --git a/README.md b/README.md\n--- a/README.md\n+++ b/README.md\n@@ -1,2 +1,2 @@\n line 1\n-line 2\n+line 2 updated\n",
        },
      ],
      canHunkStage: true,
      unsupportedReason: null,
    };

    conflictPayload = {
      filePath: "conflict.txt",
      currentStageContent: "ours\n",
      incomingStageContent: "theirs\n",
      workingContent:
        "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature\n",
      lineEnding: "LF",
      tooComplex: false,
      regions: [
        {
          id: 0,
          startLine: 1,
          endLine: 5,
          currentLabel: "HEAD",
          incomingLabel: "feature",
          currentContent: "ours",
          incomingContent: "theirs",
          rawBlock: "<<<<<<< HEAD\nours\n=======\ntheirs\n>>>>>>> feature",
        },
      ],
      unresolvedCount: 1,
    };

    mockInvoke.mockImplementation(
      async (cmd: string, args?: Record<string, unknown>) => {
        if (cmd === "get_app_preference") return null;
        if (cmd === "git_get_status") return currentStatus;
        if (cmd === "git_list_branches") {
          return {
            currentBranch: "main",
            branches: [
              {
                name: "main",
                isCurrent: true,
                isRemote: false,
                upstream: "origin/main",
                subject: "Init",
                commitHash: "abc1234",
              },
              {
                name: "feature/git",
                isCurrent: false,
                isRemote: false,
                upstream: null,
                subject: "Feature",
                commitHash: "def5678",
              },
            ],
          };
        }
        if (cmd === "git_stage_file") {
          currentStatus = {
            ...currentStatus,
            changes: currentStatus.changes.map((c) =>
              c.path === args?.filePath
                ? { ...c, staged: true, unstaged: false, indexStatus: "M" }
                : c,
            ),
          };
          return null;
        }
        if (cmd === "git_get_file_diff") {
          return {
            ...diffPayload,
            scope: String(args?.scope ?? "working"),
          };
        }
        if (cmd === "git_get_history") {
          return {
            commits: [
              {
                hash: "m1111111111111111",
                shortHash: "m111111",
                parents: ["a1111111111111111", "b2222222222222222"],
                authorName: "SUTRA Author",
                authorEmail: "author@sutra.local",
                timestamp: 1700000200,
                subject: "Merge branch 'feature/git'",
                refs: ["HEAD -> main"],
                lane: 0,
                laneCount: 2,
                passThroughLanes: [],
                incomingLanes: [],
                edges: [
                  { fromLane: 0, toLane: 0, targetHash: "a1111111111111111", isMerge: false },
                  { fromLane: 0, toLane: 1, targetHash: "b2222222222222222", isMerge: true },
                ],
              },
              {
                hash: "a1111111111111111",
                shortHash: "a111111",
                parents: [],
                authorName: "SUTRA Author",
                authorEmail: "author@sutra.local",
                timestamp: 1700000100,
                subject: "Initial commit",
                refs: [],
                lane: 0,
                laneCount: 2,
                passThroughLanes: [1],
                incomingLanes: [0],
                edges: [],
              },
            ],
            hasMore: false,
          };
        }
        if (cmd === "git_get_commit_details") {
          return {
            hash: String(args?.hash ?? "m1111111111111111"),
            shortHash: String(args?.hash ?? "m111111").slice(0, 7),
            parents: ["a1111111111111111", "b2222222222222222"],
            authorName: "SUTRA Author",
            authorEmail: "author@sutra.local",
            timestamp: 1700000200,
            subject: "Merge branch 'feature/git'",
            body: "",
            files: [{ path: "src/app.ts", additions: "4", deletions: "1" }],
          };
        }
        if (cmd === "git_load_conflict_file") return conflictPayload;
        if (cmd === "git_switch_branch" && !args?.confirmDirty) {
          return {
            switched: false,
            requiresConfirmation: true,
            dirtyCount: 1,
            message: "You have 1 uncommitted change(s).",
          };
        }
        if (cmd === "git_switch_branch" && args?.confirmDirty) {
          currentStatus = { ...currentStatus, currentBranch: String(args.name) };
          return {
            switched: true,
            requiresConfirmation: false,
            dirtyCount: 1,
            message: `Switched to branch '${args.name}'.`,
          };
        }
        if (cmd === "git_commit") {
          return { hash: "999aaaa", output: "[main 999aaaa] Committed" };
        }
        return null;
      },
    );
  });

  it("displays status groups, stages files, validates commits, switches diff modes, and protects branch switch", async () => {
    const user = userEvent.setup();
    render(<GitWorkbenchHarness />);

    expect(await screen.findByText("Staged Changes (1)")).toBeInTheDocument();
    expect(screen.getByText("Changes (1)")).toBeInTheDocument();
    expect(screen.getByText("Merge Conflicts (1)")).toBeInTheDocument();

    // Commit validation rejects empty commit message
    await user.click(screen.getByRole("button", { name: /Commit \(1\)/i }));
    expect(
      screen.getByText(/Enter a commit message before committing/i),
    ).toBeInTheDocument();

    // Open Diff -> switch Side-by-Side -> Inline -> Stage Hunk
    await user.click(screen.getByTitle("README.md (Working Tree vs Index)"));
    expect(
      await screen.findByRole("region", { name: "Git Diff Viewer" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^Inline$/i }));
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("set_app_preference", {
        key: "git_diff_mode",
        value: "inline",
      });
    });

    await user.click(screen.getByRole("button", { name: "Stage Hunk" }));
    expect(mockInvoke).toHaveBeenCalledWith(
      "git_apply_hunk",
      expect.objectContaining({
        workspaceRoot: "/workspace/repo",
        reverse: false,
      }),
    );

    // Stage README.md from sidebar
    await user.click(screen.getByRole("button", { name: "Stage README.md" }));
    await waitFor(() => {
      expect(screen.getByText("Staged Changes (2)")).toBeInTheDocument();
    });

    // Branch Manager -> dirty switch prompts confirmation
    await user.click(screen.getByTitle(/Current branch: main/i));
    await user.click(screen.getByRole("button", { name: "feature/git" }));
    const switchDialog = await screen.findByRole("dialog", {
      name: "Confirm Branch Switch",
    });
    expect(switchDialog).toHaveTextContent(/1 uncommitted change/i);
    await user.click(
      within(switchDialog).getByRole("button", { name: "Switch Branch" }),
    );
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("git_switch_branch", {
        workspaceRoot: "/workspace/repo",
        name: "feature/git",
        confirmDirty: true,
      });
    });
  });

  it("opens visual merge conflict editor and blocks Mark Resolved until conflict markers are resolved", async () => {
    const user = userEvent.setup();
    render(<GitWorkbenchHarness />);

    await user.click(await screen.findByText("conflict.txt"));
    const mergeView = await screen.findByRole("region", {
      name: "Visual Merge Conflict Editor",
    });

    expect(
      within(mergeView).getByTestId("merge-unresolved-count"),
    ).toHaveTextContent("1 unresolved conflict(s)");

    const markResolvedBtn = within(mergeView).getByRole("button", {
      name: "Mark Resolved",
    });
    expect(markResolvedBtn).toBeDisabled();

    await user.click(
      within(mergeView).getByRole("button", { name: /Accept Incoming/i }),
    );

    await waitFor(() => {
      expect(
        within(mergeView).getByTestId("merge-unresolved-count"),
      ).toHaveTextContent("All markers resolved");
      expect(markResolvedBtn).not.toBeDisabled();
    });

    await user.click(markResolvedBtn);
    await waitFor(() => {
      expect(mockInvoke).toHaveBeenCalledWith("git_save_conflict_resolution", {
        workspaceRoot: "/workspace/repo",
        filePath: "conflict.txt",
        content: "theirs\n",
        lineEnding: "LF",
        markResolved: true,
      });
    });
  });

  it("exposes History Graph and Commits list in Source Control with lanes, details, changed files, and Back to History", async () => {
    const user = userEvent.setup();
    render(<GitWorkbenchHarness />);

    const historyGraphBtn = await screen.findByRole("button", {
      name: /History Graph/i,
    });
    expect(await screen.findByText("Commits (2)")).toBeInTheDocument();

    await user.click(historyGraphBtn);
    const historyRegion = await screen.findByRole("region", {
      name: "Git History Graph",
    });

    expect(
      within(historyRegion).getAllByText("Merge branch 'feature/git'").length,
    ).toBeGreaterThanOrEqual(2);
    expect(within(historyRegion).getByText("Changed Files (1)")).toBeInTheDocument();
    expect(within(historyRegion).getByText("Parents:")).toBeInTheDocument();

    await user.click(within(historyRegion).getByText("src/app.ts"));
    const diffRegion = await screen.findByRole("region", {
      name: "Git Diff Viewer",
    });
    const backBtn = within(diffRegion).getByRole("button", {
      name: "Back to History",
    });
    await user.click(backBtn);
    expect(
      await screen.findByRole("region", { name: "Git History Graph" }),
    ).toBeInTheDocument();
  });
});

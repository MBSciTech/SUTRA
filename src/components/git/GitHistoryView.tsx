import { FileText, GitCommitHorizontal, History, RefreshCw, X } from "lucide-react";
import type {
  GitCommitDetails,
  GitCommitSummary,
  GitHistoryPage,
} from "@/services/git/gitTypes";

interface GitHistoryViewProps {
  historyPage: GitHistoryPage;
  selectedDetails: GitCommitDetails | null;
  filterFilePath: string | null;
  isLoading: boolean;
  onSelectCommit: (hash: string) => void;
  onLoadMore: () => void;
  onRefresh?: () => void;
  onClearFilter: () => void;
  onOpenCommitFileDiff: (commitHash: string, filePath: string) => void;
  onClose: () => void;
}

const LANE_COLORS = [
  "#818cf8",
  "#4cc38a",
  "#e09f5a",
  "#7dd3fc",
  "#c4b5fd",
  "#f2747d",
];

function formatUnixTime(ts: number): string {
  if (!ts) return "";
  return new Date(ts * 1000).toLocaleString();
}

function CommitGraphRowSvg({ commit }: { commit: GitCommitSummary }) {
  const rowHeight = 44;
  const laneStep = 14;
  const width = Math.max(30, (commit.laneCount + 1) * laneStep);
  const cx = 10 + commit.lane * laneStep;
  const cy = rowHeight / 2;
  const color = LANE_COLORS[commit.lane % LANE_COLORS.length]!;
  const passThrough = commit.passThroughLanes ?? [];
  const incoming = commit.incomingLanes ?? [];

  return (
    <svg
      width={width}
      height={rowHeight}
      className="sutra-history-svg"
      aria-hidden="true"
    >
      {/* Pass-through rails spanning full row height */}
      {passThrough.map((ptLane) => {
        const px = 10 + ptLane * laneStep;
        const pColor = LANE_COLORS[ptLane % LANE_COLORS.length]!;
        return (
          <line
            key={`pt-${ptLane}`}
            x1={px}
            y1={0}
            x2={px}
            y2={rowHeight}
            stroke={pColor}
            strokeWidth={1.75}
          />
        );
      })}

      {/* Incoming rails from previous row (y=0) into this commit node (cx, cy) */}
      {incoming.map((inLane) => {
        const ix = 10 + inLane * laneStep;
        const iColor = LANE_COLORS[inLane % LANE_COLORS.length]!;
        if (inLane === commit.lane) {
          return (
            <line
              key={`in-${inLane}`}
              x1={ix}
              y1={0}
              x2={cx}
              y2={cy}
              stroke={iColor}
              strokeWidth={1.75}
            />
          );
        }
        return (
          <path
            key={`in-${inLane}`}
            d={`M ${ix} 0 C ${ix} 12, ${cx} 12, ${cx} ${cy}`}
            fill="none"
            stroke={iColor}
            strokeWidth={1.6}
          />
        );
      })}

      {/* Outgoing edges from this commit node (cx, cy) toward parents (y=44) */}
      {commit.edges.map((edge, idx) => {
        const tx = 10 + edge.toLane * laneStep;
        const eColor = LANE_COLORS[edge.toLane % LANE_COLORS.length]!;
        if (edge.toLane === commit.lane) {
          return (
            <line
              key={`out-${idx}`}
              x1={cx}
              y1={cy}
              x2={tx}
              y2={rowHeight}
              stroke={eColor}
              strokeWidth={1.75}
            />
          );
        }
        return (
          <path
            key={`out-${idx}`}
            d={`M ${cx} ${cy} C ${cx} 34, ${tx} 32, ${tx} ${rowHeight}`}
            fill="none"
            stroke={eColor}
            strokeWidth={1.6}
            strokeDasharray={edge.isMerge ? "3 2" : undefined}
          />
        );
      })}

      <circle
        cx={cx}
        cy={cy}
        r={4.2}
        fill={color}
        stroke="var(--sutra-bg-surface)"
        strokeWidth={1.5}
      />
    </svg>
  );
}

export function GitHistoryView({
  historyPage,
  selectedDetails,
  filterFilePath,
  isLoading,
  onSelectCommit,
  onLoadMore,
  onRefresh,
  onClearFilter,
  onOpenCommitFileDiff,
  onClose,
}: GitHistoryViewProps) {
  return (
    <section className="sutra-git-surface" aria-label="Git History Graph">
      <div className="sutra-git-surface-header">
        <div className="sutra-git-surface-title">
          <History size={15} strokeWidth={1.75} />
          <span>Repository History</span>
          {filterFilePath ? (
            <span className="sutra-git-pill">
              File: {filterFilePath}
              <button
                type="button"
                className="sutra-pill-clear"
                onClick={onClearFilter}
                aria-label="Clear file filter"
              >
                <X size={11} />
              </button>
            </span>
          ) : null}
        </div>

        <div className="sutra-git-surface-actions">
          {onRefresh ? (
            <button
              type="button"
              className="sutra-icon-btn sutra-icon-btn--compact"
              onClick={onRefresh}
              disabled={isLoading}
              title="Refresh History"
              aria-label="Refresh History"
            >
              <RefreshCw
                size={13}
                strokeWidth={1.75}
                className={isLoading ? "is-spinning" : ""}
              />
            </button>
          ) : null}
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            title="Close History"
            aria-label="Close History"
          >
            <X size={14} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <div className="sutra-history-split">
        <div className="sutra-history-list" role="list">
          {historyPage.commits.length === 0 ? (
            <div className="sutra-panel-empty">
              {isLoading ? "Loading commit history..." : "No commits found."}
            </div>
          ) : (
            historyPage.commits.map((commit) => {
              const isSelected = selectedDetails?.hash === commit.hash;
              return (
                <button
                  key={commit.hash}
                  type="button"
                  role="listitem"
                  className={`sutra-history-row ${isSelected ? "is-selected" : ""}`}
                  onClick={() => onSelectCommit(commit.hash)}
                >
                  <CommitGraphRowSvg commit={commit} />
                  <div className="sutra-history-row-main">
                    <div className="sutra-history-row-top">
                      <span className="sutra-history-subject">
                        {commit.subject}
                      </span>
                      {commit.refs.map((refLabel) => (
                        <span key={refLabel} className="sutra-history-ref">
                          {refLabel}
                        </span>
                      ))}
                    </div>
                    <div className="sutra-history-row-meta">
                      <code>{commit.shortHash}</code>
                      <span>{commit.authorName}</span>
                      <span>{formatUnixTime(commit.timestamp)}</span>
                    </div>
                  </div>
                </button>
              );
            })
          )}

          {historyPage.hasMore ? (
            <div className="sutra-history-more">
              <button
                type="button"
                className="sutra-btn sutra-btn--ghost"
                disabled={isLoading}
                onClick={onLoadMore}
              >
                {isLoading ? "Loading..." : "Load More Commits"}
              </button>
            </div>
          ) : null}
        </div>

        <aside
          className="sutra-history-inspector"
          aria-label="Commit Details"
        >
          {selectedDetails ? (
            <>
              <div className="sutra-history-detail-head">
                <div className="sutra-history-detail-hash">
                  <GitCommitHorizontal size={14} strokeWidth={1.75} />
                  <code>{selectedDetails.shortHash}</code>
                </div>
                <div className="sutra-history-detail-subject">
                  {selectedDetails.subject}
                </div>
                {selectedDetails.body ? (
                  <pre className="sutra-history-detail-body">
                    {selectedDetails.body}
                  </pre>
                ) : null}
                <div className="sutra-history-detail-author">
                  {selectedDetails.authorName} &lt;{selectedDetails.authorEmail}
                  &gt; · {formatUnixTime(selectedDetails.timestamp)}
                </div>
                {selectedDetails.parents.length > 0 ? (
                  <div className="sutra-history-parents">
                    <span>Parents:</span>
                    {selectedDetails.parents.map((p) => (
                      <code key={p}>{p.slice(0, 7)}</code>
                    ))}
                  </div>
                ) : null}
              </div>

              <div className="sutra-history-files-title">
                Changed Files ({selectedDetails.files.length})
              </div>
              <div className="sutra-history-files-list">
                {selectedDetails.files.map((file) => (
                  <button
                    key={file.path}
                    type="button"
                    className="sutra-history-file-row"
                    onClick={() =>
                      onOpenCommitFileDiff(selectedDetails.hash, file.path)
                    }
                    title={`Inspect diff for ${file.path}`}
                  >
                    <FileText size={13} strokeWidth={1.75} />
                    <span className="sutra-history-file-path">{file.path}</span>
                    <span className="sutra-history-file-stat">
                      +{file.additions} -{file.deletions}
                    </span>
                  </button>
                ))}
              </div>
            </>
          ) : (
            <div className="sutra-panel-empty">
              Select a commit to inspect changed files.
            </div>
          )}
        </aside>
      </div>
    </section>
  );
}

import { Trash2 } from "lucide-react";
import { useState } from "react";
import type {
  OutputChannel,
  OutputChannelEntry,
} from "@/services/terminal/terminalTypes";

interface OutputPanelProps {
  isVisible: boolean;
  entries: OutputChannelEntry[];
  onClear: () => void;
}

export function OutputPanel({
  isVisible,
  entries,
  onClear,
}: OutputPanelProps) {
  const [channelFilter, setChannelFilter] = useState<"ALL" | OutputChannel>(
    "ALL",
  );

  const visibleEntries =
    channelFilter === "ALL"
      ? entries
      : entries.filter((entry) => entry.channel === channelFilter);

  return (
    <div
      className="sutra-output-panel"
      style={{ display: isVisible ? "flex" : "none" }}
      aria-label="SUTRA Output"
    >
      <div className="sutra-output-toolbar">
        <label className="sutra-output-filter">
          <span>Channel:</span>
          <select
            className="sutra-output-select"
            value={channelFilter}
            onChange={(e) =>
              setChannelFilter(e.target.value as "ALL" | OutputChannel)
            }
          >
            <option value="ALL">All Channels</option>
            <option value="SUTRA">SUTRA</option>
            <option value="Git">Git</option>
            <option value="Terminal">Terminal</option>
          </select>
        </label>

        <button
          type="button"
          className="sutra-icon-btn sutra-icon-btn--compact"
          onClick={onClear}
          title="Clear Output"
          aria-label="Clear Output"
        >
          <Trash2 size={13} strokeWidth={1.75} />
          <span>Clear</span>
        </button>
      </div>

      <div className="sutra-output-log" role="log" aria-live="polite">
        {visibleEntries.length === 0 ? (
          <div className="sutra-panel-empty">
            No SUTRA or Git operation messages recorded yet.
          </div>
        ) : (
          visibleEntries.map((entry) => (
            <div
              key={entry.id}
              className={`sutra-output-line is-${entry.level}`}
            >
              <span className="sutra-output-time">[{entry.timestamp}]</span>
              <span className="sutra-output-channel">[{entry.channel}]</span>
              <span className="sutra-output-msg">{entry.message}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}

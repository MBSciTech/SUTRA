import {
  AlertTriangle,
  Bug,
  PanelBottom,
  PanelLeft,
  PanelRight,
  ScrollText,
  Terminal as TerminalIcon,
  X,
} from "lucide-react";
import type { MouseEvent, ReactNode } from "react";
import type {
  PanelLayoutRecord,
  PanelPlacement,
  PanelTabId,
} from "@/services/terminal/terminalTypes";

interface DockPanelProps {
  layout: PanelLayoutRecord;
  terminalCount: number;
  outputCount: number;
  problemsCount?: number;
  onSelectTab: (tab: PanelTabId) => void;
  onSetPlacement: (placement: PanelPlacement) => void;
  onResize: (nextSize: number) => void;
  onClose: () => void;
  children: ReactNode;
}

const PANEL_TABS: Array<{
  id: PanelTabId;
  label: string;
  Icon: typeof TerminalIcon;
}> = [
  { id: "terminal", label: "Terminal", Icon: TerminalIcon },
  { id: "output", label: "Output", Icon: ScrollText },
  { id: "problems", label: "Problems", Icon: AlertTriangle },
  { id: "debug-console", label: "Debug Console", Icon: Bug },
];

export function DockPanel({
  layout,
  terminalCount,
  outputCount,
  problemsCount = 0,
  onSelectTab,
  onSetPlacement,
  onResize,
  onClose,
  children,
}: DockPanelProps) {
  if (!layout.isOpen) {
    return null;
  }

  const startResize = (event: MouseEvent<HTMLDivElement>) => {
    event.preventDefault();
    const startX = event.clientX;
    const startY = event.clientY;
    const initialSize = layout.sizePx;

    const handleMove = (moveEvent: globalThis.MouseEvent) => {
      if (layout.placement === "bottom") {
        const delta = startY - moveEvent.clientY;
        onResize(initialSize + delta);
      } else if (layout.placement === "left") {
        const delta = moveEvent.clientX - startX;
        onResize(initialSize + delta);
      } else {
        const delta = startX - moveEvent.clientX;
        onResize(initialSize + delta);
      }
    };

    const handleUp = () => {
      window.removeEventListener("mousemove", handleMove);
      window.removeEventListener("mouseup", handleUp);
    };

    window.addEventListener("mousemove", handleMove);
    window.addEventListener("mouseup", handleUp);
  };

  const sizeStyle =
    layout.placement === "bottom"
      ? { height: `${layout.sizePx}px` }
      : { width: `${layout.sizePx}px` };

  return (
    <section
      className={`sutra-dock-panel sutra-dock-panel--${layout.placement}`}
      style={sizeStyle}
      aria-label="Workbench Panel"
    >
      <div
        className={`sutra-panel-resizer sutra-panel-resizer--${layout.placement}`}
        role="separator"
        aria-orientation={
          layout.placement === "bottom" ? "horizontal" : "vertical"
        }
        aria-label="Resize panel"
        onMouseDown={startResize}
      />

      <div className="sutra-dock-panel-header">
        <div className="sutra-dock-panel-tabs" role="tablist">
          {PANEL_TABS.map(({ id, label, Icon }) => {
            const isActive = layout.activeTab === id;
            const badge =
              id === "terminal" && terminalCount > 0
                ? terminalCount
                : id === "output" && outputCount > 0
                  ? outputCount
                  : id === "problems" && problemsCount > 0
                    ? problemsCount
                    : null;
            return (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={isActive}
                className={`sutra-dock-tab ${isActive ? "is-active" : ""}`}
                onClick={() => onSelectTab(id)}
              >
                <Icon size={13} strokeWidth={1.75} />
                <span>{label}</span>
                {badge !== null ? (
                  <span className="sutra-dock-badge">{badge}</span>
                ) : null}
              </button>
            );
          })}
        </div>

        <div className="sutra-dock-controls">
          <button
            type="button"
            className={`sutra-icon-btn sutra-icon-btn--compact ${
              layout.placement === "left" ? "is-active" : ""
            }`}
            onClick={() => onSetPlacement("left")}
            title="Dock Panel Left"
            aria-label="Dock Panel Left"
          >
            <PanelLeft size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className={`sutra-icon-btn sutra-icon-btn--compact ${
              layout.placement === "bottom" ? "is-active" : ""
            }`}
            onClick={() => onSetPlacement("bottom")}
            title="Dock Panel Bottom"
            aria-label="Dock Panel Bottom"
          >
            <PanelBottom size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className={`sutra-icon-btn sutra-icon-btn--compact ${
              layout.placement === "right" ? "is-active" : ""
            }`}
            onClick={() => onSetPlacement("right")}
            title="Dock Panel Right"
            aria-label="Dock Panel Right"
          >
            <PanelRight size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            className="sutra-icon-btn sutra-icon-btn--compact"
            onClick={onClose}
            title="Hide Panel (Ctrl+`)"
            aria-label="Close Panel"
          >
            <X size={13} strokeWidth={1.75} />
          </button>
        </div>
      </div>

      <div className="sutra-dock-panel-content">{children}</div>
    </section>
  );
}

import { useCallback, useEffect, useRef, useState } from "react";
import {
  loadPanelLayout,
  savePanelLayout,
} from "@/services/terminal/terminalService";
import type {
  OutputChannel,
  OutputChannelEntry,
  OutputLevel,
  PanelLayoutRecord,
  PanelPlacement,
  PanelTabId,
} from "@/services/terminal/terminalTypes";

const GLOBAL_PANEL_SCOPE = "__global__";
const MAX_OUTPUT_ENTRIES = 500;

const DEFAULT_LAYOUT: PanelLayoutRecord = {
  placement: "bottom",
  sizePx: 250,
  isOpen: false,
  activeTab: "terminal",
};

function formatNowTime(): string {
  const now = new Date();
  return now.toTimeString().slice(0, 8);
}

export function clampPanelSize(size: number, placement: PanelPlacement): number {
  if (placement === "bottom") {
    return Math.min(Math.max(Math.round(size), 150), 620);
  }
  return Math.min(Math.max(Math.round(size), 220), 700);
}

export function usePanelState() {
  const [layout, setLayout] = useState<PanelLayoutRecord>(DEFAULT_LAYOUT);
  const [isLoaded, setIsLoaded] = useState(false);
  const [outputEntries, setOutputEntries] = useState<OutputChannelEntry[]>([]);
  const seqRef = useRef(1);

  useEffect(() => {
    let active = true;
    loadPanelLayout(GLOBAL_PANEL_SCOPE)
      .then((saved) => {
        if (!active) return;
        if (saved) {
          setLayout({
            placement: saved.placement,
            sizePx: clampPanelSize(saved.sizePx, saved.placement),
            isOpen: saved.isOpen,
            activeTab: saved.activeTab,
          });
        }
      })
      .catch(() => {
        // Non-Tauri unit test environment fallback
      })
      .finally(() => {
        if (active) setIsLoaded(true);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    if (!isLoaded) return;
    const timer = window.setTimeout(() => {
      void savePanelLayout(GLOBAL_PANEL_SCOPE, layout).catch(() => {});
    }, 220);
    return () => {
      window.clearTimeout(timer);
    };
  }, [isLoaded, layout]);

  const togglePanel = useCallback(() => {
    setLayout((prev) => ({ ...prev, isOpen: !prev.isOpen }));
  }, []);

  const openPanelTab = useCallback((tab: PanelTabId) => {
    setLayout((prev) => ({
      ...prev,
      isOpen: true,
      activeTab: tab,
    }));
  }, []);

  const togglePanelTab = useCallback((tab: PanelTabId) => {
    setLayout((prev) => {
      if (prev.isOpen && prev.activeTab === tab) {
        return { ...prev, isOpen: false };
      }
      return { ...prev, isOpen: true, activeTab: tab };
    });
  }, []);

  const closePanel = useCallback(() => {
    setLayout((prev) => (prev.isOpen ? { ...prev, isOpen: false } : prev));
  }, []);

  const setPlacement = useCallback((placement: PanelPlacement) => {
    setLayout((prev) => ({
      ...prev,
      placement,
      sizePx: clampPanelSize(
        placement === "bottom" ? Math.min(prev.sizePx, 420) : Math.max(prev.sizePx, 300),
        placement,
      ),
    }));
  }, []);

  const setSizePx = useCallback((size: number) => {
    setLayout((prev) => ({
      ...prev,
      sizePx: clampPanelSize(size, prev.placement),
    }));
  }, []);

  const appendOutput = useCallback(
    (channel: OutputChannel, level: OutputLevel, message: string) => {
      const trimmed = message.trimEnd();
      if (!trimmed) return;
      const entry: OutputChannelEntry = {
        id: `out-${seqRef.current++}`,
        timestamp: formatNowTime(),
        channel,
        level,
        message: trimmed,
      };
      setOutputEntries((prev) => {
        const next = [...prev, entry];
        return next.length > MAX_OUTPUT_ENTRIES
          ? next.slice(next.length - MAX_OUTPUT_ENTRIES)
          : next;
      });
    },
    [],
  );

  const clearOutput = useCallback(() => {
    setOutputEntries([]);
  }, []);

  return {
    layout,
    outputEntries,
    togglePanel,
    openPanelTab,
    togglePanelTab,
    closePanel,
    setPlacement,
    setSizePx,
    appendOutput,
    clearOutput,
  };
}

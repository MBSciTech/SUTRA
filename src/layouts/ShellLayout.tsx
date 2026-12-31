import type { ReactNode } from "react";
import type { PanelPlacement } from "@/services/terminal/terminalTypes";

interface ShellLayoutProps {
  header: ReactNode;
  activityBar?: ReactNode;
  sidebar?: ReactNode;
  panel?: ReactNode;
  panelPlacement?: PanelPlacement;
  children: ReactNode;
  footer: ReactNode;
}

export function ShellLayout({
  header,
  activityBar,
  sidebar,
  panel,
  panelPlacement = "bottom",
  children,
  footer,
}: ShellLayoutProps) {
  return (
    <div className="sutra-workbench">
      {header}
      <div className="sutra-workbench-shell">
        {activityBar}
        {sidebar}
        <div className={`sutra-workspace-stage is-panel-${panelPlacement}`}>
          <main className="sutra-workbench-body">{children}</main>
          {panel}
        </div>
      </div>
      {footer}
    </div>
  );
}

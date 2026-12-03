import type { ReactNode } from "react";

interface ShellLayoutProps {
  header: ReactNode;
  children: ReactNode;
  footer: ReactNode;
}

export function ShellLayout({ header, children, footer }: ShellLayoutProps) {
  return (
    <div className="sutra-workbench">
      {header}
      <main className="sutra-workbench-body">{children}</main>
      {footer}
    </div>
  );
}

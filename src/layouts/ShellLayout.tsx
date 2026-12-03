import type { ReactNode } from "react";

interface ShellLayoutProps {
  children: ReactNode;
  footerText?: string;
}

export function ShellLayout({ children, footerText }: ShellLayoutProps) {
  return (
    <div className="sutra-shell">
      <main className="sutra-shell-main">{children}</main>
      {footerText ? (
        <footer className="sutra-shell-footer">{footerText}</footer>
      ) : null}
    </div>
  );
}

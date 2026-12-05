import { ClipboardCheckIcon, SquareTerminalIcon } from "lucide-react";
import type { ReactNode } from "react";

import type { Installer, Panel } from "@/hooks/use-installer";
import { countAudit } from "@/lib/status";
import { cn } from "@/lib/utils";
/** Tab strip shared by the audit and log panes; `actions` sit on the right. */
export function PaneHeader({ tabs, actions }: { tabs: ReactNode; actions: ReactNode }) {
  return (
    <div className="flex h-12 shrink-0 items-stretch gap-2 border-b px-5">
      {tabs}
      <div className="ml-auto flex items-center gap-0.5">{actions}</div>
    </div>
  );
}

export function PanelTabs({ app }: { app: Installer }) {
  const counts = app.audit.kind === "done" ? countAudit(app.audit.report) : null;
  const auditCount =
    counts && counts.fail > 0 ? (
      <Count className="bg-destructive text-destructive-foreground">{counts.fail}</Count>
    ) : counts && counts.warn > 0 ? (
      <Count className="bg-warning/15 text-warning">{counts.warn}</Count>
    ) : null;
  const logCount = app.logs.length > 0 && (
    <Count className="bg-secondary text-muted-foreground">{app.logs.length}</Count>
  );
  return (
    <div role="tablist" className="flex h-full items-stretch gap-1">
      {!app.apkMode && (
        <Tab app={app} value="audit" count={auditCount}>
          <ClipboardCheckIcon aria-hidden className="size-4" />
          提审检查
        </Tab>
      )}
      <Tab app={app} value="logs" count={logCount}>
        <SquareTerminalIcon aria-hidden className="size-4" />
        日志
      </Tab>
    </div>
  );
}

function Tab({
  app,
  value,
  count,
  children,
}: {
  app: Installer;
  value: Panel;
  count: ReactNode;
  children: ReactNode;
}) {
  const selected = app.panel === value;
  return (
    <button
      type="button"
      role="tab"
      aria-selected={selected}
      onClick={() => app.setPanel(value)}
      className={cn(
        "relative flex items-center gap-1.5 rounded-t-md px-3 text-body font-medium transition-colors outline-none hover:bg-foreground/[0.04] focus-visible:bg-foreground/[0.08]",
        selected ? "bg-secondary/45 text-accent-ink" : "text-muted-foreground hover:text-foreground",
      )}
    >
      {children}
      {count}
      {selected && (
        <span className="tab-indicator absolute inset-x-3 bottom-0 h-0.5 rounded-t-full" />
      )}
    </button>
  );
}

function Count({ className, children }: { className: string; children: ReactNode }) {
  return (
    <span
      className={cn(
        "min-w-[18px] rounded-full px-1.5 text-center text-caption font-semibold tabular-nums",
        className,
      )}
    >
      {children}
    </span>
  );
}

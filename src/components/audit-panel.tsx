import {
  ChevronRightIcon,
  CircleCheckIcon,
  CircleXIcon,
  FileSearchIcon,
  InfoIcon,
  LoaderCircleIcon,
  RefreshCwIcon,
  TriangleAlertIcon,
} from "lucide-react";
import { type ReactNode, useState } from "react";

import { PaneHeader } from "@/components/panel-tabs";
import { IconTile } from "@/components/step";
import { Button } from "@/components/ui/button";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { countAudit } from "@/lib/status";
import type { AuditCheck, AuditMetric, AuditReport, AuditStatus } from "@/lib/types";
import { cn } from "@/lib/utils";

const STATUS: Record<AuditStatus, { icon: ReactNode; ink: string; dot: string }> = {
  fail: { icon: <CircleXIcon />, ink: "text-destructive", dot: "bg-destructive" },
  warn: { icon: <TriangleAlertIcon />, ink: "text-warning", dot: "bg-warning" },
  pass: { icon: <CircleCheckIcon />, ink: "text-success", dot: "bg-success" },
  info: { icon: <InfoIcon />, ink: "text-muted-foreground", dot: "bg-muted-foreground/50" },
};

export function AuditPanel({ app, tabs }: { app: Installer; tabs: ReactNode }) {
  const { audit } = app;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <PaneHeader
        tabs={tabs}
        actions={
          <Hint content="重新检查">
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="重新检查"
              disabled={app.bundle?.kind !== "aab" || audit.kind === "loading"}
              onClick={app.rerunAudit}
              className="-mr-2 text-muted-foreground hover:text-foreground"
            >
              <RefreshCwIcon className={cn(audit.kind === "loading" && "animate-spin")} />
            </Button>
          </Hint>
        }
      />
      <div className="flex min-h-0 flex-1 flex-col">
        {audit.kind === "done" ? (
          <Report report={audit.report} />
        ) : (
          <div className="flex h-full flex-col items-center justify-center gap-2 px-8 text-center">
            {audit.kind === "loading" ? (
              <>
                <LoaderCircleIcon className="size-5 animate-spin text-muted-foreground" />
                <span className="text-body text-muted-foreground">正在检查提审要求…</span>
              </>
            ) : audit.kind === "failed" ? (
              <>
                <CircleXIcon className="size-5 text-destructive" />
                <span className="max-w-md text-body break-all text-destructive select-text">
                  {audit.message}
                </span>
              </>
            ) : (
              <>
                <IconTile className="mb-1 size-12 [&_svg]:size-6">
                  <FileSearchIcon />
                </IconTile>
                <span className="text-body font-medium">载入 AAB 后自动检查</span>
                <span className="max-w-sm text-small text-muted-foreground">
                  覆盖 targetSdk、R8 覆盖率、16 KB 页对齐、结算库版本和敏感权限
                </span>
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

function Report({ report }: { report: AuditReport }) {
  const counts = countAudit(report);
  return (
    <>
      <div className="flex shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-b bg-muted/65 px-5 py-2.5 text-small">
        <Tally status="fail" count={counts.fail} label="项不通过" />
        <Tally status="warn" count={counts.warn} label="项需注意" />
        <Tally status="pass" count={counts.pass} label="项通过" />
        <span className="ml-auto text-muted-foreground">不影响本地安装</span>
      </div>
      <ul className="min-h-0 flex-1 divide-y overflow-auto">
        {report.checks.map((check) => (
          <CheckRow key={check.id} check={check} />
        ))}
      </ul>
    </>
  );
}

function Tally({ status, count, label }: { status: AuditStatus; count: number; label: string }) {
  return (
    <span className={cn("flex items-center gap-1.5", count === 0 && "opacity-60")}>
      <span className={cn("size-1.5 rounded-full", STATUS[status].dot)} />
      <span className={cn("font-mono font-semibold tabular-nums", STATUS[status].ink)}>{count}</span>
      <span className="text-muted-foreground">{label}</span>
    </span>
  );
}

function CheckRow({ check }: { check: AuditCheck }) {
  const expandable = check.items.length > 0;
  // Problems open by default; passing and informational rows stay compact.
  const [open, setOpen] = useState(check.status === "fail" || check.status === "warn");
  const style = STATUS[check.status];
  return (
    <li className="px-5 py-3.5">
      <button
        type="button"
        disabled={!expandable}
        onClick={() => setOpen((value) => !value)}
        className="flex w-full items-start gap-3 rounded-sm text-left outline-none focus-visible:ring-[3px] focus-visible:ring-ring disabled:cursor-default"
        aria-expanded={expandable ? open : undefined}
      >
        <span className={cn("mt-0.5 shrink-0 [&>svg]:size-4", style.ink)}>{style.icon}</span>
        <span className="flex min-w-0 flex-1 flex-col">
          <span className="text-body font-medium">{check.title}</span>
          <span
            className={cn(
              "text-small break-all text-muted-foreground select-text",
              check.status === "fail" && "text-destructive",
            )}
          >
            {check.summary}
          </span>
        </span>
        {expandable && (
          <span className="mt-0.5 flex shrink-0 items-center gap-1 text-small text-muted-foreground tabular-nums">
            {check.items.length}
            <ChevronRightIcon
              className={cn("size-3.5 transition-transform", open && "rotate-90")}
            />
          </span>
        )}
      </button>

      {check.metrics.length > 0 && (
        <div className="mt-3 ml-7 flex max-w-xl flex-col gap-2">
          {check.metrics.map((metric) => (
            <MetricBar key={metric.label} metric={metric} />
          ))}
        </div>
      )}

      {expandable && open && (
        <ul className="mt-3 ml-7 flex flex-col gap-1.5 rounded-md bg-muted px-3.5 py-3">
          {check.items.map((item, index) => (
            // Labels can repeat (e.g. two signers with one owner); order is stable.
            <li key={index} className="flex min-w-0 items-baseline gap-2 text-small">
              <span
                className={cn(
                  "size-1.5 shrink-0 translate-y-[-1px] rounded-full",
                  STATUS[item.status].dot,
                )}
              />
              {/* Wraps the detail below the label instead of squeezing either. */}
              <span className="flex min-w-0 flex-1 flex-wrap items-baseline gap-x-3 gap-y-0.5">
                <span
                  className={cn(
                    "max-w-full font-medium break-all select-text",
                    isIdentifier(item.label) && "font-mono font-normal",
                  )}
                >
                  {item.label}
                </span>
                {item.detail && (
                  <span className="text-muted-foreground select-text">{item.detail}</span>
                )}
              </span>
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}

/** Permission names, library paths and similar ASCII tokens read better in mono. */
function isIdentifier(text: string) {
  return /^[\x21-\x7e]+$/.test(text);
}

function MetricBar({ metric }: { metric: AuditMetric }) {
  const ok = metric.value >= metric.threshold;
  return (
    <div className="flex items-center gap-3 text-small">
      <span className="w-7 shrink-0 text-muted-foreground">{metric.label}</span>
      <span className="relative h-1.5 flex-1 rounded-full bg-secondary">
        <span
          className={cn(
            "absolute inset-y-0 left-0 rounded-full",
            ok ? "bg-success" : "bg-destructive",
          )}
          style={{ width: `${Math.min(metric.value, 100)}%` }}
        />
        <Hint content={`Play 要求不低于 ${metric.threshold}%`}>
          <span
            className="absolute -inset-y-1.5 w-0.5 rounded-full bg-foreground"
            style={{ left: `${metric.threshold}%` }}
          />
        </Hint>
      </span>
      <span
        className={cn(
          "w-16 shrink-0 text-right font-mono tabular-nums",
          ok ? "text-foreground" : "text-destructive",
        )}
      >
        {metric.value.toFixed(2)}%
      </span>
    </div>
  );
}

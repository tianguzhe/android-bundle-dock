import {
  ArrowRightIcon,
  CircleCheckBigIcon,
  CircleDashedIcon,
  LoaderCircleIcon,
  TriangleAlertIcon,
} from "lucide-react";
import type { ReactNode } from "react";

import { StepBadge } from "@/components/step";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { deriveStatus, phaseOf, type Tone } from "@/lib/status";
import { cn } from "@/lib/utils";

const TONE: Record<Tone, { tile: string; bar: string; icon: ReactNode }> = {
  neutral: {
    tile: "bg-muted text-muted-foreground",
    bar: "bg-muted-foreground/40",
    icon: <CircleDashedIcon />,
  },
  ready: { tile: "bg-primary/10 text-primary", bar: "bg-primary", icon: <ArrowRightIcon /> },
  busy: {
    tile: "bg-primary/10 text-primary",
    bar: "bg-primary",
    icon: <LoaderCircleIcon className="animate-spin" />,
  },
  success: {
    tile: "bg-success/12 text-success",
    bar: "bg-success",
    icon: <CircleCheckBigIcon />,
  },
  danger: {
    tile: "bg-destructive/10 text-destructive",
    bar: "bg-destructive",
    icon: <TriangleAlertIcon />,
  },
};

const STEPS = ["准备签名", "生成 APK Set", "安装到设备"];

export function StatusCard({ app }: { app: Installer }) {
  const status = deriveStatus({
    busy: app.busy,
    progress: app.progress,
    error: app.error,
    result: app.result,
    filePending: app.filePending,
    hasBundle: !!app.bundle,
    scanning: app.scanning,
    hasDevice: !!app.selectedDevice,
    summary: app.summary,
  });
  const tone = TONE[status.tone];
  const phase = phaseOf(app.progress.stage);
  const showPercent = app.busy || app.progress.stage === "completed";

  return (
    <div className="flex shrink-0 flex-col gap-5 rounded-2xl border bg-card p-5 shadow-sm">
      <div className="flex items-center gap-4">
        <span
          className={cn(
            "flex size-12 shrink-0 items-center justify-center rounded-xl transition-colors duration-300 [&_svg]:size-6",
            tone.tile,
          )}
        >
          {tone.icon}
        </span>
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <h1 className="truncate text-lg leading-tight font-semibold tracking-tight">
            {status.title}
          </h1>
          {status.detail && (
            <Hint content={status.detail.length > 60 ? status.detail : undefined}>
              <p
                className={cn(
                  "line-clamp-2 text-[13px] break-all text-muted-foreground select-text",
                  status.tone === "danger" && "text-destructive",
                )}
              >
                {status.detail}
              </p>
            </Hint>
          )}
        </div>
        {showPercent && (
          <span
            className={cn(
              "shrink-0 text-2xl font-semibold tabular-nums tracking-tight",
              status.tone === "success" ? "text-success" : "text-primary",
            )}
          >
            {app.progress.percent}
            <span className="ml-0.5 text-sm font-medium text-muted-foreground">%</span>
          </span>
        )}
      </div>

      <div className="h-1.5 overflow-hidden rounded-full bg-muted">
        <div
          className={cn("h-full rounded-full transition-[width] duration-700 ease-out", tone.bar)}
          style={{ width: `${app.progress.percent}%` }}
        />
      </div>

      <ol className="flex items-center gap-3">
        {STEPS.map((label, index) => {
          const number = index + 1;
          const done = phase > number;
          const active = phase === number;
          return (
            <li key={label} className={cn("flex items-center gap-3", index > 0 && "flex-1")}>
              {index > 0 && (
                <span
                  className={cn(
                    "h-px min-w-4 flex-1 transition-colors duration-500",
                    phase >= number ? "bg-success" : "bg-border",
                  )}
                />
              )}
              <span className="flex shrink-0 items-center gap-2">
                <StepBadge number={number} done={done} active={active} />
                <span
                  className={cn(
                    "text-xs whitespace-nowrap",
                    done || active ? "font-medium text-foreground" : "text-muted-foreground",
                  )}
                >
                  {label}
                </span>
              </span>
            </li>
          );
        })}
      </ol>
    </div>
  );
}

import { ArrowRightIcon, CheckIcon, LoaderIcon, MinusIcon, XIcon } from "lucide-react";
import type { ReactNode } from "react";

import { CookieBadge, WavyProgress } from "@/components/expressive";
import { StepBadge } from "@/components/step";
import { Hint } from "@/components/ui/tooltip";
import type { Installer } from "@/hooks/use-installer";
import { deriveStatus, phaseOf, type Tone } from "@/lib/status";
import { cn } from "@/lib/utils";

const TONE: Record<Tone, { icon: ReactNode; badge: string; ink: string; bar: string }> = {
  neutral: {
    icon: <MinusIcon />,
    badge: "fill-muted text-muted-foreground",
    ink: "text-muted-foreground",
    bar: "bg-muted-foreground",
  },
  ready: {
    icon: <ArrowRightIcon />,
    badge: "fill-primary text-primary-foreground",
    ink: "text-accent-ink",
    bar: "bg-primary",
  },
  busy: {
    icon: <LoaderIcon className="animate-spin" />,
    badge: "fill-secondary text-secondary-foreground",
    ink: "text-foreground",
    bar: "bg-accent-ink",
  },
  success: {
    icon: <CheckIcon strokeWidth={3} />,
    badge: "fill-primary text-primary-foreground",
    ink: "text-accent-ink",
    bar: "bg-primary",
  },
  danger: {
    icon: <XIcon strokeWidth={3} />,
    badge: "fill-destructive-container text-destructive",
    ink: "text-destructive",
    bar: "bg-destructive",
  },
};

const PHASES = ["准备签名", "生成 APK Set", "安装到设备"];

/**
 * The screen's focal point, in Material 3 Expressive: a cookie-shaped state
 * badge, an expanded-width percentage and the wavy progress indicator.
 * Everything else on the page stays quiet around it.
 */
export function StatusBand({ app }: { app: Installer }) {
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
    <section className="flex shrink-0 flex-col gap-5 rounded-xl bg-card px-6 pt-5 pb-5">
      <div className="flex items-center gap-4">
        <CookieBadge className={tone.badge} spinning={status.tone === "busy"}>
          {tone.icon}
        </CookieBadge>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          <h1 className="truncate text-headline font-medium">{status.title}</h1>
          {status.detail && (
            <Hint content={status.detail.length > 60 ? status.detail : undefined}>
              <p
                className={cn(
                  "line-clamp-2 text-body break-all text-muted-foreground select-text",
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
            className={cn("shrink-0 text-display font-semibold tabular-nums", tone.ink)}
            // Expanded width axis of Google Sans Flex: the expressive numeral.
            style={{ fontStretch: "125%" }}
          >
            {app.progress.percent}
            <span className="ml-0.5 text-title font-medium text-muted-foreground">%</span>
          </span>
        )}
      </div>

      <WavyProgress
        value={app.progress.percent}
        wavy={status.tone === "busy"}
        indicatorClass={tone.bar}
      />

      <ol className="flex items-center gap-3">
        {PHASES.map((label, index) => {
          const number = index + 1;
          const done = phase > number;
          const active = phase === number;
          return (
            <li key={label} className={cn("flex items-center gap-3", index > 0 && "flex-1")}>
              {index > 0 && (
                <span
                  className={cn(
                    "h-0.5 min-w-4 flex-1 rounded-full transition-colors duration-500",
                    phase >= number ? "bg-primary" : "bg-secondary",
                  )}
                />
              )}
              <span className="flex shrink-0 items-center gap-2">
                <StepBadge number={number} done={done} active={active} />
                <span
                  className={cn(
                    "text-small whitespace-nowrap",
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
    </section>
  );
}

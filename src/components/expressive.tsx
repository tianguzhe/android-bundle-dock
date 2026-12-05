// Material 3 Expressive shapes used by the status hero.
import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

/**
 * Scalloped "cookie" outline from the M3 shape library: a circle whose
 * radius ripples `lobes` times around. Computed once; drawn in a 100x100 box.
 */
export function cookiePath(lobes: number, depth: number): string {
  const steps = 360;
  const points: string[] = [];
  for (let index = 0; index < steps; index += 1) {
    const angle = (index / steps) * Math.PI * 2;
    // Radius swings between 50 * (1 - depth) and 50.
    const radius = 50 * (1 - depth / 2 + (depth / 2) * Math.cos(lobes * angle));
    points.push(`${(50 + radius * Math.cos(angle)).toFixed(2)},${(50 + radius * Math.sin(angle)).toFixed(2)}`);
  }
  return `M${points.join("L")}Z`;
}

const COOKIE = cookiePath(9, 0.12);

export function CookieBadge({
  className,
  spinning,
  children,
}: {
  /** Text colour drives the icon; `fill-*` drives the shape. */
  className: string;
  spinning: boolean;
  children: ReactNode;
}) {
  return (
    <span className={cn("relative flex size-14 shrink-0 items-center justify-center", className)}>
      <svg
        viewBox="0 0 100 100"
        aria-hidden
        className={cn("absolute inset-0 size-full", spinning && "animate-spin-slow")}
      >
        <path d={COOKIE} />
      </svg>
      <span className="relative [&_svg]:size-6">{children}</span>
    </span>
  );
}

/** One wavelength (24 x 12) of the indicator stroke, tiled horizontally as a mask. */
const WAVE_MASK = `url("data:image/svg+xml,${encodeURIComponent(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="12"><path d="M0 6 Q6 1 12 6 T24 6" fill="none" stroke="black" stroke-width="4" stroke-linecap="round"/></svg>',
)}")`;

/**
 * M3 Expressive linear progress: a wavy indicator while work is running,
 * flat otherwise, a gap, then the remaining track with a stop dot.
 */
export function WavyProgress({
  value,
  wavy,
  indicatorClass,
}: {
  value: number;
  wavy: boolean;
  /** Background colour of the filled part, e.g. `bg-primary`. */
  indicatorClass: string;
}) {
  const clamped = Math.max(0, Math.min(100, value));
  return (
    <div
      role="progressbar"
      aria-label="安装进度"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={clamped}
      className="relative flex h-3 items-center"
    >
      {clamped > 0 && (
        <div
          className={cn(
            "h-full shrink-0 transition-[width] duration-700 ease-out",
            indicatorClass,
            wavy ? "animate-wave" : "my-auto !h-1 rounded-full",
          )}
          style={{
            width: `${clamped}%`,
            ...(wavy && {
              maskImage: WAVE_MASK,
              maskSize: "24px 12px",
              maskRepeat: "repeat-x",
            }),
          }}
        />
      )}
      {clamped < 100 && (
        <div className={cn("relative h-1 flex-1 rounded-full bg-secondary", clamped > 0 && "ml-1.5")}>
          <span className="absolute top-0 right-0 size-1 rounded-full bg-accent-ink" />
        </div>
      )}
    </div>
  );
}

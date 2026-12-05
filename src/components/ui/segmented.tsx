import { CheckIcon } from "lucide-react";
import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

export interface Segment<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
}

/**
 * Material 3 segmented button: an outlined pill split into segments; the
 * selected one fills with secondary-container and swaps its icon for a check.
 */
export function Segmented<T extends string>({
  value,
  segments,
  disabled,
  onChange,
  className,
}: {
  value: T;
  segments: Segment<T>[];
  disabled?: boolean;
  onChange: (value: T) => void;
  className?: string;
}) {
  return (
    <div
      role="radiogroup"
      className={cn(
        "flex h-9 overflow-hidden rounded-full border border-input",
        disabled && "opacity-50",
        className,
      )}
    >
      {segments.map((segment, index) => {
        const selected = segment.value === value;
        return (
          <button
            key={segment.value}
            type="button"
            role="radio"
            aria-checked={selected}
            disabled={disabled}
            onClick={() => onChange(segment.value)}
            className={cn(
              "flex min-w-0 flex-1 items-center justify-center gap-1.5 px-3 text-small font-medium transition-colors outline-none focus-visible:bg-foreground/10 [&_svg]:size-4 [&_svg]:shrink-0",
              index > 0 && "border-l border-input",
              selected
                ? "bg-secondary text-secondary-foreground"
                : "text-foreground hover:bg-foreground/[0.06]",
            )}
          >
            {selected ? <CheckIcon /> : segment.icon}
            <span className="truncate">{segment.label}</span>
          </button>
        );
      })}
    </div>
  );
}

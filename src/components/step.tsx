import { CheckIcon } from "lucide-react";
import type * as React from "react";

import { cn } from "@/lib/utils";

export function StepBadge({
  number,
  done,
  active = false,
  className,
}: {
  number: number;
  done: boolean;
  active?: boolean;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "flex size-5 shrink-0 items-center justify-center rounded-full text-[11px] font-semibold tabular-nums transition-colors duration-300",
        done
          ? "bg-success text-white"
          : active
            ? "bg-primary text-primary-foreground ring-4 ring-primary/15"
            : "border border-input bg-card text-muted-foreground",
        className,
      )}
    >
      {done ? <CheckIcon className="size-3" strokeWidth={3} /> : number}
    </span>
  );
}

export function Step({
  number,
  title,
  done,
  trailing,
  children,
}: {
  number: number;
  title: string;
  done: boolean;
  trailing?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section className="flex flex-col gap-2.5">
      <header className="flex h-6 items-center gap-2.5">
        <StepBadge number={number} done={done} />
        <h2 className="text-[13px] font-semibold tracking-tight">{title}</h2>
        <div className="ml-auto flex min-w-0 items-center">{trailing}</div>
      </header>
      {children}
    </section>
  );
}

/** Rounded square holding an icon, tinted by the surrounding text colour. */
export function IconTile({
  children,
  className,
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "relative flex size-10 shrink-0 items-center justify-center rounded-[10px] bg-primary/10 text-primary [&_svg]:size-5",
        className,
      )}
    >
      {children}
    </span>
  );
}

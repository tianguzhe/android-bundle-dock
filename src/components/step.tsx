import { CheckIcon } from "lucide-react";
import type * as React from "react";

import { cn } from "@/lib/utils";

/**
 * Sequence marker. Only used where order is real: the input steps and
 * the three install phases.
 */
export function StepBadge({
  number,
  done,
  active = false,
}: {
  number: number;
  done: boolean;
  active?: boolean;
}) {
  return (
    <span
      className={cn(
        "flex size-5 shrink-0 items-center justify-center rounded-full text-caption font-semibold transition-colors duration-300",
        done
          ? "bg-primary text-primary-foreground"
          : active
            ? "bg-foreground text-background"
            : "border border-input text-muted-foreground",
      )}
    >
      {done ? <CheckIcon className="size-3" strokeWidth={3} /> : number}
    </span>
  );
}

/** One functional zone: a white panel on the tinted canvas; tone, not lines, separates zones. */
export function Panel({
  className,
  children,
}: {
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <section className={cn("flex flex-col rounded-xl bg-card", className)}>
      {children}
    </section>
  );
}

/** Panel title row. */
export function PanelHeader({
  className,
  children,
}: {
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <header className={cn("flex h-12 shrink-0 items-center gap-2.5 px-5 pt-1", className)}>
      {children}
    </header>
  );
}

/** A numbered input step in the left column. */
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
    <Panel>
      <PanelHeader>
        <StepBadge number={number} done={done} />
        <h2 className="text-title font-medium">{title}</h2>
        <div className="ml-auto flex min-w-0 items-center">{trailing}</div>
      </PanelHeader>
      <div className="flex flex-col gap-4 px-5 pt-1 pb-5">{children}</div>
    </Panel>
  );
}

/** Square holding an object icon (bundle, device). Neutral by default. */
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
        "flex size-11 shrink-0 items-center justify-center rounded-lg bg-secondary text-secondary-foreground [&_svg]:size-5",
        className,
      )}
    >
      {children}
    </span>
  );
}

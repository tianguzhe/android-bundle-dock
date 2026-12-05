import type * as React from "react";

import { cn } from "@/lib/utils";

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <input
      type={type}
      data-slot="input"
      spellCheck={false}
      autoComplete="off"
      autoCorrect="off"
      autoCapitalize="off"
      className={cn(
        // M3 filled field: tonal fill, outline only on focus or error.
        "h-9 w-full min-w-0 rounded-md border border-transparent bg-muted px-3 text-body transition-[background-color,border-color] outline-none placeholder:text-muted-foreground/60 disabled:cursor-not-allowed disabled:opacity-50",
        "hover:bg-foreground/[0.07] focus-visible:border-accent-ink focus-visible:bg-card",
        "aria-invalid:border-destructive aria-invalid:ring-destructive/20",
        className,
      )}
      {...props}
    />
  );
}

export { Input };

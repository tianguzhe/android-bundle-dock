import { cva, type VariantProps } from "class-variance-authority";
import { Slot } from "radix-ui";
import type * as React from "react";

import { cn } from "@/lib/utils";

// Material 3 buttons: every button is a pill; emphasis comes from fill.
const buttonVariants = cva(
  "inline-flex shrink-0 cursor-default items-center justify-center gap-1.5 rounded-full font-medium whitespace-nowrap transition-[background-color,color,filter] outline-none focus-visible:ring-[3px] focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        // Filled, in Android green with dark ink: the one loud control on screen.
        default: "bg-primary text-primary-foreground hover:brightness-95 active:brightness-90",
        // Filled tonal.
        secondary: "bg-secondary text-secondary-foreground hover:brightness-95 dark:hover:brightness-110",
        destructive: "bg-destructive text-destructive-foreground hover:brightness-95",
        outline: "border border-input text-foreground hover:bg-foreground/[0.06]",
        // Text button.
        ghost: "text-foreground hover:bg-foreground/[0.06]",
        link: "text-accent-ink underline-offset-4 hover:underline",
      },
      size: {
        default: "h-9 px-4 text-body",
        sm: "h-8 px-3 text-small",
        xs: "h-7 gap-1 px-2.5 text-small [&_svg:not([class*='size-'])]:size-3.5",
        lg: "h-10 px-5 text-body",
        icon: "size-9",
        "icon-sm": "size-8",
      },
    },
    defaultVariants: { variant: "default", size: "default" },
  },
);

function Button({
  className,
  variant,
  size,
  asChild = false,
  ...props
}: React.ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & { asChild?: boolean }) {
  const Comp = asChild ? Slot.Root : "button";
  return (
    <Comp
      data-slot="button"
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  );
}

export { Button, buttonVariants };

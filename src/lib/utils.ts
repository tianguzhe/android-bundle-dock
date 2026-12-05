import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

// Register the custom type scale from index.css. Without this, tailwind-merge
// reads `text-small` as a colour and drops it next to `text-muted-foreground`.
const twMerge = extendTailwindMerge({
  extend: { theme: { text: ["caption", "small", "body", "title", "headline", "display"] } },
});

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

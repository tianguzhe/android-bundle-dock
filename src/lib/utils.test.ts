import { describe, expect, it } from "vitest";

import { cn } from "./utils";

describe("cn", () => {
  it("keeps a custom font size next to a text colour", () => {
    expect(cn("text-small", "text-muted-foreground")).toBe("text-small text-muted-foreground");
  });
  it("lets a later custom font size override an earlier one", () => {
    expect(cn("text-body", "text-small")).toBe("text-small");
  });
});

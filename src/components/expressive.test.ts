import { describe, expect, it } from "vitest";

import { cookiePath } from "./expressive";

describe("cookiePath", () => {
  it("draws a closed outline inside the 100x100 box", () => {
    const path = cookiePath(9, 0.12);
    expect(path.startsWith("M")).toBe(true);
    expect(path.endsWith("Z")).toBe(true);
    const numbers = path.match(/-?\d+(\.\d+)?/g)!.map(Number);
    expect(numbers.length).toBe(720);
    expect(Math.min(...numbers)).toBeGreaterThanOrEqual(0);
    expect(Math.max(...numbers)).toBeLessThanOrEqual(100);
  });

  it("ripples between the outer radius and the scallop depth", () => {
    const radii = [];
    const numbers = cookiePath(9, 0.12).match(/-?\d+(\.\d+)?/g)!.map(Number);
    for (let index = 0; index < numbers.length; index += 2) {
      radii.push(Math.hypot(numbers[index] - 50, numbers[index + 1] - 50));
    }
    expect(Math.max(...radii)).toBeCloseTo(50, 1);
    expect(Math.min(...radii)).toBeCloseTo(44, 1);
  });
});

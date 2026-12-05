import { expect, it } from "vitest";

import { appendLogLines, EMPTY_LOG_BUFFER, LOG_BLOCK_SIZE } from "./log-buffer";

it("keeps complete blocks stable and preserves every line for export", () => {
  const initial = Array.from({ length: LOG_BLOCK_SIZE + 2 }, (_, index) => `line ${index}`);
  const first = appendLogLines(EMPTY_LOG_BUFFER, initial);
  const more = Array.from({ length: LOG_BLOCK_SIZE + 7 }, (_, index) => `new line ${index}`);
  const next = appendLogLines(first, more);

  expect(next.blocks[0]).toBe(first.blocks[0]);
  expect(first.blocks[1]).toEqual(initial.slice(LOG_BLOCK_SIZE));
  expect(next.blocks.map((block) => block.length)).toEqual([LOG_BLOCK_SIZE, LOG_BLOCK_SIZE, 9]);
  expect(next.blocks.flat()).toEqual([...initial, ...more]);
  expect(next.length).toBe(initial.length + more.length);
  expect(appendLogLines(next, [])).toBe(next);
  expect(EMPTY_LOG_BUFFER.length).toBe(0);
});

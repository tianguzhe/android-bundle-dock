export const LOG_BLOCK_SIZE = 128;

export type LogBuffer = {
  blocks: readonly (readonly string[])[];
  length: number;
};

export const EMPTY_LOG_BUFFER: LogBuffer = { blocks: [], length: 0 };

export function appendLogLines(previous: LogBuffer, lines: readonly string[]): LogBuffer {
  if (lines.length === 0) return previous;

  const blocks = previous.blocks.slice();
  const tail = blocks.at(-1);
  let offset = 0;
  if (tail && tail.length < LOG_BLOCK_SIZE) {
    offset = Math.min(lines.length, LOG_BLOCK_SIZE - tail.length);
    blocks[blocks.length - 1] = tail.concat(lines.slice(0, offset));
  }
  for (; offset < lines.length; offset += LOG_BLOCK_SIZE) {
    blocks.push(lines.slice(offset, offset + LOG_BLOCK_SIZE));
  }

  return { blocks, length: previous.length + lines.length };
}

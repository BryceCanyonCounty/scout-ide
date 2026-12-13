import type { ChangeDesc, Text } from '@codemirror/state';

export const MAX_BREAKPOINTS = 128;

/** Anchor to the first non-space character. Inserting a line above a statement should follow it. */
export function moveBreakpoints(lines: number[], before: Text, after: Text, changes: ChangeDesc) {
  const moved = new Set<number>();
  for (const number of lines) {
    if (number < 1 || number > before.lines || !Number.isInteger(number)) continue;
    const line = before.line(number);
    const anchor = line.from + Math.max(0, line.text.search(/\S/));
    let position = changes.mapPos(anchor, 1);
    let removed = false;
    changes.iterChangedRanges((from, to, nextFrom, nextTo) => {
      if (from > anchor || to <= anchor) return;
      if (
        from <= line.from &&
        (to > line.to || (to === line.to && line.number === before.lines)) &&
        nextFrom === nextTo
      )
        removed = true;
      else if (from === anchor && to <= line.to) position = nextFrom;
    });
    if (!removed) moved.add(after.lineAt(position).number);
  }
  return [...moved].sort((a, b) => a - b);
}

export function restoredBreakpoints(saved: unknown, content: string) {
  if (!Array.isArray(saved)) return [];
  const count = content.split('\n').length;
  const lines = saved.filter((n): n is number => Number.isInteger(n) && n > 0 && n <= count);
  return [...new Set(lines)].sort((a, b) => a - b).slice(0, MAX_BREAKPOINTS);
}

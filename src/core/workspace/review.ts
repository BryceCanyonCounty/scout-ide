import type { InjectionKey } from 'vue';
import { diffLines } from 'diff';
import type { CheckpointSummary, FileEdit } from '@/composables/useBackend';

export type ReviewGuard = {
  automatic?: boolean
  proof?:import('@/core/agent/quote').Proof
  recheck?:(edits: FileEdit[])=>Promise<import('@/core/agent/recheck').ReviewResult>
  verify:()=>Promise<boolean>
}
export type Review = (edits: FileEdit[], root: string, source: string, guard?:ReviewGuard) => Promise<CheckpointSummary[]>;
export const reviewKey: InjectionKey<Review> = Symbol('Review planned changes');
export interface Hunk {
  line: number;
  before: string;
  after: string;
  selected: boolean;
}
export interface Change {
  edit: FileEdit;
  parts: (string | Hunk)[];
  hunks: Hunk[];
}

export function plan(edit: FileEdit): Change {
  const parts: Change['parts'] = [];
  const hunks: Hunk[] = [];
  let line = 1;
  let current: Hunk | undefined;
  const chunks = diffLines(edit.expected ?? '', edit.content, { maxEditLength: 1200 });
  if (!chunks || edit.expected == null) {
    const all = { line, before: edit.expected ?? '', after: edit.content, selected: true };
    return { edit, parts: [all], hunks: [all] };
  }
  for (const c of chunks) {
    if (!c.added && !c.removed) {
      current = undefined;
      parts.push(c.value);
    } else {
      if (!current) {
        current = { line, before: '', after: '', selected: true };
        hunks.push(current);
        parts.push(current);
      }
      if (c.added) current.after += c.value;
      else current.before += c.value;
    }
    if (!c.added) line += c.count;
  }
  return { edit, parts, hunks };
}

export function selectedEdits(changes: Change[]): FileEdit[] {
  return changes
    .filter((c) => c.hunks.some((h) => h.selected))
    .map(({ edit, parts }) => ({
      ...edit,
      content: parts.map((h) => (typeof h === 'string' ? h : h.selected ? h.after : h.before)).join(''),
    }))
    .filter((e) => e.expected !== e.content);
}

interface Point {
  line: number;
  character: number;
}
export interface Location {
  path: string;
  range: { start: Point; end: Point };
  text: string | null;
}

export function renameEdits(
  path: string,
  expected: string,
  locations: Location[],
  from: string,
  to: string
): FileEdit {
  const lines = expected.split('\n');
  const offsets: number[] = [];
  let offset = 0;
  for (const line of lines) {
    offsets.push(offset);
    offset += line.length + 1;
  }
  let content = expected;
  let prev = expected.length;
  for (const {
    range: { start: a, end: b },
    text,
  } of [...locations].sort(
    (x, y) => y.range.start.line - x.range.start.line || y.range.start.character - x.range.start.character
  )) {
    const start = offsets[a.line] + a.character;
    const end = offsets[b.line] + b.character;
    if (
      a.line !== b.line ||
      a.character < 0 ||
      end > prev ||
      !from ||
      text !== to ||
      lines[a.line]?.slice(a.character, b.character) !== from ||
      expected.slice(start, end) !== from
    ) {
      throw new Error('LuaLS returned an unexpected or stale edit. Refresh the workspace and retry.');
    }
    content = content.slice(0, start) + to + content.slice(end);
    prev = start;
  }
  return { path, expected, content };
}

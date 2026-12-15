import type { CheckpointSummary } from '@/composables/useBackend';

const time = new Intl.DateTimeFormat(undefined, { hour: 'numeric', minute: '2-digit' });
const date = new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric', year: 'numeric' });

export function historyTime(value: string) {
  const when = new Date(value);
  if (Number.isNaN(when.getTime())) return 'Earlier';
  const now = new Date();
  if (when.toDateString() === now.toDateString()) return 'Today · ' + time.format(when);
  now.setDate(now.getDate() - 1);
  if (when.toDateString() === now.toDateString()) return 'Yesterday · ' + time.format(when);
  return date.format(when) + ' · ' + time.format(when);
}

const sources = new Map([
  ['edit_file', 'Scout'], ['write_file', 'Scout'], ['review', 'Scout'],
  ['editor', 'Editor'], ['studio', 'Studio'], ['rename', 'Rename'], ['plugin', 'Plugin'],
]);

export function checkpointRows(items: CheckpointSummary[], root: string | null) {
  const prefix = root ? root.replaceAll('\\', '/').replace(/\/+$/, '') + '/' : '';
  const windows = /^(?:[a-z]:|\/\/)/i.test(prefix);
  const key = windows ? prefix.toLowerCase() : prefix;
  return items.flatMap(cp => {
    const path = cp.path.replaceAll('\\', '/');
    if (cp.undone || !(windows ? path.toLowerCase() : path).startsWith(key)) return [];
    const relative = path.slice(prefix.length);
    const split = relative.lastIndexOf('/');
    return [{ cp, source: sources.get(cp.tool) ?? cp.tool, name: relative.slice(split + 1),
      folder: split < 0 ? '' : relative.slice(0, split), relative }];
  });
}

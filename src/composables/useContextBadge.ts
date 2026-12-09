/**
 * Short, human badges for where a script runs. This is the one set of badges for the whole app:
 * the file tree, the tabs, the file picker and the Logic builder all read from here.
 *
 * cl_ / sv_ / sh_ are the prefixes every RedM / FiveM dev already reads, so the badges use those
 * instead of truncating the word (which gave us "CLI" and "SHA" — both of which mean something else).
 */
const CONTEXT_BADGES: Record<string, { short: string; title: string }> = {
  client: { short: 'CL', title: 'Client script' },
  server: { short: 'SV', title: 'Server script' },
  shared: { short: 'SH', title: 'Shared script' },
  manifest: { short: 'FX', title: 'Resource manifest' },
  nui: { short: 'UI', title: 'Interface file' },
  sql: { short: 'SQL', title: 'SQL file' },
  config: { short: 'CFG', title: 'Config file' },
  stream: { short: 'STR', title: 'Streamed asset' },
  image: { short: 'IMG', title: 'Image' },
};

export function ctxShort(context: string): string {
  return CONTEXT_BADGES[context]?.short ?? context.slice(0, 2).toUpperCase();
}

export function ctxTitle(context: string): string {
  return CONTEXT_BADGES[context]?.title ?? context;
}

/** True when this context has a badge of its own (unknown file types get no badge). */
export function hasCtxBadge(context: string | null | undefined): context is string {
  return Boolean(context && CONTEXT_BADGES[context]);
}

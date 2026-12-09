/**
 * Short, human badges for where a script runs.
 *
 * cl_ / sv_ / sh_ are the prefixes every RedM / FiveM dev already reads, so the badges use those
 * instead of truncating the word (which gave us "CLI" and "SHA" — both of which mean something else).
 */
const CONTEXT_BADGES: Record<string, { short: string; title: string }> = {
  client: { short: 'CL', title: 'Client script' },
  server: { short: 'SV', title: 'Server script' },
  shared: { short: 'SH', title: 'Shared script' },
  manifest: { short: 'FX', title: 'Resource manifest' },
  nui: { short: 'UI', title: 'NUI (in-game interface) file' },
  sql: { short: 'SQL', title: 'SQL file' },
  config: { short: 'CFG', title: 'Config file' },
  stream: { short: 'STR', title: 'Streamed asset' },
};

export function ctxShort(context: string): string {
  return CONTEXT_BADGES[context]?.short ?? context.slice(0, 2).toUpperCase();
}

export function ctxTitle(context: string): string {
  return CONTEXT_BADGES[context]?.title ?? context;
}

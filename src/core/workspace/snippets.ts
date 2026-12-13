import builtin from '../../../packages/framework-packs/redm-frameworks.json';

export interface Pack {
  id: string;
  name: string;
  snippets: { title: string; context: string; code: string }[];
  versions?: string[];
}

function text(value: unknown, limit: number) {
  if (typeof value !== 'string' || !value.trim() || value.length > limit) throw Error('Invalid pack text.');
  return value;
}

/** Pack data is only displayed and inserted as text. No package code runs during import. */
export function readPack(raw: string): Pack[] {
  if (raw.length > 512 * 1024) throw Error('The pack exceeds 512 KiB.');
  const data = JSON.parse(raw);
  if (!/^1\.\d+\.\d+$/.test(data?.version) || !Array.isArray(data.frameworks) || data.frameworks.length > 32)
    throw Error('Expected a version 1 framework pack.');
  const seen = new Set<string>();
  return data.frameworks.map((entry: Record<string, unknown>) => {
    const id = text(entry.id, 64);
    if (seen.has(id) || !/^[a-z0-9_-]+$/.test(id)) throw Error('Invalid or duplicate framework ID.');
    seen.add(id);
    const versions = entry.versions ?? [];
    if (!Array.isArray(versions) || versions.some((v) => typeof v !== 'string' || !/^\d+(\.\d+)*$/.test(v)))
      throw Error('Invalid supported versions.');
    if (!Array.isArray(entry.snippets) || !entry.snippets.length || entry.snippets.length > 100)
      throw Error('Supply 1 to 100 snippets per framework.');
    const titles = new Set<string>();
    const snippets = entry.snippets.map((s) => {
      const title = text(s.title, 100);
      const context = text(s.context, 16);
      if (titles.has(title) || !['client', 'server', 'shared', 'manifest'].includes(context))
        throw Error('Duplicate title or unknown snippet context.');
      titles.add(title);
      return { title, context, code: text(s.code, 32768) };
    });
    return { id, name: text(entry.name, 100), versions, snippets };
  });
}
export const builtInPacks: Pack[] = builtin.frameworks;
export function compatible(pack: Pack, version?: string | null) {
  return (
    !version ||
    !pack.versions?.length ||
    pack.versions.some((v) => version === v || version.startsWith(v + '.'))
  );
}

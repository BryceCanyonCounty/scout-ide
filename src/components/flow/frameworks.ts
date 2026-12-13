/** Public metadata shared by the graph validator, manifest builder and importer. */
export const adapters = {
  feather: { dependency: 'feather-core', character: true },
  vorp: { dependency: 'vorp_core', character: true },
  rsg: { dependency: 'rsg-core', character: true },
  bcc: { dependency: 'bcc-utils', character: false },
  standalone: { dependency: null, character: false },
} as const;
export type Framework = keyof typeof adapters;
export function isFramework(value: unknown): value is Framework {
  return typeof value === 'string' && Object.hasOwn(adapters, value);
}

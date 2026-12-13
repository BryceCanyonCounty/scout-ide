import { expect, it } from 'vitest';
import builtin from '../../../packages/framework-packs/redm-frameworks.json';
import example from '../../../packages/framework-packs/example.json';
import { compatible, readPack } from './snippets';

it('accepts the shipped library and the public pack example', () => {
  expect(readPack(JSON.stringify(builtin))).toHaveLength(builtin.frameworks.length);
  const [pack] = readPack(JSON.stringify(example));
  expect(compatible(pack, '2.1.7')).toBe(true);
  expect(compatible(pack, '2.10')).toBe(false);
});
it('refuses unsupported pack versions and duplicate IDs', () => {
  expect(() => readPack(JSON.stringify({ ...example, version: '2.0.0' }))).toThrow();
  expect(() =>
    readPack(JSON.stringify({ ...example, frameworks: [...example.frameworks, ...example.frameworks] }))
  ).toThrow();
});

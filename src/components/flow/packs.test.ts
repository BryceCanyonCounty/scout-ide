import { expect, it } from 'vitest';
import { FLOW_TEMPLATES, compileFlowGraph } from './flowModel';
import { parseTemplate, exportTemplate } from './packs';

it.each(FLOW_TEMPLATES)('round-trips $label with identical emitted Lua', (t) => {
  const { nodes, edges } = t.build();
  const tpl = parseTemplate(exportTemplate(t.label, nodes, edges, 'feather', 'oxmysql'));
  expect(compileFlowGraph(tpl.nodes, tpl.edges, tpl.framework, tpl.driver, 'shop')).toEqual(
    compileFlowGraph(nodes, edges, 'feather', 'oxmysql', 'shop')
  );
});
it('rejects invalid templates, unsupported targets, bad wiring and source paths', () => {
  const data = {
    version: 1,
    framework: 'feather',
    driver: 'oxmysql',
    label: 'demo',
    ...FLOW_TEMPLATES[0].build(),
  };
  for (const key of ['__proto__', 'invalid', 'standalone'])
    expect(() => parseTemplate(JSON.stringify({ ...data, framework: key }))).toThrow();
  expect(() => parseTemplate(JSON.stringify({ ...data, edges: [] }))).toThrow();
  Object.assign(data.nodes[0], { source: { filePath: 'file.lua' } });
  expect(() => parseTemplate(JSON.stringify(data))).toThrow();
});

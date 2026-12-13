import { describe, it, expect } from 'vitest';
import {
  compileFlowGraph,
  createFlowNode,
  missingTemplateTables,
  FLOW_TEMPLATES,
  type FlowNode,
} from './flowModel';

const chain = (nodes: FlowNode[]) =>
  nodes.slice(1).map((n, i) => ({ id: String(i), from: nodes[i].id, to: n.id }));
describe('executable flows', () => {
  it.each(FLOW_TEMPLATES)('orders $label using wires, even when the nodes are reversed', (t) => {
    const { nodes, edges } = t.build();
    const build = () => compileFlowGraph(nodes, edges, 'feather', 'oxmysql', 'shop');
    const output = build();
    expect(output.issues).toEqual([]);
    expect(output.serverLua).toContain('RegisterNetEvent');
    nodes.reverse();
    expect(build()).toEqual(output);
  });
  it.each(FLOW_TEMPLATES)('supplies the $label schema once, preserving customizations', (t) => {
    const { nodes } = t.build();
    const tables = missingTemplateTables(nodes, []);
    expect(tables.map((t) => t.name)).toEqual(
      nodes.filter((n) => n.kind.startsWith('db_')).map((n) => n.config.table)
    );
    tables[0].columns.length = 0;
    expect(missingTemplateTables(nodes, tables)).toEqual([]);
    expect(missingTemplateTables(nodes, [])[0].columns.length).toBeGreaterThan(0);
  });
  it('records the price and item configured on the server', () => {
    const { nodes, edges } = FLOW_TEMPLATES[0].build();
    nodes.find((n) => n.kind === 'fw_money')!.config.amount = '12.50';
    nodes.find((n) => n.kind === 'fw_item')!.config.item = 'bread';
    const { serverLua } = compileFlowGraph(nodes, edges, 'rsg', 'oxmysql', 'shop');
    expect(serverLua).toContain("{ charId, 'bread', 12.5 }");
    expect(serverLua).not.toContain('data.price');
  });
  it('cannot charge for a disconnected purchase', () => {
    const flow = FLOW_TEMPLATES[0].build();
    const output = compileFlowGraph(flow.nodes, [], 'feather', 'oxmysql', 'shop');
    expect(output.issues.length).toBeGreaterThan(0);
    expect(output.serverLua).not.toContain(':Transfer(');
  });
  it('rejects cycles and unsupported money operations', () => {
    const nodes = [createFlowNode('trigger_nui'), createFlowNode('fw_money'), createFlowNode('fw_item')];
    const edges = chain(nodes);
    expect(compileFlowGraph(nodes, edges, 'standalone', 'oxmysql', 'demo').issues).toHaveLength(2);
    edges.push({ id: 'cycle', from: nodes[2].id, to: nodes[1].id });
    expect(compileFlowGraph(nodes, edges, 'feather', 'oxmysql', 'demo').issues.length).toBeGreaterThan(0);
  });
  it('branches on database results and bounds loops', () => {
    const nodes = [
      createFlowNode('trigger_command'),
      createFlowNode('db_select'),
      createFlowNode('if_rows'),
      createFlowNode('repeat_action'),
      createFlowNode('act_notify'),
    ];
    const empty = createFlowNode('act_nui');
    const edges = [...chain(nodes), { id: 'empty', from: nodes[2].id, to: empty.id }];
    const build = () => compileFlowGraph([...nodes, empty], edges, 'standalone', 'oxmysql', 'demo');
    expect(build().issues).toEqual([]);
    expect(build().serverLua).toContain('== false');
    expect(build().serverLua).not.toContain('feather-core');
    expect(build().clientLua).toContain('for _ = 1, 2 do');
    nodes[3].config.count = '0';
    expect(build().issues).toHaveLength(1);
  });
});

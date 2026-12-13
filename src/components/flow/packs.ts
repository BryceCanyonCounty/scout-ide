import {isDriver, type DbDriver} from '@/core/studio/drivers'
import { createFlowNode, FLOW_NODE_CATALOG, type FlowEdge, type FlowNode } from './flowModel';
import { isFramework, type Framework } from './frameworks';
import { planGraph } from './graph';

interface Template {
  version: 1;
  label: string;
  framework: Framework;
  driver: DbDriver;
  nodes: FlowNode[];
  edges: FlowEdge[];
}
function record(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw Error('Expected an object.');
  return value as Record<string, unknown>;
}
function id(key: unknown): string {
  if (typeof key !== 'string' || !/^[\w-]{1,80}$/.test(key)) throw Error('Invalid ID.');
  return key;
}
export function parseTemplate(raw: string): Template {
  if (raw.length > 512 * 1024) throw Error('Template exceeds 512 KiB.');
  const { version, label, framework, driver, nodes, edges } = record(JSON.parse(raw));
  if (
    version !== 1 ||
    typeof label !== 'string' ||
    !label.trim() ||
    label.length > 100 ||
    !isFramework(framework) ||
    !isDriver(driver) ||
    !Array.isArray(nodes) ||
    !nodes.length ||
    nodes.length > 256 ||
    !Array.isArray(edges) ||
    edges.length > 512
  )
    throw Error('Invalid Scout Flow template.');
  const steps = nodes.map((item) => {
    const n = record(item);
    const kind = FLOW_NODE_CATALOG.find((x) => x.kind === n.kind);
    if (
      !kind ||
      'source' in n ||
      typeof n.x !== 'number' ||
      typeof n.y !== 'number' ||
      !Number.isFinite(n.x + n.y) ||
      Math.max(Math.abs(n.x), Math.abs(n.y)) > 100000
    )
      throw Error('Invalid step. Only generated steps are portable.');
    const config = record(n.config);
    const node = createFlowNode(kind.kind, n.x, n.y);
    node.id = id(n.id);
    for (const [field, value] of Object.entries(config)) {
      if (!Object.hasOwn(kind.defaultConfig, field) || typeof value !== 'string' || value.length > 2048)
        throw Error('Unexpected step setting.');
      node.config[field] = value;
    }
    return node;
  });
  const wires = edges.map((item) => {
    const e = record(item);
    if(e.branch!==undefined&&e.branch!=='rows'&&e.branch!=='empty')throw Error('Choose a valid branch.')
    return { id: id(e.id), from: id(e.from), to: id(e.to),branch:e.branch as FlowEdge['branch'] };
  });
  const { issues } = planGraph(steps, wires, framework);
  if (issues.length) throw Error(issues.map((i) => i.message).join(' '));
  return { version, label, framework, driver, nodes: steps, edges: wires };
}
export function exportTemplate(
  label: string,
  nodes: FlowNode[],
  edges: FlowEdge[],
  framework: Framework,
  driver: string
) {
  if (nodes.some((n) => 'source' in n && n.source))
    throw Error('Source-linked steps stay in this workspace. Only generated flows can be shared.');
  const data = {
    version: 1,
    label,
    framework,
    driver,
    nodes: nodes.map(({ id, kind, x, y, config }) => ({
      id,
      kind,
      x,
      y,
      config: Object.fromEntries(Object.entries(config).map(([k, v]) => [k, String(v)])),
    })),
    edges: edges.map(({ id, from, to, branch }) => ({ id, from, to, branch })),
  };
  const json = JSON.stringify(data, null, 2);
  parseTemplate(json);
  return json;
}

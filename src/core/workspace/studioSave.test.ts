import { expect, it, vi } from 'vitest';
import {
  bindExistingResource,
  includeNui,
  resetStudioParts,
  scoutManifestPatch,
  includeFlowSql,
} from '@/composables/useResourceProject';
import { nuiDesignWidgets, createDefaultWidget } from '@/components/nui/nuiDesignerModel'
import { mapFeatures } from '@/components/map/mapStudioModel';
import { flowNodes, createFlowNode } from '@/components/flow/flowModel';
import { replaceSnippet, saveDesign } from './studioSave';

it('cancels a mixed source and generated save without changing files or anchors', async () => {
  bindExistingResource({ name: 'demo', path: 'C:/demo', dependencies: ['feather-core'] });
  resetStudioParts();
  includeFlowSql.value = true;
  flowNodes.value = [createFlowNode('trigger_command')];
  const rawSnippet = 'vector3(1, 2, 3)';
  mapFeatures.value = [
    {
      kind: 'blip',
      color: 'red',
      id: 'p',
      x: 5,
      y: 2,
      z: 3,
      heading: 0,
      label: 'test',
      sprite: 'blip_saloon',
      source: { filePath: 'C:/demo/hand.lua', fileName: 'hand.lua', startLine: 1, endLine: 1, rawSnippet },
    },
  ];
  const commit = vi.fn();
  const approve = vi.fn(async () => false);
  expect(
    await saveDesign('C:/demo', '/', {
      read: async (p) => (p.endsWith('hand.lua') ? rawSnippet : p.endsWith('fxmanifest.lua') ? "game 'rdr3'" : 'manual'),
      dirty: () => false,
      commit,
      approve,
    })
  ).toBeNull();
  expect(approve).toHaveBeenCalled();
  expect(commit).not.toHaveBeenCalled();
  expect(mapFeatures.value[0].source?.rawSnippet).toBe(rawSnippet);
});
it('updates the intended occurrence and rejects ambiguous snippets', () => {
  expect(replaceSnippet('abc\nabc', 'abc', 'xyz', 2)).toBe('abc\nxyz');
  expect(() => replaceSnippet('abc abc', 'abc', 'xyz', 1)).toThrow();
});
it('wires NUI even after an earlier Studio save without it', () => {
  nuiDesignWidgets.value=[createDefaultWidget('button')]
  includeNui.value = false;
  const initial = scoutManifestPatch("game 'rdr3'")!;
  includeNui.value = true;
  const updated = scoutManifestPatch(initial)!;
  expect(updated).toContain("ui_page 'scout/index.html'");
  expect(updated.match(/client_script /g)).toHaveLength(1);
  expect(scoutManifestPatch(updated)).toBeNull();
});

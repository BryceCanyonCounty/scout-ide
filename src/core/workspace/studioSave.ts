import {changedMapFields, patchMapFile} from '@/core/studio/mapChanges';
import { revision, indexLiterals } from '@/core/studio/literals';
import { patchLogicSources, type SourcedFlowNode } from '@/components/flow/luaFlowImport';
import { flowNodes } from '@/components/flow/flowModel';
import {
  formatSingleFeatureForCode,
  mapFeatures,
  mapStudioState,
  type MapFeature,
} from '@/components/map/mapStudioModel';
import {
  designConflict,
  scanCoverage,
  generatedChanged,
  resourceIsExisting,
  plannedResourceWrites,
  scoutManifestPatch,
  changedOutsideStudio,
  exportStudioDesign,
  STUDIO_DESIGN_PATH,
  filesSignature,
  assembledFiles,
  markResourceSaved,
} from '@/composables/useResourceProject';
import type { FileEdit } from '@/composables/useBackend';
import { keyOf } from '@/core/editor/documents';

export function replaceSnippet(text: string, raw: string, replacement: string, line: number) {
  const first = text.indexOf(raw);
  if (!raw || first < 0) throw new Error('Source changed. Import the map again before saving.');
  let index = first;
  if (text.indexOf(raw, first + 1) >= 0) {
    const start = text
      .split('\n')
      .slice(0, line - 1)
      .reduce((at, row) => at + row.length + 1, 0);
    index = text.indexOf(raw, start);
    const next = text.indexOf('\n', start);
    const end = next < 0 ? text.length : next;
    const duplicate = text.indexOf(raw, index + 1);
    if (index < 0 || index >= end || (duplicate !== -1 && duplicate < end)) {
      throw new Error('Multiple matching map entries. Reimport the file to identify this position.');
    }
  }
  return text.slice(0, index) + replacement + text.slice(index + raw.length);
}

interface StudioIO {
  read(path: string): Promise<string | null>;
  dirty(path: string): boolean;
  approve(paths: string[]): Promise<boolean>;
  preview?(edits: FileEdit[]): Promise<boolean>;
  verifyWrites?: boolean;
  commit(edits: FileEdit[]): Promise<unknown>;
}

export async function saveDesign(base: string, sep: string, io: StudioIO) {
  const coverage=scanCoverage.value;
  if (coverage.active) throw new Error('Wait for Studio to finish reading the script before saving.');
  const signature = filesSignature.value;
  const features: MapFeature[] = JSON.parse(JSON.stringify(mapFeatures.value));
  const nodes: SourcedFlowNode[] = JSON.parse(JSON.stringify(flowNodes.value));
  const pending = new Map<string, FileEdit>();
  const conflicts: string[] = [];
  const relative = (p: string) => p.slice(base.length + 1).replace(/\\/g, '/');
  async function load(path: string, required = true) {
    const key = keyOf(path);
    if (!key.startsWith(keyOf(base).replace(/\/+$/, '') + '/') || key.split('/').includes('..'))
      throw new Error(`The source is outside this resource. Open ${path} directly.`);
    if (io.dirty(path)) throw new Error(`Save your open changes to ${relative(path)} first.`);
    let item = pending.get(key);
    if (!item) {
      const expected = await io.read(path);
      if (required && expected === null) throw new Error(`Missing file ${path}`);
      item = { path, content: expected ?? '', expected };
      pending.set(key, item);
    }
    return item;
  }
  const logic = await patchLogicSources(nodes, async (path) => (await load(path)).content);
  if (logic.skipped.length) throw new Error(`Review these steps before saving. ${logic.skipped.join(', ')}`);
  for (const [path, text] of logic.files) (await load(path)).content = text;
  const changedFiles=new Set<string>();
  for(const f of features){
    const src=f.source;
    if(!src) continue;
    if(src.baseline){
      if(changedMapFields(f).length || logic.files.has(src.filePath))changedFiles.add(src.filePath);
    }else{
      // Legacy drafts lack field ownership. Never overwrite an unknown snippet.
      const edit=await load(src.filePath);
      if(!edit.content.includes(src.rawSnippet)) throw new Error('Map source has changed. Reopen the resource.');
      if(!src.rawSnippet.match(/^vec(?:tor)?[34]\s*\(/)) throw new Error('Reimport this location to update it safely.');
      const replacement=formatSingleFeatureForCode(f,mapStudioState.codeFormat,{keepSourcePrefix:true});
      edit.content=replaceSnippet(edit.content,src.rawSnippet,replacement,src.startLine);
      src.rawSnippet=replacement;
    }
  }
  for(const path of changedFiles){
    const edit=await load(path);
    edit.content=patchMapFile(features.filter(f=>f.source?.filePath===path),edit.expected!,edit.content);
    for(const node of nodes){
      if(node.source?.filePath===path)node.source.revision=revision(edit.content);
      for(const a of Object.values(node.source?.anchors??{})){
        if(a.filePath!==path)continue;
        a.revision=revision(edit.content);
        if(a.reference){
          const fresh=indexLiterals(edit.content).fields.get(a.reference);
          if(!fresh || fresh.raw!==a.value) throw new Error(`Cannot confirm ${a.reference} after editing the map.`);
          a.offset=fresh.offset;
        }
      }
    }
  }
  const onlySources = resourceIsExisting.value && !generatedChanged.value;
  const writes = onlySources ? [] : plannedResourceWrites(base, sep);
  if (writes.length && (coverage.designIssue || coverage.failure))
    throw new Error((coverage.designIssue || coverage.failure) + ' Reopen the script before saving generated files.');
  if (writes.length && assembledFiles.value.errors.length)
    throw new Error(assembledFiles.value.errors.join('\n'));
  for (const w of writes) {
    if (pending.has(keyOf(w.path)))
      throw new Error(`Both source and generator changed ${relative(w.path)}. Review it in Code.`);
    const edit = await load(w.path, false);
    if (edit.expected !== null && changedOutsideStudio(relative(w.path), edit.expected, w.content))
      conflicts.push(relative(w.path));
    edit.content = w.content;
  }
  if (writes.length && resourceIsExisting.value) {
    const manifest = await load([base, 'fxmanifest.lua'].join(sep));
    manifest.content = scoutManifestPatch(manifest.content,true) ?? manifest.content;
  }
  const generated = writes.map((w) => ({ rel: relative(w.path), content: w.content }));
  if (writes.length) {
    const design = await load([base, ...STUDIO_DESIGN_PATH].join(sep), false);
    design.content = exportStudioDesign(generated, false, { features, nodes });
    if (design.expected !== design.content && designConflict(design.expected))
      conflicts.push(relative(design.path));
  }
  if (conflicts.length && !(await io.approve(conflicts))) return null;
  const edits = [...pending.values()].filter((e) => e.expected !== e.content);
  if (edits.length && io.preview && !(await io.preview(edits))) return null;
  if (signature !== filesSignature.value || edits.some((e) => io.dirty(e.path))) {
    throw new Error('The design or an open file changed while saving. Please save again.');
  }
  if (edits.length) await io.commit(edits);
  if(io.verifyWrites) {
    for(const e of edits) {
      if((await io.read(e.path))!==e.content)throw new Error(`${relative(e.path)} changed after writing. Check the file or restore the previous version from History.`);
    }
  }
  if (signature === filesSignature.value) {
    mapFeatures.value = features;
    flowNodes.value = nodes;
    if (writes.length) exportStudioDesign(generated);
    markResourceSaved(base);
  }
  return edits.map((e) => e.path);
}

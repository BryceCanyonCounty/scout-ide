import { beforeEach, describe, expect, it } from 'vitest';
import { mapFeatures, type MapFeature } from '@/components/map/mapStudioModel';
import { nuiDesignWidgets, createDefaultWidget } from '@/components/nui/nuiDesignerModel'
import { flowStudioState, sqlTables, DEFAULT_SQL_TABLES } from '@/components/flow/flowModel';
import {
  assembledFiles,
  author,
  changedOutsideStudio,
  bindExistingResource, markStudioClean, studioDraft, recoverStudioDraft,
  designConflict, isGeneratedFile, managedStudioFiles, hasUnsavedChanges,
  description,
  exportStudioDesign,
  framework,
  importStudioDesign,
  includeFlowSql,
  includeMap,
  includeNui,
  inferFramework,
  partCode,
  resetStudioParts,
  resourceName,
  scoutManifestPatch,
  textFingerprint,
} from './useResourceProject';

const BLIP_CODE = '0x554D9D53F696D002';
const ZONES_NOTE = '-- Zones drawn in Resource Studio are in Config.Locations';

const blip = (extra: Partial<MapFeature> = {}): MapFeature =>
  ({ id: 'b1', kind: 'blip', label: "Doc's Office", sprite: 'blip_doctor', color: '', x: -1.5, y: 2, z: 3, heading: 90, ...extra }) as MapFeature;
const circle: MapFeature = { id: 'c1', kind: 'circle', name: 'well', color: '', x: 1, y: 2, z: 3, radius: 4, debugPoly: false };
const fromFile = { filePath: 'C:/res/client.lua', fileName: 'client.lua', startLine: 1, endLine: 1, rawSnippet: 'vector3(1, 2, 3)' };

beforeEach(() => {
  resetStudioParts();
  resourceName.value = 'my_res';
  author.value = 'Scout';
  description.value = 'Test resource';
  framework.value = 'feather';
  flowStudioState.dbDriver = 'oxmysql';
  includeMap.value = true;
  includeFlowSql.value = true;
  includeNui.value = true;
});

describe('partCode("map")', () => {
  it('says so when there is nothing on the map', () => {
    expect(partCode('map')).toEqual({
      file: 'config.lua · Config.Locations',
      code: '-- No map features yet. Place a blip or draw a zone on the map.',
    });
  });

  it('writes no code for items read from the resource\'s own files', () => {
    mapFeatures.value = [blip({ source: fromFile })];
    expect(partCode('map').code).toMatch(/^-- Everything on the map comes from your own code/);
  });

  it('shows zones and the zones note, and no blip code, when only zones are placed', () => {
    mapFeatures.value = [circle];
    const { file, code } = partCode('map');
    expect(file).toBe('config.lua · Config.Locations');
    expect(code).toContain("{ type = 'circle', name = 'well', coords = vector3(1.00, 2.00, 3.00), radius = 4.0 },");
    expect(code).toContain(ZONES_NOTE);
    expect(code).not.toContain(BLIP_CODE);
  });

  it('adds the blip code only when a blip is placed', () => {
    mapFeatures.value = [blip()];
    const { file, code } = partCode('map');
    expect(file).toBe('config.lua · Config.Locations, and the blip code in client/main.lua');
    expect(code).toContain(BLIP_CODE);
    expect(code).toContain("if DoesBlipExist(blip) then RemoveBlip(blip) end");
    expect(code).not.toContain(ZONES_NOTE);
  });

  it('does not count a placed ped or prop point as a blip', () => {
    mapFeatures.value = [blip({ role: 'ped' } as Partial<MapFeature>)];
    const { file, code } = partCode('map');
    expect(file).toBe('config.lua · Config.Locations');
    expect(code).not.toContain(BLIP_CODE);
  });
});

describe('assembledFiles', () => {
  it('writes each placed item into Config.Locations with escaped text and a corrected icon', () => {
    mapFeatures.value = [blip(), circle, blip({ id: 'b2', label: 'From file', source: fromFile })];
    const { configLua } = assembledFiles.value;
    expect(configLua).toContain('-- Map features synced from RDR3 World Map (2 items)');
    expect(configLua).toContain(
      "    { type = 'blip', label = 'Doc\\'s Office', sprite = 'blip_shop_doctor', coords = vector3(-1.50, 2.00, 3.00), heading = 90.0 },"
    );
    expect(configLua).not.toContain('From file');
  });

  it('adds the blip and zone sections to client/main.lua only for what was placed', () => {
    expect(assembledFiles.value.clientLua).not.toContain(BLIP_CODE);
    expect(assembledFiles.value.clientLua).not.toContain(ZONES_NOTE);

    mapFeatures.value = [blip(), circle];
    expect(assembledFiles.value.clientLua).toContain('-- [1/4] World Map Blips');
    expect(assembledFiles.value.clientLua).toContain(ZONES_NOTE);

    includeMap.value = false;
    expect(assembledFiles.value.clientLua).not.toContain(BLIP_CODE);
    expect(assembledFiles.value.clientLua).not.toContain(ZONES_NOTE);
  });

  it('lists the database library the resource uses in fxmanifest.lua', () => {
    expect(assembledFiles.value.fxmanifest).not.toContain('@oxmysql')
    sqlTables.value=structuredClone(DEFAULT_SQL_TABLES)
    expect(assembledFiles.value.fxmanifest).toContain("    '@oxmysql/lib/MySQL.lua',");
    expect(assembledFiles.value.fxmanifest).toContain("    'oxmysql',\n    'feather-core',");

    flowStudioState.dbDriver = 'feathersql';
    expect(assembledFiles.value.fxmanifest).not.toContain('@oxmysql');
    expect(assembledFiles.value.fxmanifest).toContain("    'feather-sql',");

    includeNui.value = false;
    expect(assembledFiles.value.fxmanifest).not.toContain('ui_page');
  });

  it('keeps a quote in the author or description from breaking fxmanifest.lua', () => {
    author.value = "O'Neil";
    description.value = "Jack's shop";
    const { fxmanifest } = assembledFiles.value;
    expect(fxmanifest).toContain("author 'O\\'Neil'");
    expect(fxmanifest).toContain("description 'Jack\\'s shop'");
  });

  it('cleans the resource name everywhere it is used', () => {
    resourceName.value = 'my shop!';
    expect(assembledFiles.value.res).toBe('my_shop_');
    expect(assembledFiles.value.configLua).toContain("Config.ResourceName = 'my_shop_'");
  });
});

describe('saved design', () => {
  it('restores a dirty Studio draft and preserves the previous on-disk baseline',()=>{
    bindExistingResource({name:'demo',path:'C:/demo',dependencies:[]});
    const disk=exportStudioDesign([{rel:'scout/client.lua',content:'original'}]);
    markStudioClean();
    expect(studioDraft()).toBeUndefined();
    author.value='draft';
    const draft=studioDraft()!;
    author.value='temporary';
    expect(recoverStudioDraft(draft)).toBe(true);
    expect(hasUnsavedChanges.value).toBe(true);
    expect(author.value).toBe('draft');
    expect(designConflict(disk)).toBe(false);
    expect(designConflict(disk+' ')).toBe(true);
    expect(isGeneratedFile('C:\\demo\\scout\\client.lua')).toBe(true);
    expect(isGeneratedFile('C:\\demo_2\\scout\\client.lua')).toBe(false);
  });
  it('only compares known generated files in the saved layout, even for imported designs', () => {
    bindExistingResource({name:'demo',path:'C:\\mods\\demo',dependencies:[]});
    const written = [
      'scout/config.lua', 'server/main.lua', '../other.lua', 'scout/../private.txt',
      'C:/other.lua', 'scout/custom.lua',
    ].map(rel => ({rel,content:'one\r\ntwo'}));
    const design = exportStudioDesign(written);
    expect(importStudioDesign(design)).toBe(true);
    expect(managedStudioFiles.value).toEqual([{
      rel:'scout/config.lua',path:'C:\\mods\\demo\\scout\\config.lua',fingerprint:textFingerprint('one\ntwo'),
    }]);
    expect(isGeneratedFile('c:/mods/demo/scout/CONFIG.lua')).toBe(true);
    expect(isGeneratedFile('c:/mods/demo/scout/custom.lua')).toBe(false);
    expect(importStudioDesign(JSON.stringify({...JSON.parse(design),layout:'full'}))).toBe(true);
    expect(managedStudioFiles.value.map(f => f.rel)).toEqual(['server/main.lua']);
  });
  it('loads back what it saved', () => {
    mapFeatures.value = [circle];
    author.value = 'Someone';
    const text = exportStudioDesign([{ rel: 'client\\main.lua', content: 'print(1)' }]);
    resetStudioParts();
    author.value = 'Other';
    expect(importStudioDesign(text)).toBe(true);
    expect(mapFeatures.value).toEqual([circle]);
    expect(author.value).toBe('Someone');
  });

  it('changes nothing when the file is not a design it understands', () => {
    mapFeatures.value = [circle];
    expect(importStudioDesign('not json')).toBe(false);
    expect(importStudioDesign(JSON.stringify({ version: 2 }))).toBe(false);
    expect(importStudioDesign(JSON.stringify({ version: 1, logic: { nodes: 'x' } }))).toBe(false);
    expect(mapFeatures.value).toEqual([circle]);
  });

  it('notices a generated file that was edited by hand', () => {
    exportStudioDesign([{ rel: 'client/main.lua', content: 'print(1)\n' }]);
    // Line endings alone are not an edit.
    expect(changedOutsideStudio('client/main.lua', 'print(1)\r\n', 'print(2)\n')).toBe(false);
    expect(changedOutsideStudio('client\\main.lua', 'print(1) -- mine\n', 'print(2)\n')).toBe(true);
    // Same text as the new file: nothing to lose.
    expect(changedOutsideStudio('other.lua', 'x', 'x')).toBe(false);
    expect(textFingerprint('a\r\nb')).toBe(textFingerprint('a\nb'));
  });
});

describe('existing resources', () => {
  it('adds the Scout manifest lines once', () => {
    expect(scoutManifestPatch("game 'rdr3'")).not.toContain('ui_page')
    nuiDesignWidgets.value=[createDefaultWidget('button')]
    const patched = scoutManifestPatch("fx_version 'cerulean'\n\n");
    expect(patched).toContain("client_script 'scout/client.lua'");
    expect(patched).toContain("ui_page 'scout/index.html'");
    expect(scoutManifestPatch(patched!)).toBeNull();
    expect(scoutManifestPatch("ui_page 'html/index.html'")).not.toContain("ui_page 'scout/index.html'");
  });

  it.each([
    [['feather-core', 'oxmysql'], 'feather'],
    [['vorp_core'], 'vorp'],
    [['rsg-core'], 'rsg'],
    [['bcc-utils'], 'bcc'],
    [['oxmysql'], 'standalone'],
  ] as const)('reads the framework from dependencies %j', (deps, fw) => {
    expect(inferFramework([...deps])).toBe(fw);
  });
});

import { beforeEach, describe, expect, it } from 'vitest';
import {
  blankLuaComments,
  blipSpriteName,
  classifyPoint,
  computePolyMetrics,
  countSpatialFeaturesInLua,
  escapeLuaString,
  findUseSites,
  formatSingleFeatureForCode,
  getBoxCorners,
  isStudioOutputLua,
  luaIdentifier,
  luaTableKey,
  mapFeatures,
  mapRedoStack,
  mapUndoStack,
  parseSpatialFeaturesFromLua,
  redoMapEdit,
  sanitizeMapName,
  snapshotMapHistory,
  undoMapEdit,
  type BlipItem,
  type BoxZoneItem,
  type CircleZoneItem,
  type MapFeature,
  type PolyZoneItem,
} from './mapStudioModel';

/** -0 and 0 print the same in Lua; compare them as equal. */
const plain = (pts: Array<{ x: number; y: number }>) => pts.map((p) => ({ x: p.x + 0, y: p.y + 0 }));

describe('escapeLuaString', () => {
  it('escapes everything that could end or break a quoted Lua string', () => {
    expect(escapeLuaString(`it's "x" \\ a\nb\rc`)).toBe(`it\\'s \\"x\\" \\\\ a\\nb\\rc`);
    expect(escapeLuaString('a\u0001b\u007f')).toBe('a\\001b\\127');
    expect(escapeLuaString(null)).toBe('');
    expect(escapeLuaString(42)).toBe('42');
  });
});

describe('sanitizeMapName', () => {
  it('drops markup and quote characters and turns line breaks into spaces', () => {
    expect(sanitizeMapName(`<b>Doc's</b> "Office"\nmain`)).toBe('bDocs/b Office main');
    expect(sanitizeMapName('a\u2028b')).toBe('a b');
  });

  it('keeps names to 80 characters and falls back when nothing is left', () => {
    expect(sanitizeMapName('x'.repeat(200))).toHaveLength(80);
    expect(sanitizeMapName('<>"\'`\\', 'zone_1')).toBe('zone_1');
    expect(sanitizeMapName(undefined, 'f')).toBe('f');
  });
});

describe('luaIdentifier and luaTableKey', () => {
  it.each([
    ['valentine_zone', 'valentine_zone'],
    ['my zone!', 'my_zone_'],
    ['1st', '_1st'],
    ['end', 'end_'],
    ['', 'zone'],
    ['___', 'zone'],
  ])('luaIdentifier(%j) is %j', (raw, id) => {
    expect(luaIdentifier(raw)).toBe(id);
  });

  it('quotes table keys that are not plain names', () => {
    expect(luaTableKey('cash')).toBe('cash');
    expect(luaTableKey('posse name')).toBe("['posse name']");
    expect(luaTableKey('end')).toBe("['end']");
    expect(luaTableKey("it's")).toBe("['it\\'s']");
  });
});

describe('blipSpriteName', () => {
  it('corrects names older Studio versions saved and drops unsafe characters', () => {
    expect(blipSpriteName('blip_bank')).toBe('blip_proc_bank');
    expect(blipSpriteName('BLIP_SHERIFF')).toBe('blip_ambient_sheriff');
    expect(blipSpriteName('blip_saloon')).toBe('blip_saloon');
    expect(blipSpriteName("blip_saloon'); --")).toBe('blip_saloon');
    expect(blipSpriteName(undefined)).toBe('');
  });
});

describe('geometry', () => {
  const box = (heading: number): BoxZoneItem => ({
    id: 'b',
    kind: 'box',
    name: 'b',
    color: '',
    x: 0,
    y: 0,
    z: 0,
    length: 10,
    width: 4,
    heading,
    minZ: 0,
    maxZ: 1,
    debugPoly: false,
  });

  it('puts box corners around the centre, turned by the heading', () => {
    expect(plain(getBoxCorners(box(0)))).toEqual([
      { x: -2, y: -5 },
      { x: 2, y: -5 },
      { x: 2, y: 5 },
      { x: -2, y: 5 },
    ]);
    expect(plain(getBoxCorners(box(90)))).toEqual([
      { x: 5, y: -2 },
      { x: 5, y: 2 },
      { x: -5, y: 2 },
      { x: -5, y: -2 },
    ]);
  });

  it('measures a polygon whichever way round its points go', () => {
    const square = [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
      { x: 0, y: 10 },
    ];
    expect(computePolyMetrics(square)).toEqual({ area: 100, perimeter: 40 });
    expect(computePolyMetrics([...square].reverse())).toEqual({ area: 100, perimeter: 40 });
    expect(computePolyMetrics(square.slice(0, 2))).toEqual({ area: 0, perimeter: 0 });
  });
});

describe('blankLuaComments', () => {
  it('blanks comments but keeps strings, line breaks and every offset', () => {
    const src = `local a = '-- not a comment' -- comment\n--[[ block\nstill ]] local b = 1\nlocal c = [[ -- in long string ]]`;
    const out = blankLuaComments(src);
    expect(out).toHaveLength(src.length);
    expect(out.split('\n')).toHaveLength(src.split('\n').length);
    expect(out).toContain("local a = '-- not a comment'");
    expect(out).not.toContain('comment\n');
    expect(out).not.toContain('block');
    expect(out).toContain(' local b = 1');
    expect(out).toContain('[[ -- in long string ]]');
  });
});

describe('parseSpatialFeaturesFromLua', () => {
  it('reads a PolyZone with its name, heights and line numbers', () => {
    const src = `-- zones
local saloonZone = PolyZone:Create({
    vector2(-395.0, 845.0),
    vector2(-175.0, 845.0),
    vector2(-155.0, 690.0),
}, { name = 'valentine_saloon', minZ = 110.0, maxZ = 138.0, debugPoly = false })
`;
    const [zone] = parseSpatialFeaturesFromLua(src, 'C:/res/client.lua', 'client.lua') as PolyZoneItem[];
    expect(zone.kind).toBe('polyzone');
    expect(zone.name).toBe('valentine_saloon');
    expect(zone.points).toEqual([
      { x: -395, y: 845 },
      { x: -175, y: 845 },
      { x: -155, y: 690 },
    ]);
    expect(zone).toMatchObject({ minZ: 110, maxZ: 138, debugPoly: false });
    expect(zone.source).toMatchObject({ filePath: 'C:/res/client.lua', startLine: 2, endLine: 6 });
  });

  it('reads circle and box zones without also listing their centres as points', () => {
    const src = `CircleZone:Create(vector3(10.0, 20.0, 30.0), 5.5, { name = "well", debugPoly = false })
BoxZone:Create(vector3(1.0, 2.0, 3.0), 8.0, 4.0, { name = 'barn', heading = 45, minZ = 0.0, maxZ = 9.0 })
`;
    const feats = parseSpatialFeaturesFromLua(src, '', 'zones.lua');
    expect(feats.map((f) => f.kind)).toEqual(['circle', 'box']);
    expect(feats[0]).toMatchObject({ name: 'well', x: 10, y: 20, z: 30, radius: 5.5, debugPoly: false });
    expect(feats[1]).toMatchObject({ name: 'barn', length: 8, width: 4, heading: 45, minZ: 0, maxZ: 9, debugPoly: true });
  });

  it('never takes markup from a zone name in a file', () => {
    const src = `CircleZone:Create(vector3(10.0, 20.0, 30.0), 5.0, { name = '<img src=x onerror=alert(1)>' })`;
    const [zone] = parseSpatialFeaturesFromLua(src, '', 'zones.lua') as CircleZoneItem[];
    expect(zone.name).toBe('circle_1');
  });

  it('ignores commented-out code, placeholders and files Studio wrote itself', () => {
    expect(parseSpatialFeaturesFromLua('-- local A = vector3(1.0, 2.0, 3.0)\nlocal B = vector3(0.0, 0.0, 5.0)', '', 'a.lua')).toEqual([]);
    const studio = `-- Map features synced from RDR3 World Map (1 items)\nlocal A = vector3(1.0, 2.0, 3.0)`;
    expect(isStudioOutputLua(studio)).toBe(true);
    expect(parseSpatialFeaturesFromLua(studio, '', 'config.lua')).toEqual([]);
  });

  it('labels a named point from its variable and classes it by what the code does', () => {
    const src = `local SALOON_COORDS = vector3(-310.1, 806.4, 118.9)
local vendorSpot = vector4(-300.0, 800.0, 118.0, 90.0)
CreateThread(function()
    local blip = BlipAddForCoords(1664425300, SALOON_COORDS)
    SetBlipSprite(blip, \`blip_saloon\`, true)
    Citizen.InvokeNative(0x9CB1A1623062F402, blip, 'Valentine Saloon')
end)
`;
    const [saloon, vendor] = parseSpatialFeaturesFromLua(src, '', 'client.lua') as BlipItem[];
    expect(saloon).toMatchObject({ role: 'blip', label: 'Valentine Saloon', sprite: 'blip_saloon', x: -310.1, y: 806.4, z: 118.9 });
    expect(vendor).toMatchObject({ role: 'ped', label: 'Vendor Spot', heading: 90, sprite: '' });
  });

  it('reads coordinates written as plain numbers inside a spawn call', () => {
    const src = `local ped = CreatePed(\`a_m_m_valtownfolk_01\`, -258.8, 845.5, 118.4, 90.0, false, false)`;
    const [pt] = parseSpatialFeaturesFromLua(src, '', 'peds.lua') as BlipItem[];
    expect(pt).toMatchObject({ role: 'ped', model: 'a_m_m_valtownfolk_01', x: -258.8, y: 845.5, z: 118.4 });
    expect(pt.source?.rawSnippet).toBe('-258.8, 845.5, 118.4');
    expect(countSpatialFeaturesInLua(src)).toBe(1);
    expect(countSpatialFeaturesInLua('print("hello")')).toBe(0);
  });
});

describe('classifyPoint', () => {
  it('follows a variable to the call that uses it, and ignores comments', () => {
    const sites = findUseSites('local h = CreateVehicle(`wagon02x`, CART_POS.x, CART_POS.y, CART_POS.z, 0.0, true, false)');
    expect(classifyPoint('local CART_POS = vector3(1.0, 2.0, 3.0)', 'CART_POS', undefined, sites)).toEqual({ role: 'vehicle', model: 'wagon02x' });
    expect(classifyPoint('local spot = vector3(1.0, 2.0, 3.0) -- CreatePed here later', 'spot', undefined, [])).toEqual({
      role: 'location',
      model: undefined,
    });
    expect(classifyPoint('local camPos = vector3(1.0, 2.0, 3.0)', 'camPos', undefined, [])).toMatchObject({ role: 'location' });
  });
});

describe('formatSingleFeatureForCode', () => {
  const circle: CircleZoneItem = { id: 'c', kind: 'circle', name: "Doc's yard", color: '', x: 1, y: 2, z: 3, radius: 4, debugPoly: true };
  const poly: PolyZoneItem = {
    id: 'p',
    kind: 'polyzone',
    name: 'camp',
    color: '',
    points: [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
    ],
    minZ: 100,
    maxZ: 110,
    debugPoly: false,
  };

  it('writes a CircleZone with an escaped name and a valid variable', () => {
    expect(formatSingleFeatureForCode(circle, 'polyzone')).toBe(
      "local Doc_s_yard = CircleZone:Create(vector3(1.00, 2.00, 3.00), 4.0, {\n    name = 'Doc\\'s yard',\n    useZ = true,\n    debugPoly = true,\n})"
    );
  });

  it('writes ox_lib zones without a variable unless replacing the user\'s own snippet', () => {
    expect(formatSingleFeatureForCode(poly, 'ox_lib')).toBe(
      "lib.zones.poly({\n    name = 'camp',\n    points = {\n        vec3(0.00, 0.00, 105.0),\n        vec3(10.00, 0.00, 105.0),\n        vec3(10.00, 10.00, 105.0),\n    },\n    thickness = 10.0,\n    debug = false,\n})"
    );
    const fromFile = { ...circle, source: { filePath: '', fileName: '', startLine: 1, endLine: 1, rawSnippet: 'local wellZone = CircleZone:Create(...)' } };
    expect(formatSingleFeatureForCode(fromFile, 'ox_lib', { keepSourcePrefix: true })).toMatch(/^local wellZone = lib\.zones\.sphere\(/);
    const bare = { ...circle, source: { filePath: '', fileName: '', startLine: 1, endLine: 1, rawSnippet: 'CircleZone:Create(...)' } };
    expect(formatSingleFeatureForCode(bare, 'polyzone', { keepSourcePrefix: true })).toMatch(/^CircleZone:Create\(/);
  });

  it('writes a point back in the shape it was read in', () => {
    const pt = (rawSnippet?: string): BlipItem => ({
      id: 'b',
      kind: 'blip',
      label: '',
      sprite: '',
      color: '',
      x: 1.234,
      y: -5,
      z: 6,
      heading: 90,
      ...(rawSnippet ? { source: { filePath: '', fileName: '', startLine: 1, endLine: 1, rawSnippet } } : {}),
    });
    expect(formatSingleFeatureForCode(pt('-258.8, 845.5, 118.4'), 'polyzone')).toBe('1.23, -5.00, 6.00');
    expect(formatSingleFeatureForCode(pt('vector4(1, 2, 3, 4)'), 'polyzone')).toBe('vector4(1.23, -5.00, 6.00, 90.0)');
    expect(formatSingleFeatureForCode(pt(), 'polyzone')).toBe('vector3(1.23, -5.00, 6.00)');
  });
});

describe('map undo and redo', () => {
  const one: MapFeature[] = [{ id: 'a', kind: 'blip', label: 'A', sprite: '', color: '', x: 1, y: 1, z: 1, heading: 0 }];

  beforeEach(() => {
    mapFeatures.value = [];
    mapUndoStack.value = [];
    mapRedoStack.value = [];
  });

  it('steps back and forward through edits', () => {
    snapshotMapHistory();
    mapFeatures.value = one;
    expect(undoMapEdit()).toBe(true);
    expect(mapFeatures.value).toEqual([]);
    expect(redoMapEdit()).toBe(true);
    expect(mapFeatures.value).toEqual(one);
    expect(redoMapEdit()).toBe(false);
  });

  it('forgets the redo history on a new edit and keeps at most 40 steps', () => {
    snapshotMapHistory();
    undoMapEdit();
    snapshotMapHistory();
    expect(mapRedoStack.value).toEqual([]);
    for (let i = 0; i < 60; i++) snapshotMapHistory();
    expect(mapUndoStack.value).toHaveLength(40);
  });
});

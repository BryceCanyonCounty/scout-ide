import { beforeEach, describe, expect, it } from 'vitest';
import {
  NUI_TEMPLATES,
  compileVisualNuiHtml,
  compileVisualNuiLuaBridge,
  createDefaultWidget,
  nuiDesignWidgets,
  nuiRedoStack,
  nuiStudioState,
  nuiUndoStack,
  redoNuiDesign,
  snapshotNuiHistory,
  undoNuiDesign,
  type NuiWidget,
  type NuiWidgetType,
} from './nuiDesignerModel';

const TYPES: NuiWidgetType[] = ['panel', 'heading', 'text', 'button', 'progress', 'input', 'badge', 'divider'];

const widget = (type: NuiWidgetType, extra: Partial<NuiWidget> = {}): NuiWidget => ({ ...createDefaultWidget(type), ...extra });

describe('createDefaultWidget', () => {
  it.each(TYPES)('makes a %s at the given place with its own id', (type) => {
    const a = createDefaultWidget(type, 12, 34, 5);
    const b = createDefaultWidget(type, 12, 34, 5);
    expect(a.type).toBe(type);
    expect(a).toMatchObject({ x: 12, y: 34 });
    expect(a.id).not.toBe(b.id);
    expect(a.id.startsWith(`${type}_`)).toBe(true);
  });

  it('gives buttons an action and named fields a value key', () => {
    expect(createDefaultWidget('button').callbackName).toBe('selectItem');
    expect(createDefaultWidget('progress').dataBindKey).toBe('health');
    expect(createDefaultWidget('panel').z).toBe(1);
  });
});

describe('NUI_TEMPLATES', () => {
  it.each(NUI_TEMPLATES.map((t) => [t.id, t] as const))('%s builds widgets with unique ids each time', (_id, tpl) => {
    const first = tpl.build();
    const ids = first.map((w) => w.id);
    expect(new Set(ids).size).toBe(ids.length);
    const second = tpl.build();
    expect(second.every((w) => !ids.includes(w.id))).toBe(true);
  });
});

describe('compileVisualNuiHtml', () => {
  it('draws widgets bottom to top and names the resource', () => {
    const top = widget('text', { id: 'top', z: 9 });
    const bottom = widget('panel', { id: 'bottom', z: 1 });
    const html = compileVisualNuiHtml([top, bottom], 'my shop!');
    expect(html.indexOf('id="bottom"')).toBeLessThan(html.indexOf('id="top"'));
    expect(html).toContain('<title>myshop — RedM NUI</title>');
    expect(html).toContain("GetParentResourceName() : 'myshop'");
    expect(compileVisualNuiHtml([], '***')).toContain("GetParentResourceName() : 'scout_nui'");
  });

  it('escapes text, actions and values so they stay text', () => {
    const html = compileVisualNuiHtml(
      [
        widget('heading', { id: 'h', text: '<script>alert(1)</script> & co' }),
        widget('button', { id: 'b', text: 'Buy "it"', callbackName: 'buy"x', callbackPayload: '{"item":"<b>"}' }),
        widget('input', { id: 'i', placeholder: 'Name "here"', text: '' }),
      ],
      'shop'
    );
    expect(html).toContain('>&lt;script&gt;alert(1)&lt;/script&gt; &amp; co</div>');
    expect(html).toContain('data-cb="buy&quot;x" data-payload="{&quot;item&quot;:&quot;&lt;b&gt;&quot;}"');
    expect(html).toContain('>Buy &quot;it&quot;</button>');
    expect(html).toContain('placeholder="Name &quot;here&quot;"');
    expect(html).not.toContain('<script>alert(1)');
  });

  it('keeps a colour or id from breaking out of its attribute', () => {
    const html = compileVisualNuiHtml(
      [widget('panel', { id: 'p" onclick="alert(1)', bg: 'red" onmouseover="alert(1)', color: '#fff' })],
      'shop'
    );
    expect(html).not.toMatch(/\sonmouseover="/);
    expect(html).not.toMatch(/\sonclick="/);
  });

  it('keeps a progress bar between 0 and 100 percent', () => {
    const over = compileVisualNuiHtml([widget('progress', { progressValue: 150, text: 'Health' })], 'shop');
    expect(over).toContain('width:100%;');
    expect(over).toContain('Health · 100%');
    const under = compileVisualNuiHtml([widget('progress', { progressValue: -5 })], 'shop');
    expect(under).toContain('width:0%;');
  });

  it('marks named values so SendNUIMessage can fill them in', () => {
    const html = compileVisualNuiHtml([widget('badge', { dataBindKey: 'cash' }), widget('panel')], 'shop');
    expect(html.match(/data-bind="cash"/g)).toHaveLength(1);
    expect(html.match(/data-bind=/g)).toHaveLength(1);
  });
});

describe('compileVisualNuiLuaBridge', () => {
  it('registers each button action once, always including close', () => {
    const lua = compileVisualNuiLuaBridge(NUI_TEMPLATES[0].build(), 'my-shop');
    expect(lua.match(/RegisterNUICallback\('selectItem'/g)).toHaveLength(1);
    expect(lua.match(/RegisterNUICallback\('close'/g)).toHaveLength(1);
    expect(lua).toContain("    TriggerServerEvent('my-shop:selectItem', data)");
    expect(lua).toContain("RegisterCommand('my_shop', function()");
    expect(compileVisualNuiLuaBridge([], 'shop')).toContain("RegisterNUICallback('close'");
  });

  it('fills the sample open message from the design', () => {
    const lua = compileVisualNuiLuaBridge(NUI_TEMPLATES[1].build(), 'hud');
    expect(lua).toContain('        cash = 412.75,');
    expect(lua).toContain('        gold = 4.50,');
    expect(lua).toContain('        health = 92,');
    expect(lua).toContain('        stamina = 76,');
    expect(compileVisualNuiLuaBridge([], 'hud')).toContain("        title = 'hud',");
  });

  it('keeps text, keys and action names from breaking the Lua it writes', () => {
    const lua = compileVisualNuiLuaBridge(
      [
        widget('heading', { dataBindKey: 'title', text: "Doc's \\ Office\nend)" }),
        widget('input', { dataBindKey: 'posse name', text: '', placeholder: 'Posse' }),
        widget('button', { callbackName: "buy'); os.exit() --" }),
      ],
      'shop'
    );
    expect(lua).toContain("        title = 'Doc\\'s \\\\ Office\\nend)',");
    expect(lua).toContain("        ['posse name'] = 'Posse',");
    expect(lua).not.toContain("RegisterNUICallback('buy');");
    expect(lua).toContain("RegisterNUICallback('buy\\'); os.exit() --', function(data, cb)");
    // Every line that opens a string closes it again.
    for (const line of lua.split('\n')) {
      const unescaped = line.replace(/\\./g, '').match(/'/g) ?? [];
      expect(unescaped.length % 2, line).toBe(0);
    }
  });
});

describe('interface undo and redo', () => {
  beforeEach(() => {
    nuiDesignWidgets.value = [];
    nuiUndoStack.value = [];
    nuiRedoStack.value = [];
    nuiStudioState.designDirty = false;
  });

  it('steps back and forward and marks the design changed', () => {
    snapshotNuiHistory(nuiDesignWidgets.value);
    const one = [widget('text')];
    nuiDesignWidgets.value = one;
    expect(undoNuiDesign()).toBe(true);
    expect(nuiDesignWidgets.value).toEqual([]);
    expect(nuiStudioState.designDirty).toBe(true);
    expect(redoNuiDesign()).toBe(true);
    expect(nuiDesignWidgets.value).toEqual(one);
    expect(undoNuiDesign()).toBe(true);
    expect(undoNuiDesign()).toBe(false);
  });

  it('keeps a copy, so later edits do not change the history', () => {
    const w = widget('text', { text: 'before' });
    snapshotNuiHistory([w]);
    w.text = 'after';
    expect(nuiUndoStack.value[0][0].text).toBe('before');
    for (let i = 0; i < 70; i++) snapshotNuiHistory([]);
    expect(nuiUndoStack.value).toHaveLength(50);
  });
});

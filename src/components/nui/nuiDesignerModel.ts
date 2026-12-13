import { reactive, ref } from 'vue';
import { escapeLuaString, luaTableKey } from '@/components/map/mapStudioModel';

export type NuiWidgetType =
  | 'panel'
  | 'heading'
  | 'text'
  | 'button'
  | 'progress'
  | 'input'
  | 'badge'
  | 'divider';

export type NuiFontChoice = 'serif' | 'slab' | 'sans' | 'mono';

export interface NuiWidget {
  id: string;
  type: NuiWidgetType;
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
  z: number;
  text: string;
  placeholder?: string;
  font: NuiFontChoice;
  fontSize: number;
  fontWeight: '400' | '600' | '700';
  textAlign: 'left' | 'center' | 'right';
  color: string;
  bg: string;
  borderColor: string;
  borderWidth: number;
  radius: number;
  opacity: number;
  shadow: 'none' | 'soft' | 'frontier';
  // How the element talks to Lua: the action it sends when clicked, and the value it shows
  pinX?: 'left'|'center'|'right';
  pinY?: 'top'|'center'|'bottom';
  translations?:Record<string,string>;
  callbackName?: string;
  callbackPayload?: string;
  dataBindKey?: string;
  progressValue?: number;
  accentColor?: string;
  groupId?: string;
}

export interface NuiDesignDoc {
  canvasWidth: number;
  canvasHeight: number;
  widgets: NuiWidget[];
}

export interface NuiTemplate {
  id: string;
  label: string;
  desc: string;
  build: () => NuiWidget[];
}

let seq = 100;
export function nextWidgetId(prefix = 'el'): string {
  seq += 1;
  return `${prefix}_${seq}_${Math.random().toString(36).slice(2, 5)}`;
}

export function createDefaultWidget(type: NuiWidgetType, x = 80, y = 80, z = 10): NuiWidget {
  const base: NuiWidget = {
    id: nextWidgetId(type),
    type,
    name: type.charAt(0).toUpperCase() + type.slice(1),
    x,
    y,
    w: 220,
    h: 44,
    z,
    text: 'Label',
    font: 'sans',
    fontSize: 14,
    fontWeight: '600',
    textAlign: 'left',
    color: '#ede8e1',
    bg: 'rgba(24, 22, 20, 0.92)',
    borderColor: '#3a3631',
    borderWidth: 1,
    radius: 8,
    opacity: 1,
    shadow: 'none',
  };

  switch (type) {
    case 'panel':
      return {
        ...base,
        name: 'Panel',
        w: 340,
        h: 300,
        z: 1,
        text: '',
        bg: 'rgba(18, 17, 16, 0.94)',
        borderColor: 'rgba(231, 107, 107, 0.48)',
        radius: 12,
        shadow: 'frontier',
      };
    case 'heading':
      return {
        ...base,
        name: 'Heading',
        w: 240,
        h: 34,
        text: 'Valentine Outfitter',
        font: 'serif',
        fontSize: 20,
        fontWeight: '700',
        color: '#e76b6b',
        bg: 'transparent',
        borderWidth: 0,
        dataBindKey: 'title',
      };
    case 'text':
      return {
        ...base,
        name: 'Text',
        w: 260,
        h: 28,
        text: 'Select supplies for your frontier journey.',
        font: 'sans',
        fontSize: 12,
        fontWeight: '400',
        color: '#b8b2a8',
        bg: 'transparent',
        borderWidth: 0,
      };
    case 'button':
      return {
        ...base,
        name: 'Button',
        w: 296,
        h: 42,
        text: 'Purchase Item · $25',
        font: 'serif',
        fontSize: 14,
        fontWeight: '600',
        textAlign: 'center',
        color: '#ede8e1',
        bg: '#1f1d1b',
        borderColor: 'rgba(231, 107, 107, 0.42)',
        radius: 8,
        callbackName: 'selectItem',
        callbackPayload: '{"item":"supplies","price":25}',
      };
    case 'progress':
      return {
        ...base,
        name: 'Health Bar',
        w: 220,
        h: 24,
        text: 'Health',
        font: 'mono',
        fontSize: 11,
        color: '#ede8e1',
        bg: 'rgba(18, 17, 16, 0.88)',
        borderColor: '#3a3631',
        radius: 999,
        progressValue: 82,
        accentColor: '#e76b6b',
        dataBindKey: 'health',
      };
    case 'input':
      return {
        ...base,
        name: 'Text Box',
        w: 220,
        h: 38,
        text: '',
        placeholder: 'Enter amount…',
        font: 'mono',
        fontSize: 13,
        fontWeight: '400',
        color: '#ede8e1',
        bg: '#121110',
        borderColor: '#3a3631',
        radius: 7,
        dataBindKey: 'amount',
      };
    case 'badge':
      return {
        ...base,
        name: 'Badge',
        w: 96,
        h: 28,
        text: '$250.50',
        font: 'mono',
        fontSize: 12,
        fontWeight: '700',
        textAlign: 'center',
        color: '#e0a44a',
        bg: 'rgba(224, 164, 74, 0.14)',
        borderColor: 'rgba(224, 164, 74, 0.42)',
        radius: 999,
        dataBindKey: 'cash',
      };
    case 'divider':
      return {
        ...base,
        name: 'Divider',
        w: 300,
        h: 2,
        text: '',
        bg: '#2e2b27',
        borderWidth: 0,
        radius: 2,
      };
  }
}

export const NUI_TEMPLATES: NuiTemplate[] = [
  {
    id: 'saloon-shop',
    label: 'Shop Menu',
    desc: 'Build a connected product catalog, menu and server action in Studio',
    build: () => [
      {
        ...createDefaultWidget('panel', 40, 44, 1),
        name: 'Shop Window',
        w: 356,
        h: 350,
      },
      {
        ...createDefaultWidget('heading', 60, 62, 2),
        name: 'Shop Title',
        w: 220,
        h: 32,
        text: 'Valentine Outfitter',
        dataBindKey: 'title',
      },
      {
        ...createDefaultWidget('badge', 284, 64, 3),
        name: 'Wallet Cash',
        w: 92,
        h: 28,
        text: '$250.50',
        dataBindKey: 'cash',
      },
      {
        ...createDefaultWidget('divider', 60, 104, 4),
        w: 316,
      },
      {
        ...createDefaultWidget('text', 60, 114, 5),
        name: 'Subtitle',
        w: 316,
        h: 22,
        text: 'Hand-picked frontier gear for riders & bounty hunters.',
      },
      {
        ...createDefaultWidget('button', 60, 148, 6),
        name: 'Buy Saddlebag',
        w: 316,
        h: 44,
        text: 'Arabian Saddlebag  ·  $45',
        callbackName: 'selectItem',
        callbackPayload: '{"index":1,"name":"Arabian Saddlebag","price":45}',
      },
      {
        ...createDefaultWidget('button', 60, 202, 7),
        name: 'Buy Stew Pot',
        w: 316,
        h: 44,
        text: 'Camp Stew Pot  ·  $25',
        callbackName: 'selectItem',
        callbackPayload: '{"index":2,"name":"Camp Stew Pot","price":25}',
      },
      {
        ...createDefaultWidget('button', 60, 256, 8),
        name: 'Buy Lantern Oil',
        w: 316,
        h: 44,
        text: 'Lantern Oil  ·  $8',
        callbackName: 'selectItem',
        callbackPayload: '{"index":3,"name":"Lantern Oil","price":8}',
      },
      {
        ...createDefaultWidget('button', 256, 326, 9),
        name: 'Close Button',
        w: 120,
        h: 34,
        text: 'Close (ESC)',
        font: 'sans',
        fontSize: 12,
        bg: '#26231f',
        borderColor: '#3a3631',
        callbackName: 'close',
        callbackPayload: '{"reason":"user"}',
      },
    ],
  },
  {
    id: 'frontier-hud',
    label: 'Player HUD',
    desc: 'Health, stamina, cash and gold in a corner of the screen',
    build: () => [
      {
        ...createDefaultWidget('panel', 32, 310, 1),
        name: 'HUD Container',
        w: 280,
        h: 138,
        radius: 14,
        borderColor: 'rgba(224, 164, 74, 0.35)',
      },
      {
        ...createDefaultWidget('badge', 48, 326, 2),
        name: 'Cash Pill',
        w: 112,
        h: 26,
        text: '$412.75',
        dataBindKey: 'cash',
        color: '#9fd8ae',
        bg: 'rgba(111, 185, 138, 0.14)',
        borderColor: 'rgba(111, 185, 138, 0.42)',
      },
      {
        ...createDefaultWidget('badge', 170, 326, 3),
        name: 'Gold Pill',
        w: 124,
        h: 26,
        text: '4.50 Gold',
        dataBindKey: 'gold',
      },
      {
        ...createDefaultWidget('progress', 48, 366, 4),
        name: 'Health Bar',
        w: 246,
        h: 22,
        text: 'Health',
        progressValue: 92,
        accentColor: '#e76b6b',
        dataBindKey: 'health',
      },
      {
        ...createDefaultWidget('progress', 48, 398, 5),
        name: 'Stamina Bar',
        w: 246,
        h: 22,
        text: 'Stamina',
        progressValue: 76,
        accentColor: '#e0a44a',
        dataBindKey: 'stamina',
      },
    ],
  },
  {
    id: 'bounty-modal',
    label: 'Bounty Poster',
    desc: 'A card in the middle of the screen with a text box and two buttons',
    build: () => [
      {
        ...createDefaultWidget('panel', 210, 80, 1),
        name: 'Bounty Poster',
        w: 380,
        h: 290,
        bg: 'rgba(24, 20, 17, 0.96)',
        borderColor: 'rgba(224, 164, 74, 0.55)',
      },
      {
        ...createDefaultWidget('heading', 230, 98, 2),
        name: 'Wanted Header',
        w: 340,
        h: 34,
        text: 'WANTED: DEAD OR ALIVE',
        font: 'slab',
        fontSize: 19,
        textAlign: 'center',
        color: '#e0a44a',
        dataBindKey: 'title',
      },
      {
        ...createDefaultWidget('divider', 230, 140, 3),
        w: 340,
      },
      {
        ...createDefaultWidget('text', 230, 152, 4),
        name: 'Bounty Details',
        w: 340,
        h: 44,
        text: 'Reward: $125.00 · Last seen near Cumberland Falls. Enter posse name to claim contract.',
        textAlign: 'center',
      },
      {
        ...createDefaultWidget('input', 230, 206, 5),
        name: 'Posse Input',
        w: 340,
        h: 40,
        placeholder: 'Posse or Hunter Name…',
        dataBindKey: 'posseName',
      },
      {
        ...createDefaultWidget('button', 230, 268, 6),
        name: 'Decline Button',
        w: 162,
        h: 42,
        text: 'Walk Away',
        font: 'sans',
        bg: '#24211e',
        borderColor: '#3a3631',
        callbackName: 'close',
        callbackPayload: '{"accepted":false}',
      },
      {
        ...createDefaultWidget('button', 408, 268, 7),
        name: 'Accept Button',
        w: 162,
        h: 42,
        text: 'Take Contract',
        color: '#1a0f0f',
        bg: '#e76b6b',
        borderColor: '#e76b6b',
        callbackName: 'acceptBounty',
        callbackPayload: '{"bountyId":"cumberland_01"}',
      },
    ],
  },
  {
    id: 'blank',
    label: 'Blank',
    desc: 'Start with nothing on the screen',
    build: () => [],
  },
];

function fontStack(font: NuiFontChoice): string {
  switch (font) {
    case 'serif':
      return "Georgia, 'Times New Roman', serif";
    case 'slab':
      return "'Alfa Slab One', Georgia, serif";
    case 'mono':
      return "'JetBrains Mono', ui-monospace, Consolas, monospace";
    default:
      return "Inter, system-ui, -apple-system, sans-serif";
  }
}

function shadowCss(s: NuiWidget['shadow']): string {
  if (s === 'soft') return '0 12px 32px rgba(0, 0, 0, 0.45)';
  if (s === 'frontier') return '0 24px 60px rgba(0, 0, 0, 0.65), inset 0 1px 0 rgba(255, 255, 255, 0.06)';
  return 'none';
}

function escHtml(str: string): string {
  return str
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/**
 * Turns the design into one self-contained HTML page for RedM. The page shows values sent with
 * `SendNUIMessage`, calls `RegisterNUICallback` actions when buttons are clicked, and closes on Esc.
 * Text inside the returned string ends up in the user's file: do not change what the code does.
 */
export function compileVisualNuiHtml(widgets: NuiWidget[], resourceName: string): string {
  const safeRes = resourceName.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_nui';
  const sorted = [...widgets].sort((a, b) => a.z - b.z);

  const elementsHtml = sorted
    .map((w) => {
      // Colours and sizes come from the design file: escaped so one cannot end the style attribute.
      const width=Math.max(1,Math.min(800,Math.round(w.w)))
      const height=Math.max(1,Math.min(460,Math.round(w.h)))
      const x=Math.max(0,Math.min(800-width,Math.round(w.x)))
      const y=Math.max(0,Math.min(460-height,Math.round(w.y)))
      const style = escHtml([
        `position:absolute`,
        w.pinX==='right'?`right:${800-x-width}px`:w.pinX==='left'?`left:${x}px`:`left:calc(50% + ${x-400}px)`,
        w.pinY==='bottom'?`bottom:${460-y-height}px`:w.pinY==='top'?`top:${y}px`:`top:calc(50% + ${y-230}px)`,
        `width:${width}px`,
        `height:${height}px`,
        `z-index:${w.z}`,
        `opacity:${w.opacity}`,
        `background:${w.bg}`,
        `color:${w.color}`,
        `font-family:${fontStack(w.font)}`,
        `font-size:${w.fontSize}px`,
        `font-weight:${w.fontWeight}`,
        `text-align:${w.textAlign}`,
        `border:${w.borderWidth}px solid ${w.borderColor}`,
        `border-radius:${w.radius}px`,
        `box-shadow:${shadowCss(w.shadow)}`,
      ].join(';'));

      const translationAttr = w.translations && ['heading','text','badge','button'].includes(w.type)
        ? ` data-labels="${escHtml(JSON.stringify(w.translations))}" data-original="${escHtml(w.text)}"`:'';
      const bindAttr = (w.dataBindKey ? ` data-bind="${escHtml(w.dataBindKey)}"` : '') + translationAttr;

      if (w.type === 'panel') {
        return `    <div id="${escHtml(w.id)}" class="nui-el nui-panel" style="${style}"></div>`;
      }
      if (w.type === 'divider') {
        return `    <div id="${escHtml(w.id)}" class="nui-el nui-divider" style="${style}"></div>`;
      }
      if (w.type === 'heading' || w.type === 'text') {
        return `    <div id="${escHtml(w.id)}" class="nui-el nui-text" style="${style};display:flex;align-items:center;justify-content:${
          w.textAlign === 'center' ? 'center' : w.textAlign === 'right' ? 'flex-end' : 'flex-start'
        };padding:0 4px;"${bindAttr}>${escHtml(w.text)}</div>`;
      }
      if (w.type === 'badge') {
        return `    <div id="${escHtml(w.id)}" class="nui-el nui-badge" style="${style};display:flex;align-items:center;justify-content:center;padding:0 10px;"${bindAttr}>${escHtml(w.text)}</div>`;
      }
      if (w.type === 'button') {
        const cb = escHtml(w.callbackName || 'action');
        const payload = escHtml(w.callbackPayload || '{}');
        return `    <button id="${escHtml(w.id)}" class="nui-el nui-btn" style="${style}" data-cb="${cb}" data-payload="${payload}"${bindAttr}>${escHtml(w.text)}</button>`;
      }
      if (w.type === 'input') {
        return `    <input id="${escHtml(w.id)}" class="nui-el nui-input" aria-label="${escHtml(w.name||w.placeholder||'Text box')}" style="${style};padding:0 12px;outline:none;" placeholder="${escHtml(
          w.placeholder || ''
        )}" value="${escHtml(w.text)}"${bindAttr} />`;
      }
      // progress bar
      const pct = Math.max(0, Math.min(100, w.progressValue ?? 75));
      const fill = escHtml(w.accentColor || '#e76b6b');
      return `    <div id="${escHtml(w.id)}" class="nui-el nui-progress" style="${style};overflow:hidden;position:absolute;"${bindAttr}>
      <div class="nui-progress-fill" style="width:${pct}%;background:${fill};"></div>
      <span class="nui-progress-label">${escHtml(w.text)} · ${pct}%</span>
    </div>`;
    })
    .join('\n');

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>${escHtml(safeRes)} — RedM NUI</title>
<style>
  * { box-sizing: border-box; }
  html, body {
    margin: 0;
    padding: 0;
    width: 100%;
    height: 100%;
    background: transparent;
    overflow: hidden;
    user-select: none;
  }
  #nui-root { position: absolute; left: 4%; top: 4%; transform-origin: 0 0; }
  #nui-root[hidden] { display: none }
  .nui-el { overflow-wrap: anywhere; white-space: normal; line-height:1.2 }
  .nui-el:focus-visible {outline:3px solid #fff !important; outline-offset:2px;box-shadow:0 0 0 6px #131517 !important}
  @media (prefers-reduced-motion:reduce) { .nui-el {transition:none !important} }
  .nui-btn {
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 0 14px;
    transition: filter 120ms ease, transform 100ms ease;
  }
  .nui-btn:hover { filter: brightness(1.12); }
  .nui-btn:active { transform: scale(0.985); }
  .nui-input:focus { border-color: #e76b6b !important; }
  .nui-progress {
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .nui-progress-fill {
    position: absolute;
    inset: 0 auto 0 0;
    transition: width 220ms ease;
    opacity: 0.85;
  }
  .nui-progress-label {
    position: relative;
    z-index: 2;
    font-size: 11px;
    font-weight: 600;
    text-shadow: 0 1px 3px rgba(0, 0, 0, 0.75);
  }
  #nui-toast {
    position: fixed;
    top: 20px;
    left: 50%;
    transform: translateX(-50%);
    padding: 8px 16px;
    border-radius: 999px;
    background: rgba(24, 38, 28, 0.94);
    border: 1px solid #4e8c61;
    color: #9fd8ae;
    font-family: Inter, system-ui, sans-serif;
    font-size: 12px;
    display: none;
    z-index: 9999;
  }
</style>
</head>
<body>
  <div id="nui-toast" role="status"></div>
  <div id="nui-root" hidden>
${elementsHtml}
  </div>

  <script>
    const resourceName = typeof GetParentResourceName === 'function' ? GetParentResourceName() : '${safeRes}';
    const rootEl = document.getElementById('nui-root');
    const toastEl = document.getElementById('nui-toast');
    let toastTimer = null;
    let previous = null;
    let generation = 0;
    function resize() {
      const width = Math.max(1, innerWidth * .92);
      const height = Math.max(1, innerHeight * .92);
      const scale = Math.min(width/800, height/460, 2);
      rootEl.style.width = width / scale + 'px';
      rootEl.style.height = height / scale + 'px';
      rootEl.style.transform = 'scale(' + scale + ')';
    }
    function controls() {
      return Array.from(rootEl.querySelectorAll('input:enabled,button:enabled'));
    }
    function reveal(focus) {
      if (rootEl.hidden) previous = document.activeElement;
      rootEl.hidden = false;
      if (focus) controls()[0]?.focus();
    }
    function hide() {
      generation += 1;
      rootEl.hidden = true;
      clearTimeout(toastTimer);
      toastEl.style.display='none';
      if (previous?.isConnected) previous.focus();
    }
    function localize(locale) {
      rootEl.querySelectorAll('[data-labels]').forEach(el => {
        const labels = JSON.parse(el.dataset.labels);
        el.textContent = Object.prototype.hasOwnProperty.call(labels,locale) && labels[locale] || el.dataset.original;
      });
    }
    resize();
    window.addEventListener('resize',resize);
    if (typeof GetParentResourceName !== 'function' || window.__scoutPreview) reveal(false);

    function showToast(msg) {
      if (!msg) return;
      toastEl.textContent = msg;
      toastEl.style.display = 'block';
      clearTimeout(toastTimer);
      toastTimer = setTimeout(() => { toastEl.style.display = 'none'; }, 2400);
    }

    function collectInputs() {
      const values = Object.create(null);
      document.querySelectorAll('.nui-input[data-bind]').forEach((el) => {
        values[el.dataset.bind] = el.value;
      });
      return values;
    }

    function applyDataBindings(data) {
      if (!data || typeof data !== 'object') return;
      if (data.message) showToast(data.message);
      document.querySelectorAll('[data-bind]').forEach((el) => {
        const key = el.dataset.bind;
        if (!(key in data)) return;
        const val = data[key];
        if (el.classList.contains('nui-progress')) {
          const pct = Math.max(0, Math.min(100, Number(val) || 0));
          const fill = el.querySelector('.nui-progress-fill');
          const lbl = el.querySelector('.nui-progress-label');
          if (fill) fill.style.width = pct + '%';
          if (lbl) lbl.textContent = (lbl.textContent.split('·')[0] || key).trim() + ' · ' + pct + '%';
        } else if (el.tagName === 'INPUT') {
          el.value = String(val);
        } else if (key === 'cash' && typeof val === 'number') {
          el.textContent = '$' + val.toFixed(2);
        } else if (key === 'gold' && typeof val === 'number') {
          el.textContent = val.toFixed(2) + ' Gold';
        } else {
          el.textContent = String(val);
        }
      });
    }

    let closing = false;
    async function post(cb,payload) {
      const controller = new AbortController();
      const timeout = setTimeout(()=>controller.abort(),8000);
      try {
        const response = await fetch('https://' + resourceName + '/' + cb, {
          method: 'POST', signal:controller.signal,
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(payload),
        });
        if (response.ok === false) throw Error();
        return await response.json();
      } finally { clearTimeout(timeout) }
    }
    async function closeMenu(payload) {
      if (rootEl.hidden || closing) return;
      closing = true;
      const current = generation;
      try {
        await post('close',payload);
        if(generation === current)hide();
      } catch { if(generation===current)showToast('Close failed. Press Escape to retry.') }
      finally { closing = false }
    }
    document.querySelectorAll('.nui-btn[data-cb]').forEach((btn) => {
      btn.addEventListener('click', async () => {
        if(btn.disabled || rootEl.hidden) return;
        const cb = btn.dataset.cb || 'action';
        const current = generation;
        let payload;
        try { payload = {...JSON.parse(btn.dataset.payload || '{}'), ...collectInputs()} }
        catch { showToast('Check this button’s request.'); return }
        if(cb==='close'){await closeMenu(payload);return}
        btn.disabled=true;
        try{
          const resp = await post(cb,payload);
          if(generation===current && !rootEl.hidden && resp && typeof resp==='object')applyDataBindings(resp);
        }catch{ if(generation===current)showToast('No reply received. Check the result before retrying.') }
        finally{ btn.disabled=false; if(!rootEl.hidden&&generation===current&&document.activeElement===document.body)btn.focus() }
      });
    });
    window.addEventListener('message', (ev) => {
      const data = ev.data || {};
      if (data.action === 'close') { hide(); return }
      if (data.action === 'open') { generation++; reveal(true); localize(data.locale||'') }
      else if(data.action==='hud:update')reveal(false);
      else if(data.locale)localize(data.locale);
      applyDataBindings(data);
    });
    window.addEventListener('keydown', (ev) => {
      if(rootEl.hidden)return;
      if(ev.key==='Escape'){ev.preventDefault();closeMenu({reason:'escape'});return}
      if(ev.key!=='Tab' && (!['ArrowUp','ArrowDown'].includes(ev.key)||document.activeElement?.tagName==='INPUT'))return;
      const items=controls();
      if(!items.length)return;
      ev.preventDefault();
      const idx=items.indexOf(document.activeElement);
      const delta=ev.shiftKey||ev.key==='ArrowUp'?-1:1;
      items[idx===-1?0:(idx+delta+items.length)%items.length].focus();
    });
  </script>
</body>
</html>
`;
}

/**
 * Writes the client Lua that drives the design: one callback per button action, a sample open message
 * with every named value, and cleanup when the resource stops.
 * Text inside the returned string ends up in the user's file: do not change what the code does.
 */
export function compileVisualNuiLuaBridge(widgets: NuiWidget[], resourceName: string, owned: ReadonlySet<string> = new Set()): string {
  const safeRes = resourceName.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_nui';
  const callbacks = Array.from(
    new Set(
      widgets
        .filter((w) => w.type === 'button' && w.callbackName)
        .map((w) => w.callbackName!.trim())
        .filter(Boolean)
    )
  );
  if (!callbacks.includes('close')) callbacks.push('close');

  const bindings = Array.from(
    new Set(widgets.map((w) => w.dataBindKey?.trim()).filter(Boolean) as string[])
  );

  const sampleFields = bindings.length
    ? bindings
        .map((k) => {
          const boundWidget = widgets.find((w) => w.dataBindKey?.trim() === k);
          if (k === 'cash') {
            const num = parseFloat((boundWidget?.text || '').replace(/[^0-9.]/g, ''));
            return `        cash = ${Number.isFinite(num) ? num.toFixed(2) : '250.50'},`;
          }
          if (k === 'gold') {
            const num = parseFloat((boundWidget?.text || '').replace(/[^0-9.]/g, ''));
            return `        gold = ${Number.isFinite(num) ? num.toFixed(2) : '4.25'},`;
          }
          if (boundWidget?.type === 'progress') {
            return `        ${luaTableKey(k)} = ${boundWidget.progressValue ?? 90},`;
          }
          const rawVal = escapeLuaString(boundWidget?.text || boundWidget?.placeholder || k);
          return `        ${luaTableKey(k)} = '${rawVal}',`;
        })
        .join('\n')
    : `        title = '${safeRes}',`;

  const cbBlocks = callbacks
    .filter(cb=>!owned.has(cb))
    .map((cb) => {
      if (cb === 'close') {
        return `RegisterNUICallback('close', function(data, cb)
    SetNuiFocus(false, false)
    isUiOpen = false
    SendNUIMessage({ action = 'close' })
    cb({ ok = true })
end)`;
      }
      const name = escapeLuaString(cb);
      return `RegisterNUICallback('${name}', function(data, cb)
    -- Runs when a button with the action "${name}" is clicked in the interface
    TriggerServerEvent('${safeRes}:${name}', data)
    cb({ status = 'sent', message = 'Sent to server. Result unknown.' })
end)`;
    })
    .join('\n\n');

  return `-- Lua that drives the interface of ${safeRes}. Created by Scout IDE from the Interface part.
local isUiOpen = false

function OpenScoutNui(payload)
    isUiOpen = true
    SetNuiFocus(true, true)
    local message = payload or {
        action = 'open',
${sampleFields}
    }
    if not message.action then message.action = 'open' end
    SendNUIMessage(message)
end

function CloseScoutNui()
    if not isUiOpen then return end
    isUiOpen = false
    SetNuiFocus(false, false)
    SendNUIMessage({ action = 'close' })
end

RegisterCommand('${safeRes.replace(/-/g, '_')}', function()
    if isUiOpen then
        CloseScoutNui()
    else
        OpenScoutNui()
    end
end, false)

${cbBlocks}

AddEventHandler('onResourceStop', function(res)
    if res ~= GetCurrentResourceName() then return end
    if isUiOpen then
        SetNuiFocus(false, false)
    end
end)
`;
}

// Interface designer and preview state, kept while the user switches tabs
export interface NuiNetworkEntry {
  id: string;
  dir: 'lua-to-nui' | 'nui-to-lua';
  time: string;
  endpoint: string;
  payload: string;
  response?: string;
  status: number;
  latencyMs: number;
}

export interface MockRule {
  id: string;
  endpoint: string;
  responseJson: string;
  delayMs: number;
}

export const nuiStudioState = reactive({
  studioMode: 'design' as 'design' | 'preview',
  snapGrid: true,
  backdrop: 'frontier' as 'frontier' | 'dark' | 'checker',
  viewport: 'full' as 'full' | '1080p' | 'ultrawide' | 'compact',
  designDirty: true,
});

export const nuiDesignWidgets = ref<NuiWidget[]>([]);
export const nuiUndoStack = ref<NuiWidget[][]>([]);
export const nuiRedoStack = ref<NuiWidget[][]>([]);
export const nuiClipboard = ref<NuiWidget[]>([]);

export function snapshotNuiHistory(current: NuiWidget[]) {
  nuiUndoStack.value.push(JSON.parse(JSON.stringify(current)));
  if (nuiUndoStack.value.length > 50) nuiUndoStack.value.shift();
  nuiRedoStack.value = [];
}

export function undoNuiDesign(): boolean {
  const prev = nuiUndoStack.value.pop();
  if (!prev) return false;
  nuiRedoStack.value.push(JSON.parse(JSON.stringify(nuiDesignWidgets.value)));
  nuiDesignWidgets.value = prev;
  nuiStudioState.designDirty = true;
  return true;
}

export function redoNuiDesign(): boolean {
  const next = nuiRedoStack.value.pop();
  if (!next) return false;
  nuiUndoStack.value.push(JSON.parse(JSON.stringify(nuiDesignWidgets.value)));
  nuiDesignWidgets.value = next;
  nuiStudioState.designDirty = true;
  return true;
}

export const nuiNetworkLog = ref<NuiNetworkEntry[]>([]);
const defaultRules:MockRule[]=[
  {
    id: 'm1',
    endpoint: 'selectItem',
    responseJson: JSON.stringify({ sample:true, message:'Sample only. No purchase was made.' }, null, 2),
    delayMs: 80,
  },
  {
    id: 'm2',
    endpoint: 'acceptBounty',
    responseJson: JSON.stringify({ sample:true, message:'Sample only. No job was started.' }, null, 2),
    delayMs: 60,
  },
  {
    id: 'm3',
    endpoint: 'close',
    responseJson: JSON.stringify({ ok: true, focusCleared: true }, null, 2),
    delayMs: 20,
  },
];
export const nuiMockRules=ref(defaultRules.map(row=>({...row})))
export function resetMenuSession(){
  nuiNetworkLog.value=[]
  nuiUndoStack.value=[]
  nuiRedoStack.value=[]
  nuiMockRules.value=defaultRules.map(row=>({...row}))
  nuiStudioState.designDirty=true
}


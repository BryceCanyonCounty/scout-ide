<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import {
  RefreshCw,
  Send,
  Monitor,
  Maximize2,
  Trash2,
  RotateCcw,
  Copy,
  Check,
  ArrowUpRight,
  ArrowDownLeft,
  SlidersHorizontal,
  Activity,
  Plus,
  Keyboard,
  PenTool,
  Eye,
  Grid,
} from 'lucide-vue-next';
import LocalPresets from './LocalPresets.vue'
import NuiVisualDesigner from './NuiVisualDesigner.vue';
import {
  compileVisualNuiHtml,
  compileVisualNuiLuaBridge,
  nuiDesignWidgets,
  nuiMockRules,
  nuiNetworkLog,
  nuiStudioState,
  type NuiNetworkEntry,
  type NuiWidget,
} from './nuiDesignerModel';
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { isTauriRuntime } from '@/composables/useBackend';

const props = defineProps<{
  resourceName: string;
  htmlContent: string;
  /** Where `htmlContent` is saved, so the files it links to can be loaded. */
  htmlPath?: string | null;
  workspaceRoot?: string | null;
  reloadNonce: number;
}>();

const emit = defineEmits<{
  (e: 'sync-html', html: string): void;
  (e: 'generate-lua', lua: string): void;
  (e: 'wire-all', payload: { html: string; lua: string }): void;
}>();

const iframeRef = ref<HTMLIFrameElement | null>(null);
const studioMode = computed({
  get: () => nuiStudioState.studioMode,
  set: (v) => (nuiStudioState.studioMode = v),
});
const snapGrid = computed({
  get: () => nuiStudioState.snapGrid,
  set: (v) => (nuiStudioState.snapGrid = v),
});
const designWidgets = nuiDesignWidgets;
const designDirty = computed({
  get: () => nuiStudioState.designDirty,
  set: (v) => (nuiStudioState.designDirty = v),
});
const viewport = computed({
  get: () => nuiStudioState.viewport,
  set: (v) => (nuiStudioState.viewport = v),
});
const backdrop = computed({
  get: () => nuiStudioState.backdrop,
  set: (v) => (nuiStudioState.backdrop = v),
});
const inspectorTab = ref<'composer' | 'network' | 'mocks'>('composer');
const networkFilter = ref('');
const copiedId = ref<string | null>(null);
const selectedNetId = ref<string | null>(null);
// Shown under the message box when the JSON cannot be read.
const sendError = ref('');
// One short line for things that have no other place to show (and for screen readers).
const statusLine = ref('');
let statusTimer: number | undefined;
function announce(text: string) {
  statusLine.value = text;
  window.clearTimeout(statusTimer);
  statusTimer = window.setTimeout(() => {
    statusLine.value = '';
  }, 4000);
}

const msgPayload = ref(
  JSON.stringify(
    {
      action: 'open',
      title: 'Valentine Frontier Outfitter',
      cash: 250.5,
      gold: 4.25,
      locations: [
        { name: 'Arabian Saddlebag', price: 45 },
        { name: 'Camp Stew Pot', price: 25 },
        { name: 'Lantern Oil', price: 8 },
      ],
    },
    null,
    2
  )
);

const networkLog = nuiNetworkLog;
const mockRules = nuiMockRules;

const newMockEndpoint = ref('');

/* eslint-disable no-useless-escape -- a bare closing script tag here would end this Vue file's own script block */
const DEFAULT_DEMO_HTML = `<!doctype html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<style>
  * { box-sizing: border-box; }
  body { margin: 0; font-family: Georgia, serif; background: transparent; color: #f4ede1; height: 100vh; display: flex; align-items: center; justify-content: flex-start; padding: 36px; }
  .menu { width: min(350px, 100%); background: rgba(18, 17, 16, 0.94); border: 1px solid rgba(231, 107, 107, 0.48); border-radius: 12px; overflow: hidden; box-shadow: 0 24px 60px rgba(0,0,0,0.65); transition: opacity 160ms ease, transform 160ms ease; }
  .head { padding: 15px 18px; border-bottom: 1px solid #2a2825; display: flex; justify-content: space-between; align-items: center; gap: 10px; }
  .head h1 { margin: 0; font-size: 16px; color: #e76b6b; letter-spacing: 0.02em; }
  .wallet { font-family: monospace; font-size: 12px; color: #e0a44a; white-space: nowrap; flex-shrink: 0; }
  .notice { display: none; margin: 10px 12px 0; padding: 7px 10px; border-radius: 7px; background: rgba(111, 185, 138, 0.16); border: 1px solid rgba(111, 185, 138, 0.42); color: #9fd8ae; font-family: sans-serif; font-size: 11.5px; }
  .items { padding: 12px; display: flex; flex-direction: column; gap: 8px; }
  .item { display: flex; justify-content: space-between; align-items: center; padding: 10px 12px; border-radius: 8px; background: #1b1a18; border: 1px solid #2a2825; cursor: pointer; color: #ede8e1; font-family: inherit; transition: border-color 120ms, background 120ms; }
  .item:hover { border-color: #e76b6b; background: #26231f; }
  .foot { padding: 10px 14px; border-top: 1px solid #2a2825; display: flex; justify-content: space-between; align-items: center; font-size: 11px; color: #a39e95; font-family: sans-serif; }
  .close { background: #26231f; color: #ede8e1; border: 1px solid #3a3631; border-radius: 6px; padding: 4px 10px; cursor: pointer; font-size: 11px; }
  .close:hover { border-color: #e76b6b; }
</style>
</head>
<body>
  <div id="menu" class="menu">
    <div class="head">
      <h1 id="title">Valentine Outfitter</h1>
      <span id="wallet" class="wallet">$250.50</span>
    </div>
    <div id="notice" class="notice"></div>
    <div id="items" class="items"></div>
    <div class="foot">
      <span>Press Esc or Close</span>
      <button class="close" id="closeBtn">Close</button>
    </div>
  </div>
  <script>
    const res = typeof GetParentResourceName === 'function' ? GetParentResourceName() : 'scout_demo';
    const itemsEl = document.getElementById('items');
    const titleEl = document.getElementById('title');
    const walletEl = document.getElementById('wallet');
    const noticeEl = document.getElementById('notice');
    const menuEl = document.getElementById('menu');

    function flashNotice(text) {
      if (!text) return;
      noticeEl.textContent = text;
      noticeEl.style.display = 'block';
    }

    function render(data) {
      if (data.title) titleEl.textContent = data.title;
      if (typeof data.cash === 'number') walletEl.textContent = '$' + data.cash.toFixed(2);
      if (data.message) flashNotice(data.message);
      const list = data.locations || [
        { name: 'Arabian Saddlebag', price: 45 },
        { name: 'Camp Stew Pot', price: 25 },
        { name: 'Lantern Oil', price: 8 }
      ];
      itemsEl.innerHTML = '';
      list.forEach((loc, idx) => {
        const btn = document.createElement('button');
        btn.className = 'item';
        btn.innerHTML = '<span>' + loc.name + '</span><span style="color:#9fd8ae;font-family:monospace">$' + (loc.price || 10) + '</span>';
        btn.onclick = async () => {
          const r = await fetch('https://' + res + '/selectItem', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ index: idx + 1, name: loc.name, price: loc.price })
          });
          const resp = await r.json().catch(() => ({}));
          if (resp.message) flashNotice(resp.message);
          if (typeof resp.cash === 'number') walletEl.textContent = '$' + resp.cash.toFixed(2);
        };
        itemsEl.appendChild(btn);
      });
    }

    window.addEventListener('message', (ev) => {
      const d = ev.data || {};
      if (d.action === 'close') { menuEl.style.opacity = '0.22'; menuEl.style.transform = 'scale(0.98)'; return; }
      menuEl.style.opacity = '1';
      menuEl.style.transform = 'scale(1)';
      render(d);
    });

    window.addEventListener('keydown', (ev) => {
      if (ev.key === 'Escape') {
        fetch('https://' + res + '/close', { method: 'POST', body: JSON.stringify({ reason: 'escape' }) });
        menuEl.style.opacity = '0.22';
      }
    });

    document.getElementById('closeBtn').onclick = () => {
      fetch('https://' + res + '/close', { method: 'POST', body: JSON.stringify({ reason: 'user' }) });
      menuEl.style.opacity = '0.22';
    };
    render({});
  <\/script>
</body>
</html>`;
/* eslint-enable no-useless-escape */

const compiledDesignHtml = computed(() =>
  compileVisualNuiHtml(designWidgets.value, props.resourceName)
);

// True when the preview shows the HTML file from the editor rather than the design.
const showingOwnFile = computed(() => !designDirty.value && Boolean(props.htmlContent?.trim()));

/**
 * Files the page links to: relative paths such as `style.css`, absolute paths such as `/app.js`,
 * and game-only addresses (`nui://...`, `https://cfx-nui-<resource>/...`). Web addresses are left out.
 */
function findLinkedFiles(html: string): string[] {
  const found = new Set<string>();
  const tagRe =
    /<(?:script|img|link|source|video|audio|iframe|embed)\b[^>]*?\s(?:src|href)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi;
  // Look at the page's own tags only: not comments, and not HTML that a script builds as text.
  const markup = html
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/(<script\b[^>]*>)[\s\S]*?<\/script>/gi, '$1');
  let m: RegExpExecArray | null;
  while ((m = tagRe.exec(markup)) !== null) {
    const url = (m[1] ?? m[2] ?? m[3] ?? '').trim();
    if (!url || url.startsWith('#')) continue;
    if (/['"+${}<>\s]/.test(url)) continue;
    if (/^(?:data|blob|about|javascript|mailto):/i.test(url)) continue;
    if (/^(?:https?:)?\/\//i.test(url) && !/^(?:https?:)?\/\/cfx-nui-/i.test(url)) continue;
    found.add(url);
  }
  return Array.from(found);
}

const isGameOnlyAddress = (url: string) => /^(?:nui:|(?:https?:)?\/\/cfx-nui-)/i.test(url);

// True when the files next to the page are loaded too (the page is saved in the open folder).
const servesFolder = ref(false);

const linkedFiles = computed(() => {
  if (!showingOwnFile.value) return [];
  const files = findLinkedFiles(props.htmlContent);
  return servesFolder.value ? files.filter(isGameOnlyAddress) : files;
});
const linkedFilesNote = computed(() => {
  const files = linkedFiles.value;
  if (files.length === 0) return '';
  const shown = files.slice(0, 3).join(', ');
  const more = files.length > 3 ? ` and ${files.length - 3} more` : '';
  if (servesFolder.value) {
    return `These addresses work in RedM but not in this preview: ${shown}${more}. Link the file with a relative path, such as css/style.css, to see it here.`;
  }
  return `This page is not saved in your folder, so the files it links to are not loaded: ${shown}${more}.`;
});

/**
 * Adds the helper script without pushing the page into quirks mode: right after the opening
 * `<head ...>` tag when there is one (any case, with or without attributes), otherwise after
 * `<html ...>`, otherwise after the doctype. A page with no doctype is in quirks mode in the game
 * too, so there the script simply goes first.
 */
function injectShim(html: string, shim: string): string {
  const after = (m: RegExpExecArray) => html.slice(0, m.index + m[0].length) + shim + html.slice(m.index + m[0].length);
  const head = /<head(?:\s[^>]*)?>/i.exec(html);
  if (head) return after(head);
  const root = /<html(?:\s[^>]*)?>/i.exec(html);
  if (root) return after(root);
  const doctype = /<!doctype[^>]*>/i.exec(html);
  if (doctype) return after(doctype);
  return shim + html;
}

// Stand-in for the game's side of the interface: `GetParentResourceName`, and `fetch('https://<resource>/<action>')`
// calls that are passed to this panel and answered with a test reply.
const srcDoc = computed(() => {
  const base = showingOwnFile.value
    ? props.htmlContent
    : compiledDesignHtml.value || DEFAULT_DEMO_HTML;
  const safeRes = props.resourceName.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_preview';
  /* eslint-disable no-useless-escape -- a bare closing script tag here would end this Vue file's own script block */
  const shim = `<script>
    window.__scoutPreview = true;
    window.GetParentResourceName = () => '${safeRes}';
    const __pendingCbs = new Map();
    let __cbSeq = 1;
    window.addEventListener('message', (ev) => {
      if (ev.data && ev.data.__scoutNuiResp) {
        const resolver = __pendingCbs.get(ev.data.reqId);
        if (resolver) {
          __pendingCbs.delete(ev.data.reqId);
          resolver(ev.data);
        }
      } else if (ev.data && ev.data.__scoutSimulateEsc) {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }));
      }
    });
    const __origFetch = window.fetch.bind(window);
    window.fetch = async (url, opts) => {
      const s = String(url);
      if (s.startsWith('https://${safeRes}/') || s.startsWith('http://${safeRes}/')) {
        const endpoint = s.split('/').slice(3).join('/');
        const reqId = 'cb_' + (__cbSeq++);
        const body = opts && opts.body ? String(opts.body) : '{}';
        const resp = await new Promise((resolve) => {
          __pendingCbs.set(reqId, resolve);
          window.parent.postMessage({ __scoutNuiCb: true, reqId, endpoint, body }, '*');
          setTimeout(() => {
            if (__pendingCbs.has(reqId)) {
              __pendingCbs.delete(reqId);
              resolve({ status: 504, responseJson: '{"ok":false,"sample":true,"message":"Preview timed out"}' });
            }
          }, 2500);
        });
        return new Response(resp.responseJson || '{"ok":false,"sample":true}', {
          status: resp.status || 200,
          headers: { 'Content-Type': 'application/json' }
        });
      }
      return __origFetch(url, opts);
    };
  <\/script>`;
  /* eslint-enable no-useless-escape */
  return injectShim(base, shim);
});

const frameKey = ref(0);
watch(
  () => props.reloadNonce,
  () => {
    frameKey.value++;
  }
);

/**
 * In the desktop app the page is served from its own address (scout-preview), next to the files
 * it links to and under its own relaxed security rules, so the IDE window can keep strict ones.
 * A page shown from a string (`srcdoc`) would inherit the IDE's rules and break. The browser build
 * has no such address and keeps using `srcdoc`.
 */
const useOwnAddress = isTauriRuntime();
const frameSrc = ref('');
let publishSeq = 0;

function previewUrl(pagePath: string, version: number): string {
  // The base is `http://scout-preview.localhost/` on Windows and `scout-preview://localhost/` elsewhere.
  const base = convertFileSrc('', 'scout-preview').replace(/\/?$/, '/');
  const path = pagePath.split('/').map(encodeURIComponent).join('/');
  return `${base}${path}?v=${version}`;
}

async function publishPage() {
  if (!useOwnAddress) return;
  const seq = ++publishSeq;
  try {
    const target = await invoke<{ pagePath: string; servesFolder: boolean }>('set_interface_preview_cmd', {
      workspaceRoot: props.workspaceRoot ?? null,
      htmlPath: showingOwnFile.value ? props.htmlPath ?? null : null,
      html: srcDoc.value,
    });
    if (seq !== publishSeq) return;
    servesFolder.value = target.servesFolder;
    frameSrc.value = previewUrl(target.pagePath, seq);
  } catch (err) {
    if (seq !== publishSeq) return;
    servesFolder.value = false;
    frameSrc.value = '';
    announce(`The preview could not be shown: ${err instanceof Error ? err.message : String(err)}`);
  }
}

// Reload (frameKey) needs no new publish: the new frame loads the same address afresh.
watch([srcDoc, () => props.htmlPath, () => props.workspaceRoot], publishPage, { immediate: true });

const filteredNetworkLog = computed(() => {
  const q = networkFilter.value.trim().toLowerCase();
  if (!q) return networkLog.value;
  return networkLog.value.filter(
    (e) =>
      e.endpoint.toLowerCase().includes(q) ||
      e.payload.toLowerCase().includes(q) ||
      (e.response && e.response.toLowerCase().includes(q))
  );
});

function pushNetworkEntry(entry: NuiNetworkEntry) {
  networkLog.value.unshift(entry);
  if (networkLog.value.length > 60) networkLog.value.pop();
}

/** The `action` a NUI message names, for the network log; "payload" when it names none. */
function messageAction(msg: unknown): string {
  if (msg && typeof msg === 'object' && 'action' in msg) {
    const action = (msg as { action: unknown }).action;
    if (typeof action === 'string' || typeof action === 'number') return String(action);
  }
  return 'payload';
}

function dispatchPayload(rawJson: string, label?: string) {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawJson);
  } catch (err) {
    const detail = err instanceof Error && err.message ? ` (${err.message})` : '';
    sendError.value = `Nothing was sent, because this is not valid JSON. Check for a missing comma, quote or bracket.${detail}`;
    return;
  }
  sendError.value = '';
  const pretty = JSON.stringify(parsed, null, 2);
  iframeRef.value?.contentWindow?.postMessage(parsed, '*');
  pushNetworkEntry({
    id: `out-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    dir: 'lua-to-nui',
    time: new Date().toLocaleTimeString(),
    endpoint: label || `SendNUIMessage(${messageAction(parsed)})`,
    payload: pretty,
    status: 200,
    latencyMs: 1,
  });
}

function sendNuiMessage() {
  dispatchPayload(msgPayload.value);
}

function replayEntry(entry: NuiNetworkEntry) {
  if (entry.dir === 'lua-to-nui') {
    msgPayload.value = entry.payload;
    dispatchPayload(entry.payload, `Replay · ${entry.endpoint.replace(/^Replay · /, '')}`);
  } else {
    // Open the test reply for this action, creating one if there is none yet
    const cbName = entry.endpoint;
    const existing = mockRules.value.find((m) => m.endpoint === cbName);
    if (!existing) {
      mockRules.value.unshift({
        id: `m-${Date.now()}`,
        endpoint: cbName,
        responseJson: entry.response || JSON.stringify({ ok: true }, null, 2),
        delayMs: 50,
      });
    }
    inspectorTab.value = 'mocks';
  }
}

async function copyLuaStub(entry: NuiNetworkEntry) {
  let snippet = '';
  if (entry.dir === 'nui-to-lua') {
    snippet = `RegisterNUICallback('${entry.endpoint}', function(data, cb)\n    -- Payload: ${entry.payload.replace(/\s+/g, ' ').slice(0, 120)}\n    cb({ ok = true })\nend)`;
  } else {
    snippet = `SendNUIMessage(${entry.payload})`;
  }
  try {
    await navigator.clipboard.writeText(snippet);
  } catch {
    announce('Could not copy to the clipboard.');
    return;
  }
  announce('Copied the Lua code.');
  copiedId.value = entry.id;
  window.setTimeout(() => {
    if (copiedId.value === entry.id) copiedId.value = null;
  }, 1500);
}

function isValidJson(text: string): boolean {
  if (!text.trim()) return true;
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

function simulateEscapeKey() {
  iframeRef.value?.contentWindow?.postMessage({ __scoutSimulateEsc: true }, '*');
}

function applyPreset(kind: 'open' | 'close' | 'hud' | 'notify') {
  if (kind === 'open') {
    msgPayload.value = JSON.stringify(
      {
        action: 'open',
        title: 'Valentine Frontier Outfitter',
        cash: 412.75,
        gold: 4.5,
        locations: [
          { name: 'Arabian Saddlebag', price: 45 },
          { name: 'Camp Stew Pot', price: 25 },
          { name: 'Lantern Oil', price: 8 },
        ],
      },
      null,
      2
    );
  } else if (kind === 'close') {
    msgPayload.value = JSON.stringify({ action: 'close' }, null, 2);
  } else if (kind === 'notify') {
    msgPayload.value = JSON.stringify(
      { action: 'notify', message: 'Your horse is stabled in Valentine.', cash: 412.75 },
      null,
      2
    );
  } else {
    msgPayload.value = JSON.stringify(
      { action: 'hud:update', health: 92, stamina: 76, tempF: 68, cash: 412.75, gold: 4.5 },
      null,
      2
    );
  }
  sendNuiMessage();
}

function addMockRule() {
  const ep = newMockEndpoint.value.trim().replace(/^\/+/, '');
  if (!ep) return;
  mockRules.value.unshift({
    id: `m-${Date.now()}`,
    endpoint: ep,
    responseJson: JSON.stringify({ ok: true }, null, 2),
    delayMs: 40,
  });
  newMockEndpoint.value = '';
}

function removeMockRule(id: string) {
  mockRules.value = mockRules.value.filter((m) => m.id !== id);
}

function handleWidgetsUpdate(next: NuiWidget[]) {
  designWidgets.value = next;
  designDirty.value = true;
}

function pushDesignToHtmlTab() {
  emit('sync-html', compiledDesignHtml.value);
}

function generateLuaBridgeTab() {
  emit('generate-lua', compileVisualNuiLuaBridge(designWidgets.value, props.resourceName));
}

function wireAllNuiStack() {
  emit('wire-all', {
    html: compiledDesignHtml.value,
    lua: compileVisualNuiLuaBridge(designWidgets.value, props.resourceName),
  });
}

function onWindowMessage(ev: MessageEvent) {
  // Only listen to this preview's own frame. Any other window or frame is ignored.
  const frameWindow = iframeRef.value?.contentWindow;
  if (!frameWindow || ev.source !== frameWindow) return;
  if (!ev.data || !ev.data.__scoutNuiCb) return;
  const { reqId, endpoint, body } = ev.data as { reqId: string; endpoint: string; body: string };
  const rule = mockRules.value.find((m) => m.endpoint === endpoint);
  const delay = rule ? Math.max(0, Number(rule.delayMs) || 0) : 15;
  const sample=rule?.responseJson?.trim()
  const responseJson=sample||JSON.stringify({ok:false,sample:true,message:'There is no sample reply for this action.'})
  const status=sample?200:501
  const version=publishSeq,frame=frameKey.value
  if(typeof body!=='string'||typeof endpoint!=='string'||body.length>1_000_000)return

  window.setTimeout(() => {
    if(version!==publishSeq||frame!==frameKey.value||iframeRef.value?.contentWindow!==frameWindow)return
    frameWindow.postMessage(
      { __scoutNuiResp: true, reqId, status, responseJson },
      '*'
    );
    let prettyBody = body;
    try {
      prettyBody = JSON.stringify(JSON.parse(body), null, 2);
    } catch {
      // keep raw
    }
    pushNetworkEntry({
      id: `in-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      dir: 'nui-to-lua',
      time: new Date().toLocaleTimeString(),
      endpoint,
      payload: prettyBody,
      response: responseJson,
      status,
      latencyMs: delay,
    });
  }, delay);
}

onMounted(() => window.addEventListener('message', onWindowMessage));
onBeforeUnmount(() => {
  window.removeEventListener('message', onWindowMessage);
  window.clearTimeout(statusTimer);
});
</script>

<template>
  <div class="nui-sandbox">
    <div class="nui-bar">
      <div class="seg mode-seg" role="group" aria-label="Design or preview" title="Design or preview">
        <button type="button" :class="{ active: studioMode === 'design' }" :aria-pressed="studioMode === 'design'" @click="studioMode = 'design'">
          <PenTool :size="11" aria-hidden="true" /> Design
        </button>
        <button type="button" :class="{ active: studioMode === 'preview' }" :aria-pressed="studioMode === 'preview'" @click="studioMode = 'preview'">
          <Eye :size="11" aria-hidden="true" /> Preview
        </button>
      </div>

      <span class="mono title" title="Resource name">{{ resourceName }}</span>

      <div v-if="studioMode === 'preview'" class="seg" role="group" aria-label="Preview size" title="Preview size">
        <button type="button" :class="{ active: viewport === 'full' }" :aria-pressed="viewport === 'full'" title="Fill the space" @click="viewport = 'full'"><Maximize2 :size="11" aria-hidden="true" /> Fill</button>
        <button type="button" :class="{ active: viewport === '1080p' }" :aria-pressed="viewport === '1080p'" title="Widescreen, 16:9" @click="viewport = '1080p'"><Monitor :size="11" aria-hidden="true" /> 16:9</button>
        <button type="button" :class="{ active: viewport === 'ultrawide' }" :aria-pressed="viewport === 'ultrawide'" title="Ultrawide, 21:9" @click="viewport = 'ultrawide'">21:9</button>
        <button type="button" :class="{ active: viewport === 'compact' }" :aria-pressed="viewport === 'compact'" title="A small window" @click="viewport = 'compact'">Small</button>
      </div>

      <button
        v-else
        type="button"
        class="tool-btn"
        :class="{ active: snapGrid }"
        :aria-pressed="snapGrid"
        title="Line elements up to an 8-pixel grid while you move or resize them"
        @click="snapGrid = !snapGrid"
      >
        <Grid :size="12" aria-hidden="true" /> Snap to Grid
      </button>

      <div class="seg" role="group" aria-label="Background behind the interface" title="Background behind the interface">
        <button type="button" :class="{ active: backdrop === 'frontier' }" :aria-pressed="backdrop === 'frontier'" @click="backdrop = 'frontier'">Sunset</button>
        <button type="button" :class="{ active: backdrop === 'dark' }" :aria-pressed="backdrop === 'dark'" @click="backdrop = 'dark'">Dark</button>
        <button type="button" :class="{ active: backdrop === 'checker' }" :aria-pressed="backdrop === 'checker'" @click="backdrop = 'checker'">Transparent</button>
      </div>

      <div class="spacer"></div>

      <template v-if="studioMode === 'preview'">
        <button type="button" class="tool-btn" title="Sends the Esc key to the interface, as if the player pressed it" @click="simulateEscapeKey">
          <Keyboard :size="12" aria-hidden="true" /> Press Esc
        </button>
        <button type="button" class="tool-btn" title="Reload the preview" @click="frameKey++">
          <RefreshCw :size="12" aria-hidden="true" /> Reload
        </button>
      </template>
      <template v-else>
        <button type="button" class="tool-btn acc" title="Try your design in the preview" @click="studioMode = 'preview'">
          <Eye :size="12" aria-hidden="true" /> Try It Out
        </button>
      </template>
    </div>

    <p v-if="studioMode === 'preview' && linkedFilesNote" class="stage-note" role="note">
      {{ linkedFilesNote }}
    </p>

    <NuiVisualDesigner
      v-if="studioMode === 'design'"
      :model-value="designWidgets"
      :resource-name="resourceName"
      :backdrop="backdrop"
      :snap-grid="snapGrid"
      @update:model-value="handleWidgetsUpdate"
      @push-html="pushDesignToHtmlTab"
      @generate-lua="generateLuaBridgeTab"
      @wire-all="wireAllNuiStack"
      @switch-preview="studioMode = 'preview'"
    />

    <div v-else class="nui-body">
      <div class="stage-wrap" :class="`bg-${backdrop}`">
        <iframe
          v-if="useOwnAddress"
          :key="`own-${frameKey}`"
          ref="iframeRef"
          :src="frameSrc || 'about:blank'"
          sandbox="allow-scripts"
          title="Interface preview"
          class="nui-frame"
          :class="`vp-${viewport}`"
        ></iframe>
        <iframe
          v-else
          :key="frameKey"
          ref="iframeRef"
          :srcdoc="srcDoc"
          sandbox="allow-scripts"
          title="Interface preview"
          class="nui-frame"
          :class="`vp-${viewport}`"
        ></iframe>
      </div>

      <!-- Tools for trying the interface: send it a message, watch what it sends, set test replies -->
      <aside class="nui-controls" aria-label="Preview tools">
        <div class="insp-tabs" role="group" aria-label="Preview tools">
          <button type="button" :class="{ active: inspectorTab === 'composer' }" :aria-pressed="inspectorTab === 'composer'" @click="inspectorTab = 'composer'">
            <Send :size="11" aria-hidden="true" /> Send
          </button>
          <button type="button" :class="{ active: inspectorTab === 'network' }" :aria-pressed="inspectorTab === 'network'" @click="inspectorTab = 'network'">
            <Activity :size="11" aria-hidden="true" /> Activity
            <span v-if="networkLog.length" class="tab-pill">{{ networkLog.length }}</span>
          </button>
          <button type="button" :class="{ active: inspectorTab === 'mocks' }" :aria-pressed="inspectorTab === 'mocks'" @click="inspectorTab = 'mocks'">
            <SlidersHorizontal :size="11" aria-hidden="true" /> Test Replies
          </button>
        </div>

        <!-- Tab 1: send a message to the interface, with the latest activity under it -->
        <template v-if="inspectorTab === 'composer'">
          <div class="ctrl-head">
            <span>Message from Lua</span>
            <div class="presets" role="group" aria-label="Sample messages">
              <button type="button" title="Send a sample message that opens the interface" @click="applyPreset('open')">Open</button>
              <button type="button" title="Send a sample notice" @click="applyPreset('notify')">Notice</button>
              <button type="button" title="Send sample health, stamina and money values" @click="applyPreset('hud')">Stats</button>
              <button type="button" title="Send a message that closes the interface" @click="applyPreset('close')">Close</button>
            </div>
          </div>
          <p class="empty-hint">The same data your Lua sends with <code>SendNUIMessage</code>, written as JSON.</p>
          <textarea
            v-model="msgPayload"
            class="json-area"
            spellcheck="false"
            aria-label="Message to send, as JSON"
            :aria-invalid="sendError ? 'true' : undefined"
          ></textarea>
          <p v-if="sendError" class="send-error" role="alert">{{ sendError }}</p>
          <button type="button" class="btn-primary" @click="sendNuiMessage">
            <Send :size="12" aria-hidden="true" /> Send to Interface
          </button>

          <LocalPresets kind="messages" :scope="[workspaceRoot,htmlPath,resourceName].join('|')" :value="msgPayload" @use="msgPayload=$event;sendNuiMessage()" />
          <div class="ctrl-head cb-head">
            <span>Latest activity ({{ networkLog.length }})</span>
            <button
              v-if="networkLog.length"
              type="button"
              class="clear-btn"
              title="Clear the activity list"
              aria-label="Clear the activity list"
              @click="networkLog = []"
            >
              <Trash2 :size="12" aria-hidden="true" />
            </button>
          </div>
          <div class="cb-list">
            <div v-if="networkLog.length === 0" class="empty-hint">
              Nothing yet. Click a button in the preview or send a message, and it shows up here.
            </div>
            <div v-for="entry in networkLog.slice(0, 12)" :key="entry.id" class="cb-row">
              <div class="cb-top">
                <span class="dir-pill" :class="entry.dir === 'lua-to-nui' ? 'out' : 'in'">
                  <ArrowUpRight v-if="entry.dir === 'lua-to-nui'" :size="10" aria-hidden="true" />
                  <ArrowDownLeft v-else :size="10" aria-hidden="true" />
                  {{ entry.dir === 'lua-to-nui' ? 'From Lua' : 'To Lua' }}
                </span>
                <span class="mono cb-ep">{{ entry.endpoint }}</span>
                <div class="cb-mini-actions">
                  <button
                    type="button"
                    class="mini-ico"
                    :title="entry.dir === 'lua-to-nui' ? 'Send this again' : 'Set the test reply for this'"
                    :aria-label="entry.dir === 'lua-to-nui' ? `Send ${entry.endpoint} again` : `Set the test reply for ${entry.endpoint}`"
                    @click="replayEntry(entry)"
                  >
                    <RotateCcw :size="10" aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    class="mini-ico"
                    title="Copy as Lua"
                    :aria-label="`Copy ${entry.endpoint} as Lua`"
                    @click="copyLuaStub(entry)"
                  >
                    <Check v-if="copiedId === entry.id" :size="10" class="ok" aria-hidden="true" />
                    <Copy v-else :size="10" aria-hidden="true" />
                  </button>
                </div>
              </div>
              <code class="mono cb-body">{{ entry.payload }}</code>
            </div>
          </div>
        </template>

        <!-- Tab 2: everything sent in either direction -->
        <template v-else-if="inspectorTab === 'network'">
          <div class="net-filter-row">
            <input v-model="networkFilter" placeholder="Filter by name or content" aria-label="Filter the activity list" />
            <button
              v-if="networkLog.length"
              type="button"
              class="clear-btn"
              title="Clear the activity list"
              aria-label="Clear the activity list"
              @click="networkLog = []"
            >
              <Trash2 :size="12" aria-hidden="true" />
            </button>
          </div>
          <div class="cb-list">
            <div v-if="networkLog.length === 0" class="empty-hint">
              Nothing yet. Click a button in the preview, or send a message from the Send tab.
            </div>
            <div v-else-if="filteredNetworkLog.length === 0" class="empty-hint">
              Nothing matches that filter. Try a shorter word.
            </div>
            <div
              v-for="entry in filteredNetworkLog"
              :key="entry.id"
              class="cb-row"
              :class="{ clickable: Boolean(entry.response), selected: selectedNetId === entry.id }"
              @click="selectedNetId = selectedNetId === entry.id ? null : entry.id"
            >
              <component
                :is="entry.response ? 'button' : 'div'"
                class="cb-top cb-toggle"
                :type="entry.response ? 'button' : undefined"
                :aria-expanded="entry.response ? selectedNetId === entry.id : undefined"
                :title="entry.response ? (selectedNetId === entry.id ? 'Hide the reply' : 'Show the reply') : undefined"
              >
                <span class="dir-pill" :class="entry.dir === 'lua-to-nui' ? 'out' : 'in'">
                  {{ entry.dir === 'lua-to-nui' ? 'From Lua' : 'To Lua' }}
                </span>
                <span class="mono cb-ep">{{ entry.endpoint }}</span>
                <span v-if="entry.dir === 'nui-to-lua'" class="muted mono" title="Delay before the reply">{{ entry.latencyMs }} ms</span>
              </component>
              <pre class="mono cb-pre">{{ entry.payload }}</pre>
              <template v-if="entry.response && selectedNetId === entry.id">
                <div class="resp-label">Pretend reply from Lua</div>
                <pre class="mono cb-pre resp">{{ entry.response }}</pre>
              </template>
              <div class="cb-foot">
                <span class="muted mono">{{ entry.time }}</span>
                <div class="cb-mini-actions">
                  <button type="button" class="pill-mini" @click.stop="replayEntry(entry)">
                    <RotateCcw :size="10" aria-hidden="true" /> {{ entry.dir === 'lua-to-nui' ? 'Send Again' : 'Edit Test Reply' }}
                  </button>
                  <button type="button" class="pill-mini" @click.stop="copyLuaStub(entry)">
                    <Check v-if="copiedId === entry.id" :size="10" class="ok" aria-hidden="true" />
                    <Copy v-else :size="10" aria-hidden="true" /> Copy Lua
                  </button>
                </div>
              </div>
            </div>
          </div>
        </template>

        <!-- Tab 3: what Lua "answers" when the interface calls it -->
        <template v-else>
          <p class="empty-hint">
            Choose what Lua answers when the interface calls it. Add the action name a button sends, then write
            the reply as JSON. The preview uses these in place of your <code>RegisterNUICallback</code> code.
          </p>
          <div class="net-filter-row">
            <input
              v-model="newMockEndpoint"
              placeholder="Action name, for example: buyHorse"
              aria-label="Action name for a new test reply"
              @keydown.enter="addMockRule"
            />
            <button type="button" class="add-mock-btn" @click="addMockRule"><Plus :size="12" aria-hidden="true" /> Add</button>
          </div>
          <div class="cb-list">
            <p v-if="mockRules.length === 0" class="empty-hint">
              No test replies yet. Unassigned actions return a sample error.
            </p>
            <div v-for="rule in mockRules" :key="rule.id" class="mock-card">
              <div class="mock-head">
                <span class="mono ok">/{{ rule.endpoint }}</span>
                <label class="delay-label" title="How long to wait before replying, in milliseconds">
                  <input
                    v-model.number="rule.delayMs"
                    type="number"
                    min="0"
                    max="2000"
                    step="10"
                    :aria-label="`Delay before the reply to ${rule.endpoint}, in milliseconds`"
                  />
                  <span>ms</span>
                </label>
                <button
                  type="button"
                  class="clear-btn"
                  title="Remove this test reply"
                  :aria-label="`Remove the test reply for ${rule.endpoint}`"
                  @click="removeMockRule(rule.id)"
                >
                  <Trash2 :size="11" aria-hidden="true" />
                </button>
              </div>
              <textarea
                v-model="rule.responseJson"
                class="mock-json"
                rows="3"
                spellcheck="false"
                :aria-label="`Reply to ${rule.endpoint}, as JSON`"
                :aria-invalid="isValidJson(rule.responseJson) ? undefined : 'true'"
              ></textarea>
              <p v-if="!isValidJson(rule.responseJson)" class="send-error">
                This reply is not valid JSON, so the interface cannot read it. Check for a missing comma, quote or bracket.
              </p>
            </div>
          </div>
        </template>

        <p class="status-line" role="status">{{ statusLine }}</p>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.nui-sandbox {
  display: flex;
  flex-direction: column;
  height: 100%;
  background: var(--code);
}
.nui-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 6px 12px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
}
.title { font-size: 12px; color: var(--text); white-space: nowrap; }
.mono { font-family: var(--mono); }

/* One clear keyboard focus ring for everything in the preview. */
.nui-sandbox button:focus-visible,
.nui-sandbox input:focus-visible,
.nui-sandbox textarea:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.nui-sandbox .cb-list button:focus-visible,
.nui-sandbox .cb-list input:focus-visible,
.nui-sandbox .cb-list textarea:focus-visible { outline-offset: -2px; }

.stage-note {
  margin: 0;
  padding: 6px 12px;
  font-size: 11.5px;
  line-height: 1.45;
  color: var(--warn);
  background: var(--warn-bg);
  border-bottom: 1px solid var(--warn-line);
  overflow-wrap: anywhere;
}
.muted { color: var(--muted); font-size: 10.5px; }
.ok { color: var(--ok); }
.spacer { flex: 1; }
.seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border-radius: 6px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.seg button {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: none;
  background: transparent;
  color: var(--muted);
  padding: 3px 7px;
  border-radius: 4px;
  font-size: 11px;
  cursor: pointer;
}
/* The chosen option is bold and underlined as well as coloured. */
.seg button.active {
  background: var(--acc-soft);
  color: var(--acc);
  font-weight: 600;
  box-shadow: inset 0 -2px 0 var(--acc);
}
.tool-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 9px;
  border-radius: 6px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text);
  font-size: 11px;
  cursor: pointer;
  white-space: nowrap;
}
.tool-btn:hover { border-color: var(--acc-border); }
.tool-btn.active {
  background: var(--acc-soft);
  border-color: var(--acc-border);
  color: var(--acc);
  font-weight: 600;
  box-shadow: inset 0 -2px 0 var(--acc);
}
.tool-btn.acc { background: var(--acc); border-color: var(--acc); color: var(--on-acc); font-weight: 600; }

.nui-body {
  flex: 1;
  display: grid;
  grid-template-columns: 1fr 310px;
  min-height: 0;
  overflow: hidden;
}
.stage-wrap {
  display: grid;
  place-items: center;
  overflow: auto;
  padding: 12px;
}
.bg-dark { background: #0d0c0b; }
.bg-frontier {
  background: linear-gradient(180deg, #1c1a2b 0%, #3b2335 38%, #8a3a2e 72%, #241410 100%);
}
.bg-checker {
  background-color: #181716;
  background-image:
    linear-gradient(45deg, #22201e 25%, transparent 25%),
    linear-gradient(-45deg, #22201e 25%, transparent 25%),
    linear-gradient(45deg, transparent 75%, #22201e 75%),
    linear-gradient(-45deg, transparent 75%, #22201e 75%);
  background-size: 20px 20px;
  background-position: 0 0, 0 10px, 10px -10px, -10px 0;
}

.nui-frame {
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 8px;
  background: transparent;
}
.vp-full { width: 100%; height: 100%; }
.vp-1080p { width: 960px; height: 540px; max-width: 100%; max-height: 100%; }
.vp-ultrawide { width: 1050px; height: 450px; max-width: 100%; max-height: 100%; }
.vp-compact { width: 460px; height: 520px; max-width: 100%; max-height: 100%; }

.nui-controls {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 8px 10px;
  background: var(--bar);
  border-left: 1px solid var(--line);
  min-height: 0;
}
.insp-tabs {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 3px;
  padding: 2px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.insp-tabs button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 5px 6px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--muted);
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
}
.insp-tabs button.active {
  background: var(--surface);
  color: var(--text);
  font-weight: 600;
  box-shadow: var(--hairline), inset 0 -2px 0 var(--acc);
}
.tab-pill {
  font-family: var(--mono);
  font-size: 9.5px;
  padding: 0 4px;
  border-radius: 999px;
  background: var(--acc-soft);
  color: var(--acc);
}

.ctrl-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 10.5px;
  font-weight: 700;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--faint);
}
.presets { display: flex; gap: 3px; }
.presets button {
  border: 1px solid var(--line2);
  background: var(--subtle);
  color: var(--text2);
  border-radius: 4px;
  padding: 2px 6px;
  font-size: 10px;
  cursor: pointer;
}
.presets button:hover { border-color: var(--acc-border); color: var(--acc); }
.json-area {
  height: 130px;
  resize: vertical;
  background: var(--code);
  border: 1px solid var(--line2);
  border-radius: 7px;
  color: var(--text);
  font-family: var(--mono);
  font-size: 11px;
  padding: 8px;
}
.json-area[aria-invalid='true'],
.mock-json[aria-invalid='true'] { border-color: var(--err); }
.send-error { margin: 0; font-size: 11px; line-height: 1.45; color: var(--err); overflow-wrap: anywhere; }
.status-line { margin: 0; min-height: 0; font-size: 11px; color: var(--muted); }
/* Kept in the page while empty, so screen readers announce the next message. */
.status-line:empty { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
.btn-primary {
  display: inline-flex;
  justify-content: center;
  align-items: center;
  gap: 6px;
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  border-radius: 7px;
  padding: 7px 10px;
  font-weight: 600;
  font-size: 12px;
  cursor: pointer;
}
.cb-head { margin-top: 2px; }
.clear-btn { background: transparent; border: none; color: var(--muted); cursor: pointer; padding: 2px; }
.clear-btn:hover { color: var(--err); }
.empty-hint { color: var(--muted); font-size: 11.5px; line-height: 1.48; margin: 0; }
.empty-hint code { font-family: var(--mono); color: var(--text2); font-size: 10.5px; }

.net-filter-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.net-filter-row input {
  flex: 1;
  min-width: 0;
  padding: 6px 8px;
  border-radius: 6px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-size: 11.5px;
}
.add-mock-btn {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 5px 9px;
  border-radius: 6px;
  border: 1px solid var(--acc-border);
  background: var(--acc-soft);
  color: var(--acc);
  font-size: 11px;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
}

.cb-list {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.cb-row {
  padding: 7px 8px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.cb-row.clickable { cursor: pointer; }
.cb-row.selected { border-color: var(--acc-border); background: var(--surface); }
.cb-top { display: flex; align-items: center; gap: 5px; }
/* The top line of an activity row. It is a button when there is a reply to show or hide. */
.cb-toggle {
  width: 100%;
  padding: 0;
  border: none;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
}
button.cb-toggle { cursor: pointer; border-radius: 4px; }
.dir-pill {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 700;
  padding: 1px 5px;
  border-radius: 4px;
  flex-shrink: 0;
}
.dir-pill.out { background: var(--info-bg); color: var(--info); border: 1px solid var(--info-line); }
.dir-pill.in { background: var(--ok-bg); color: var(--ok); border: 1px solid var(--ok-line); }
.cb-ep {
  flex: 1;
  min-width: 0;
  font-size: 11px;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cb-mini-actions { display: flex; align-items: center; gap: 3px; flex-shrink: 0; }
.mini-ico {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border-radius: 4px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.mini-ico:hover { background: var(--chip); color: var(--text); border-color: var(--line2); }
.cb-body {
  font-size: 10.5px;
  color: var(--text2);
  word-break: break-word;
  white-space: pre-wrap;
  max-height: 54px;
  overflow: hidden;
}
.cb-pre {
  margin: 0;
  padding: 5px 7px;
  border-radius: 5px;
  background: var(--code);
  font-size: 10.5px;
  color: var(--text2);
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 120px;
  overflow-y: auto;
}
.cb-pre.resp { border-left: 2px solid var(--ok); }
.resp-label { font-size: 10px; color: var(--ok); font-weight: 600; }
.cb-foot { display: flex; justify-content: space-between; align-items: center; gap: 6px; }
.pill-mini {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text2);
  font-size: 10px;
  cursor: pointer;
}
.pill-mini:hover { border-color: var(--acc-border); color: var(--acc); }

.mock-card {
  padding: 7px 8px;
  border-radius: 7px;
  background: var(--subtle);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.mock-head {
  display: flex;
  align-items: center;
  gap: 6px;
}
.mock-head .ok { flex: 1; font-size: 11.5px; font-weight: 600; }
.delay-label {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 10.5px;
  color: var(--muted);
}
.delay-label input {
  width: 48px;
  padding: 2px 4px;
  border-radius: 4px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-family: var(--mono);
  font-size: 10.5px;
}
.mock-json {
  width: 100%;
  resize: vertical;
  padding: 6px 7px;
  border-radius: 5px;
  border: 1px solid var(--line2);
  background: var(--code);
  color: var(--text);
  font-family: var(--mono);
  font-size: 10.5px;
}
</style>

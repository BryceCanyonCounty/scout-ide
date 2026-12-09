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

const props = defineProps<{
  resourceName: string;
  htmlContent: string;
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
      <span>Press ESC or Close</span>
      <button class="close" id="closeBtn">Close NUI</button>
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

// Bidirectional Cfx.re NUI runtime shim (`GetParentResourceName` + async mockable `fetch('https://<res>/<cb>')`)
const compiledDesignHtml = computed(() =>
  compileVisualNuiHtml(designWidgets.value, props.resourceName)
);

const srcDoc = computed(() => {
  const base =
    !designDirty.value && props.htmlContent?.trim()
      ? props.htmlContent
      : compiledDesignHtml.value || DEFAULT_DEMO_HTML;
  const safeRes = props.resourceName.replace(/[^a-zA-Z0-9_-]/g, '') || 'scout_preview';
  const shim = `<script>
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
              resolve({ status: 200, responseJson: '{"ok":true}' });
            }
          }, 2500);
        });
        return new Response(resp.responseJson || '{"ok":true}', {
          status: resp.status || 200,
          headers: { 'Content-Type': 'application/json' }
        });
      }
      return __origFetch(url, opts);
    };
  <\/script>`;
  if (base.includes('<head>')) {
    return base.replace('<head>', '<head>' + shim);
  }
  return shim + base;
});

const frameKey = ref(0);
watch(
  () => props.reloadNonce,
  () => {
    frameKey.value++;
  }
);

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

function dispatchPayload(rawJson: string, label?: string) {
  try {
    const parsed = JSON.parse(rawJson);
    const pretty = JSON.stringify(parsed, null, 2);
    iframeRef.value?.contentWindow?.postMessage(parsed, '*');
    pushNetworkEntry({
      id: `out-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
      dir: 'lua-to-nui',
      time: new Date().toLocaleTimeString(),
      endpoint: label || `SendNUIMessage(${parsed.action ?? 'payload'})`,
      payload: pretty,
      status: 200,
      latencyMs: 1,
    });
  } catch (err) {
    pushNetworkEntry({
      id: `err-${Date.now()}`,
      dir: 'lua-to-nui',
      time: new Date().toLocaleTimeString(),
      endpoint: 'JSON_PARSE_ERROR',
      payload: String(err),
      status: 400,
      latencyMs: 0,
    });
  }
}

function sendNuiMessage() {
  dispatchPayload(msgPayload.value);
}

function replayEntry(entry: NuiNetworkEntry) {
  if (entry.dir === 'lua-to-nui') {
    msgPayload.value = entry.payload;
    dispatchPayload(entry.payload, `Replay · ${entry.endpoint.replace(/^Replay · /, '')}`);
  } else {
    // Load intercepted NUI callback into mock rule editor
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

function copyLuaStub(entry: NuiNetworkEntry) {
  let snippet = '';
  if (entry.dir === 'nui-to-lua') {
    snippet = `RegisterNUICallback('${entry.endpoint}', function(data, cb)\n    -- Payload: ${entry.payload.replace(/\s+/g, ' ').slice(0, 120)}\n    cb({ ok = true })\nend)`;
  } else {
    snippet = `SendNUIMessage(${entry.payload})`;
  }
  navigator.clipboard?.writeText(snippet);
  copiedId.value = entry.id;
  window.setTimeout(() => {
    if (copiedId.value === entry.id) copiedId.value = null;
  }, 1500);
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
      { action: 'notify', message: 'Horse stabled safely in Valentine!', cash: 412.75 },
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
  if (!ev.data || !ev.data.__scoutNuiCb) return;
  const { reqId, endpoint, body } = ev.data as { reqId: string; endpoint: string; body: string };
  const rule = mockRules.value.find((m) => m.endpoint === endpoint);
  const delay = rule ? Math.max(0, Number(rule.delayMs) || 0) : 15;
  const responseJson = rule?.responseJson?.trim() || JSON.stringify({ ok: true });

  window.setTimeout(() => {
    iframeRef.value?.contentWindow?.postMessage(
      { __scoutNuiResp: true, reqId, status: 200, responseJson },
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
      status: 200,
      latencyMs: delay,
    });
  }, delay);
}

onMounted(() => window.addEventListener('message', onWindowMessage));
onBeforeUnmount(() => window.removeEventListener('message', onWindowMessage));
</script>

<template>
  <div class="nui-sandbox">
    <div class="nui-bar">
      <div class="seg mode-seg" title="Switch between Wix/Xcode Visual Designer & Live Interactive Preview">
        <button :class="{ active: studioMode === 'design' }" @click="studioMode = 'design'">
          <PenTool :size="11" /> Design
        </button>
        <button :class="{ active: studioMode === 'preview' }" @click="studioMode = 'preview'">
          <Eye :size="11" /> Live Preview
        </button>
      </div>

      <span class="mono title">{{ resourceName }}</span>

      <div v-if="studioMode === 'preview'" class="seg" title="Viewport Aspect Ratio">
        <button :class="{ active: viewport === 'full' }" @click="viewport = 'full'"><Maximize2 :size="11" /> Fill</button>
        <button :class="{ active: viewport === '1080p' }" @click="viewport = '1080p'"><Monitor :size="11" /> 16:9</button>
        <button :class="{ active: viewport === 'ultrawide' }" @click="viewport = 'ultrawide'">21:9</button>
        <button :class="{ active: viewport === 'compact' }" @click="viewport = 'compact'">HUD</button>
      </div>

      <button
        v-else
        class="tool-btn"
        :class="{ active: snapGrid }"
        title="Snap widgets to 8px grid"
        @click="snapGrid = !snapGrid"
      >
        <Grid :size="12" /> Snap 8px
      </button>

      <div class="seg" title="Stage Backdrop">
        <button :class="{ active: backdrop === 'frontier' }" @click="backdrop = 'frontier'">Frontier</button>
        <button :class="{ active: backdrop === 'dark' }" @click="backdrop = 'dark'">Dark</button>
        <button :class="{ active: backdrop === 'checker' }" @click="backdrop = 'checker'">Alpha</button>
      </div>

      <div class="spacer"></div>

      <template v-if="studioMode === 'preview'">
        <button class="tool-btn" title="Send Escape keydown event to NUI iframe" @click="simulateEscapeKey">
          <Keyboard :size="12" /> ESC
        </button>
        <button class="tool-btn" title="Reload NUI Sandbox" @click="frameKey++">
          <RefreshCw :size="12" /> Reload
        </button>
      </template>
      <template v-else>
        <button class="tool-btn acc" title="Test your visual layout interactively in Live Preview" @click="studioMode = 'preview'">
          <Eye :size="12" /> Test Live
        </button>
      </template>
    </div>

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
          :key="frameKey"
          ref="iframeRef"
          :srcdoc="srcDoc"
          sandbox="allow-scripts"
          class="nui-frame"
          :class="`vp-${viewport}`"
        ></iframe>
      </div>

      <!-- Pro NUI DevTools Inspector Dock -->
      <aside class="nui-controls">
        <div class="insp-tabs">
          <button :class="{ active: inspectorTab === 'composer' }" @click="inspectorTab = 'composer'">
            <Send :size="11" /> Message
          </button>
          <button :class="{ active: inspectorTab === 'network' }" @click="inspectorTab = 'network'">
            <Activity :size="11" /> Network
            <span v-if="networkLog.length" class="tab-pill">{{ networkLog.length }}</span>
          </button>
          <button :class="{ active: inspectorTab === 'mocks' }" @click="inspectorTab = 'mocks'">
            <SlidersHorizontal :size="11" /> Mocks
          </button>
        </div>

        <!-- TAB 1: SendNUIMessage Composer + Quick Live Feed -->
        <template v-if="inspectorTab === 'composer'">
          <div class="ctrl-head">
            <span>SendNUIMessage</span>
            <div class="presets">
              <button @click="applyPreset('open')">Open</button>
              <button @click="applyPreset('notify')">Toast</button>
              <button @click="applyPreset('hud')">HUD</button>
              <button @click="applyPreset('close')">Close</button>
            </div>
          </div>
          <textarea v-model="msgPayload" class="json-area" spellcheck="false"></textarea>
          <button class="btn-primary" @click="sendNuiMessage">
            <Send :size="12" /> Dispatch SendNUIMessage
          </button>

          <div class="ctrl-head cb-head">
            <span>Recent Traffic ({{ networkLog.length }})</span>
            <button v-if="networkLog.length" class="clear-btn" title="Clear log" @click="networkLog = []">
              <Trash2 :size="12" />
            </button>
          </div>
          <div class="cb-list">
            <div v-if="networkLog.length === 0" class="empty-hint">
              Click any button in the NUI preview or dispatch a message to trace <code>SendNUIMessage</code> ↔ <code>RegisterNUICallback</code> traffic.
            </div>
            <div v-for="entry in networkLog.slice(0, 12)" :key="entry.id" class="cb-row">
              <div class="cb-top">
                <span class="dir-pill" :class="entry.dir === 'lua-to-nui' ? 'out' : 'in'">
                  <ArrowUpRight v-if="entry.dir === 'lua-to-nui'" :size="10" />
                  <ArrowDownLeft v-else :size="10" />
                  {{ entry.dir === 'lua-to-nui' ? 'OUT' : 'CB' }}
                </span>
                <span class="mono cb-ep">{{ entry.endpoint }}</span>
                <div class="cb-mini-actions">
                  <button
                    class="mini-ico"
                    :title="entry.dir === 'lua-to-nui' ? 'Replay SendNUIMessage' : 'Configure Mock Response'"
                    @click="replayEntry(entry)"
                  >
                    <RotateCcw :size="10" />
                  </button>
                  <button class="mini-ico" title="Copy Lua snippet" @click="copyLuaStub(entry)">
                    <Check v-if="copiedId === entry.id" :size="10" class="ok" />
                    <Copy v-else :size="10" />
                  </button>
                </div>
              </div>
              <code class="mono cb-body">{{ entry.payload }}</code>
            </div>
          </div>
        </template>

        <!-- TAB 2: Full Network Inspector & Replay -->
        <template v-else-if="inspectorTab === 'network'">
          <div class="net-filter-row">
            <input v-model="networkFilter" placeholder="Filter endpoints or JSON…" />
            <button v-if="networkLog.length" class="clear-btn" title="Clear Network Log" @click="networkLog = []">
              <Trash2 :size="12" />
            </button>
          </div>
          <div class="cb-list">
            <div v-if="filteredNetworkLog.length === 0" class="empty-hint">
              No NUI network messages recorded yet. Interact with the stage or send a preset!
            </div>
            <div
              v-for="entry in filteredNetworkLog"
              :key="entry.id"
              class="cb-row clickable"
              :class="{ selected: selectedNetId === entry.id }"
              @click="selectedNetId = selectedNetId === entry.id ? null : entry.id"
            >
              <div class="cb-top">
                <span class="dir-pill" :class="entry.dir === 'lua-to-nui' ? 'out' : 'in'">
                  {{ entry.dir === 'lua-to-nui' ? 'LUA→NUI' : 'NUI→LUA' }}
                </span>
                <span class="mono cb-ep">{{ entry.endpoint }}</span>
                <span class="muted mono">{{ entry.latencyMs }}ms</span>
              </div>
              <pre class="mono cb-pre">{{ entry.payload }}</pre>
              <template v-if="entry.response && selectedNetId === entry.id">
                <div class="resp-label">Mock cb() Response ({{ entry.status }} OK):</div>
                <pre class="mono cb-pre resp">{{ entry.response }}</pre>
              </template>
              <div class="cb-foot">
                <span class="muted mono">{{ entry.time }}</span>
                <div class="cb-mini-actions">
                  <button class="pill-mini" @click.stop="replayEntry(entry)">
                    <RotateCcw :size="10" /> {{ entry.dir === 'lua-to-nui' ? 'Replay' : 'Edit Mock' }}
                  </button>
                  <button class="pill-mini" @click.stop="copyLuaStub(entry)">
                    <Check v-if="copiedId === entry.id" :size="10" class="ok" />
                    <Copy v-else :size="10" /> Lua
                  </button>
                </div>
              </div>
            </div>
          </div>
        </template>

        <!-- TAB 3: Mock RegisterNUICallback Response Rules -->
        <template v-else>
          <p class="empty-hint">
            Define mocked Lua <code>cb({ ... })</code> JSON responses &amp; simulated latency for <code>fetch('https://{{ resourceName }}/&lt;endpoint&gt;')</code>.
          </p>
          <div class="net-filter-row">
            <input
              v-model="newMockEndpoint"
              placeholder="New callback name (e.g. buyHorse)"
              @keydown.enter="addMockRule"
            />
            <button class="add-mock-btn" @click="addMockRule"><Plus :size="12" /> Add</button>
          </div>
          <div class="cb-list">
            <div v-for="rule in mockRules" :key="rule.id" class="mock-card">
              <div class="mock-head">
                <span class="mono ok">/{{ rule.endpoint }}</span>
                <label class="delay-label">
                  <input v-model.number="rule.delayMs" type="number" min="0" max="2000" step="10" />
                  <span>ms</span>
                </label>
                <button class="clear-btn" title="Remove rule" @click="removeMockRule(rule.id)">
                  <Trash2 :size="11" />
                </button>
              </div>
              <textarea v-model="rule.responseJson" class="mock-json" rows="3" spellcheck="false"></textarea>
            </div>
          </div>
        </template>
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
.seg button.active { background: var(--acc-soft); color: var(--acc); font-weight: 600; }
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
.tool-btn.active { background: var(--acc-soft); border-color: var(--acc-border); color: var(--acc); }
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
  box-shadow: var(--hairline);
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
  outline: none;
}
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
  outline: none;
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
  outline: none;
}
</style>

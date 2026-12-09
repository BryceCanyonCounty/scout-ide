<script setup lang="ts">
import { computed, ref } from 'vue';
import { Copy, Check, CornerDownLeft } from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { formatSnippet, type RedLookupEntry } from '@/composables/useBackend';
import { prefs, type SnippetLang } from '@/composables/usePreferences';

const props = defineProps<{
  entry: RedLookupEntry | null;
}>();

const emit = defineEmits<{
  (e: 'insert', snippet: string): void;
}>();

const copiedKey = ref<string | null>(null);
const localLang = ref<SnippetLang>(prefs.snippetLang);

const parsedParams = computed<Array<{ name: string; type: string; description?: string }>>(() => {
  if (!props.entry?.params_json) return [];
  try {
    return JSON.parse(props.entry.params_json);
  } catch {
    return [];
  }
});

const snippet = computed(() =>
  props.entry ? formatSnippet(props.entry, localLang.value, prefs.nativeCase) : ''
);

async function copyText(key: string, val: string) {
  await navigator.clipboard.writeText(val);
  copiedKey.value = key;
  window.setTimeout(() => {
    if (copiedKey.value === key) copiedKey.value = null;
  }, 1200);
}
</script>

<template>
  <div class="inspector">
    <div v-if="!entry" class="inspector-empty">
      <Scout :size="44" mood="idle" />
      <p class="fell">Click any inline hash pill or press <span class="kbd">Ctrl+K</span></p>
      <span class="muted">
        Scout resolves RDR3 natives, controls, blips, peds, objects &amp; vehicles straight from your local RedLookup SQLite FTS5 engine.
      </span>
    </div>

    <template v-else>
      <div class="inspector-top">
        <span class="kind-chip">{{ entry.kind }}</span>
        <span v-if="entry.namespace" class="mono muted">{{ entry.namespace }}</span>
        <span v-if="entry.apiset" class="ctx-badge" :class="`ctx-${entry.apiset}`">{{ entry.apiset }}</span>
        <span v-if="entry.build" class="kbd">b{{ entry.build }}</span>
      </div>

      <h3 class="inspector-title">
        {{ entry.kind === 'native' && prefs.nativeCase === 'pascal' && entry.camel_name ? entry.camel_name : entry.name }}
      </h3>

      <div class="copy-rows">
        <button class="copy-row" @click="copyText('name', entry.name)">
          <span class="muted">Name</span>
          <code class="mono">{{ entry.name }}</code>
          <Check v-if="copiedKey === 'name'" :size="13" class="ok" />
          <Copy v-else :size="13" class="muted" />
        </button>
        <button class="copy-row" @click="copyText('hex', entry.hash_hex)">
          <span class="muted">Hex</span>
          <code class="mono">{{ entry.hash_hex }}</code>
          <Check v-if="copiedKey === 'hex'" :size="13" class="ok" />
          <Copy v-else :size="13" class="muted" />
        </button>
        <button v-if="entry.hash_signed != null" class="copy-row" @click="copyText('signed', String(entry.hash_signed))">
          <span class="muted">Signed</span>
          <code class="mono">{{ entry.hash_signed }}</code>
          <Check v-if="copiedKey === 'signed'" :size="13" class="ok" />
          <Copy v-else :size="13" class="muted" />
        </button>
        <div v-if="entry.key_hint" class="copy-row static">
          <span class="muted">Default Key</span>
          <span class="kbd">{{ entry.key_hint }}</span>
        </div>
      </div>

      <div v-if="parsedParams.length > 0" class="params-block">
        <div class="section-label">Parameters</div>
        <div v-for="(p, i) in parsedParams" :key="i" class="param-row">
          <code class="mono param-type">{{ p.type }}</code>
          <code class="mono param-name">{{ p.name }}</code>
        </div>
        <div v-if="entry.return_type" class="param-row ret">
          <span class="muted">returns</span>
          <code class="mono param-type">{{ entry.return_type }}</code>
        </div>
      </div>

      <div v-if="entry.description" class="desc-block">
        <div class="section-label">Notes</div>
        <p class="desc-text">{{ entry.description }}</p>
      </div>

      <div class="snippet-block">
        <div class="lang-tabs">
          <button
            v-for="l in (['lua', 'invoke', 'js', 'cs'] as SnippetLang[])"
            :key="l"
            class="lang-tab"
            :class="{ active: localLang === l }"
            @click="localLang = l"
          >
            {{ l === 'invoke' ? 'InvokeNative' : l.toUpperCase() }}
          </button>
        </div>
        <pre class="snippet-pre">{{ snippet }}</pre>
        <div class="snippet-actions">
          <button class="btn-primary" @click="emit('insert', snippet)">
            <CornerDownLeft :size="13" /> Insert
          </button>
          <button class="btn-ghost" @click="copyText('snip', snippet)">
            <Check v-if="copiedKey === 'snip'" :size="13" class="ok" />
            <Copy v-else :size="13" />
            Copy
          </button>
        </div>
      </div>
    </template>
  </div>
</template>

<style scoped>
.inspector {
  height: 100%;
  overflow-y: auto;
  padding: 14px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.inspector-empty {
  height: 100%;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  gap: 10px;
  padding: 20px;
}
.fell {
  font-family: var(--fell);
  font-style: italic;
  font-size: 16px;
  margin: 0;
  color: var(--text2);
}
.muted { color: var(--muted); font-size: 11.5px; }
.mono { font-family: var(--mono); }
.ok { color: var(--ok); }
.inspector-top {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.kind-chip {
  font-family: var(--mono);
  font-size: 10px;
  text-transform: uppercase;
  padding: 2px 7px;
  border-radius: 999px;
  background: var(--acc-soft);
  color: var(--acc);
  border: 1px solid var(--acc-border);
}
.inspector-title {
  margin: 0;
  font-family: var(--mono);
  font-size: 13.5px;
  word-break: break-all;
}
.copy-rows {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.copy-row {
  display: grid;
  grid-template-columns: 72px 1fr auto;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: 6px;
  background: var(--subtle);
  border: 1px solid var(--line);
  color: var(--text);
  cursor: pointer;
  text-align: left;
  font-size: 11.5px;
}
.copy-row:not(.static):hover {
  border-color: var(--acc-border);
}
.copy-row code {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.section-label {
  font-size: 11px;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--faint);
  margin-bottom: 6px;
}
.params-block {
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line);
}
.param-row {
  display: flex;
  gap: 8px;
  font-size: 11.5px;
  padding: 2px 0;
}
.param-row.ret {
  margin-top: 4px;
  padding-top: 4px;
  border-top: 1px dashed var(--line2);
}
.param-type { color: #b48ce8; }
.param-name { color: var(--text); }
.desc-text {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text2);
  white-space: pre-wrap;
}
.snippet-block {
  border: 1px solid var(--line);
  border-radius: 8px;
  overflow: hidden;
  background: var(--code);
}
.lang-tabs {
  display: flex;
  gap: 2px;
  padding: 4px;
  background: var(--bar);
  border-bottom: 1px solid var(--line);
}
.lang-tab {
  border: none;
  background: transparent;
  color: var(--muted);
  font-family: var(--mono);
  font-size: 10.5px;
  padding: 4px 8px;
  border-radius: 5px;
  cursor: pointer;
}
.lang-tab.active {
  background: var(--acc-soft);
  color: var(--acc);
}
.snippet-pre {
  margin: 0;
  padding: 10px;
  font-family: var(--mono);
  font-size: 11px;
  color: var(--text);
  overflow-x: auto;
  white-space: pre-wrap;
}
.snippet-actions {
  display: flex;
  gap: 6px;
  padding: 8px;
  border-top: 1px solid var(--line);
  background: var(--bar);
}
.btn-primary {
  flex: 1;
  display: inline-flex;
  justify-content: center;
  align-items: center;
  gap: 5px;
  background: var(--acc);
  color: var(--on-acc);
  border: none;
  border-radius: 6px;
  padding: 6px 10px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.btn-ghost {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  background: var(--chip);
  color: var(--text);
  border: 1px solid var(--line2);
  border-radius: 6px;
  padding: 6px 10px;
  font-size: 12px;
  cursor: pointer;
}
</style>

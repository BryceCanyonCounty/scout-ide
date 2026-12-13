<script setup lang="ts">
import { computed, ref } from 'vue';
import { Copy, Check, CornerDownLeft } from 'lucide-vue-next';
import Scout from '@/components/scout/Scout.vue';
import { formatSnippet, type RedLookupEntry } from '@/composables/useBackend';
import { prefs, type SnippetLang } from '@/composables/usePreferences';
import { getShortcutKeys } from '@/composables/useKeybindings';

const props = defineProps<{
  entry: RedLookupEntry | null;
}>();

const emit = defineEmits<{
  (e: 'insert', snippet: string): void;
}>();

const copiedKey = ref<string | null>(null);
const copyFailed = ref(false);
const localLang = ref<SnippetLang>(prefs.snippetLang);

const LANGS: Array<{ id: SnippetLang; label: string }> = [
  { id: 'lua', label: 'Lua' },
  { id: 'invoke', label: 'InvokeNative' },
  { id: 'js', label: 'JS' },
  { id: 'cs', label: 'C#' },
];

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
  try {
    await navigator.clipboard.writeText(val);
    copyFailed.value = false;
    copiedKey.value = key;
  } catch {
    copiedKey.value = null;
    copyFailed.value = true;
  }
  window.setTimeout(() => {
    if (copiedKey.value === key) copiedKey.value = null;
    copyFailed.value = false;
  }, 1600);
}
</script>

<template>
  <div class="inspector">
    <div v-if="!entry" class="inspector-empty">
      <Scout :size="44" mood="idle" />
      <p class="fell">
        Click a highlighted native or hash in your code, or press
        <span class="kbd">{{ getShortcutKeys('redlookup') }}</span> to search.
      </p>
      <span class="muted">Details and ready-to-paste code show up here.</span>
    </div>

    <template v-else>
      <div class="inspector-top">
        <span class="kind-chip">{{ entry.kind }}</span>
        <span v-if="entry.namespace" class="mono muted">{{ entry.namespace }}</span>
        <span v-if="entry.apiset" class="ctx-badge" :class="`ctx-${entry.apiset}`">{{ entry.apiset }}</span>
        <span v-if="entry.build" class="build-chip">Since game build {{ entry.build }}</span>
      </div>

      <h3 class="inspector-title">
        {{ entry.kind === 'native' && prefs.nativeCase === 'pascal' && entry.camel_name ? entry.camel_name : entry.name }}
      </h3>

      <div class="copy-rows">
        <button
          type="button"
          class="copy-row"
          title="Copy the name"
          :aria-label="`Copy the name ${entry.name}`"
          @click="copyText('name', entry.name)"
        >
          <span class="muted">Name</span>
          <code class="mono">{{ entry.name }}</code>
          <Check v-if="copiedKey === 'name'" :size="13" class="ok" aria-hidden="true" />
          <Copy v-else :size="13" class="muted" aria-hidden="true" />
        </button>
        <button
          type="button"
          class="copy-row"
          title="Copy the hash"
          :aria-label="`Copy the hash ${entry.hash_hex}`"
          @click="copyText('hex', entry.hash_hex)"
        >
          <span class="muted">Hash</span>
          <code class="mono">{{ entry.hash_hex }}</code>
          <Check v-if="copiedKey === 'hex'" :size="13" class="ok" aria-hidden="true" />
          <Copy v-else :size="13" class="muted" aria-hidden="true" />
        </button>
        <button
          v-if="entry.hash_signed != null"
          type="button"
          class="copy-row"
          title="Copy the signed hash"
          :aria-label="`Copy the signed hash ${entry.hash_signed}`"
          @click="copyText('signed', String(entry.hash_signed))"
        >
          <span class="muted">Signed hash</span>
          <code class="mono">{{ entry.hash_signed }}</code>
          <Check v-if="copiedKey === 'signed'" :size="13" class="ok" aria-hidden="true" />
          <Copy v-else :size="13" class="muted" aria-hidden="true" />
        </button>
        <div v-if="entry.key_hint" class="copy-row static">
          <span class="muted">Default key</span>
          <span class="kbd">{{ entry.key_hint }}</span>
        </div>
        <span class="copy-note" role="status">
          {{ copiedKey ? 'Copied.' : copyFailed ? 'Could not copy. Select the text and press Ctrl+C.' : '' }}
        </span>
      </div>

      <div v-if="parsedParams.length > 0" class="params-block">
        <div class="section-label">Parameters</div>
        <div v-for="(p, i) in parsedParams" :key="i" class="param-row">
          <code class="mono param-type">{{ p.type }}</code>
          <code class="mono param-name">{{ p.name }}</code>
        </div>
        <div v-if="entry.return_type" class="param-row ret">
          <span class="muted">Returns</span>
          <code class="mono param-type">{{ entry.return_type }}</code>
        </div>
      </div>

      <div v-if="entry.description" class="desc-block">
        <div class="section-label">About</div>
        <p class="desc-text">{{ entry.description }}</p>
      </div>

      <div class="snippet-block">
        <div class="lang-tabs" role="group" aria-label="Code style">
          <button
            v-for="l in LANGS"
            :key="l.id"
            type="button"
            class="lang-tab"
            :class="{ active: localLang === l.id }"
            :aria-pressed="localLang === l.id"
            @click="localLang = l.id"
          >
            {{ l.label }}
          </button>
        </div>
        <pre class="snippet-pre">{{ snippet }}</pre>
        <div class="snippet-actions">
          <button type="button" class="btn-primary" title="Insert this code at the cursor" @click="emit('insert', snippet)">
            <CornerDownLeft :size="13" aria-hidden="true" /> Insert
          </button>
          <button type="button" class="btn-ghost" @click="copyText('snip', snippet)">
            <Check v-if="copiedKey === 'snip'" :size="13" class="ok" aria-hidden="true" />
            <Copy v-else :size="13" aria-hidden="true" />
            {{ copiedKey === 'snip' ? 'Copied' : 'Copy' }}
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
.copy-row:focus-visible,
.lang-tab:focus-visible,
.btn-primary:focus-visible,
.btn-ghost:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 1px;
}
.copy-note {
  font-size: 11px;
  color: var(--muted);
}
.build-chip {
  font-size: 10.5px;
  padding: 2px 7px;
  border-radius: 999px;
  background: var(--chip);
  border: 1px solid var(--line2);
  color: var(--muted);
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
  font-weight: 700;
  box-shadow: inset 0 -2px 0 var(--acc);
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

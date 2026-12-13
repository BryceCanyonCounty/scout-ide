<script setup lang="ts">
import { computed, inject, nextTick, ref, watch } from 'vue';
import { pluginKey, permissions } from '@/core/workspace/plugins';
import { isTauriRuntime } from '@/composables/useBackend';
import {describeStudio} from '@/core/studio/extensions'
import marketManifest from '../../../packages/plugins/market-kit/plugin.json'
import marketSource from '../../../packages/plugins/market-kit/main.lua?raw'
import demoManifest from '../../../packages/plugins/resource-notes/plugin.json';
import demoSource from '../../../packages/plugins/resource-notes/main.lua?raw';
const props = defineProps<{ root: string | null; visible: boolean }>();
const {
  installed,
  enabled,
  panels,
  errors,
  error,
  busy,
  selected,
  inputs,
  focusedInput,
  preview,
  inspect,
  install,
  change,
  run,
} = inject(pluginKey)!;
const picker = ref<HTMLInputElement>();
const settings = ref<Record<string, string | number | boolean>>({});
const current = computed(
  () => installed.value.find((p) => p.manifest.id === selected.value) ?? installed.value[0]
);
watch(
  current,
  (p) => {
    settings.value = { ...p?.settings };
  },
  { immediate: true }
);
watch(
  [focusedInput, () => props.visible, current],
  async () => {
    if (!focusedInput.value || !props.visible || !current.value) return;
    await nextTick();
    document.getElementById('plugin-input-' + focusedInput.value)?.focus();
    focusedInput.value = '';
  },
  { immediate: true }
);
async function choose(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) return;
  if (file.size > 256 * 1024) {
    error.value = 'Plugin exceeds 256 KiB.';
    return;
  }
  try {
    await inspect(await file.text());
  } catch (e) {
    error.value = String(e);
  }
}
</script>
<template>
  <section class="plugins" aria-label="Plugin manager">
    <p v-if="!isTauriRuntime()">Use the Windows desktop app to install and run plugins.</p>
    <template v-else>
      <header>
        <strong>Plugins</strong>
        <span>{{ enabled.length }} active · {{ installed.length }} installed</span>
        <input
          ref="picker"
          type="file"
          aria-label="Choose Scout plugin"
          hidden
          accept=".scout-plugin,.json"
          @change="choose"
        />
        <button :disabled="busy" @click="picker?.click()">Install from file</button>
        <button
          v-if="!installed.some((p) => p.manifest.id === demoManifest.id)"
          :disabled="busy"
          @click="inspect(JSON.stringify({ manifest: demoManifest, main: demoSource }))"
        >
          Try Resource Notes
        </button>
        <button v-if="!installed.some(p=>p.manifest.id===marketManifest.id)" :disabled="busy" @click="inspect(JSON.stringify({manifest:marketManifest,main:marketSource}))">Try Market Kit</button>
      </header>
      <p v-if="error" role="alert">{{ error }}</p>
      <section v-if="preview" class="preview" aria-label="Plugin review">
        <header>
          <strong>{{ preview.manifest.name }} · {{ preview.manifest.version }}</strong>
          <button :disabled="busy" @click="preview = null">Cancel</button>
          <button :disabled="busy" class="primary" @click="install()">
            {{ preview.replacing ? 'Update and reset permissions' : 'Install disabled' }}
          </button>
        </header>
        <p>{{ preview.manifest.description }}</p>
        <p v-for="row in describeStudio(preview.manifest.studio)" :key="row">{{ row }}</p>
        <p v-if="preview.replacing" class="notice">
          Replaces {{ preview.replacing.manifest.version }} and clears plugin settings, storage and
          permissions for every workspace.
        </p>
        <p>{{ preview.manifest.id }} · Unsigned local package · API 1</p>
        <ul>
          <li v-for="cap in preview.manifest.permissions" :key="cap">{{ permissions[cap] }}</li>
        </ul>
        <details>
          <summary>Inspect Lua source and package fingerprint</summary>
          <p>{{ preview.fingerprint }}</p>
          <pre>{{ preview.source }}</pre>
        </details>
      </section>
      <p v-else-if="!current">
        Install a local .scout-plugin package or try the bundled sample. You choose which folders can run each
        plugin.
      </p>
      <div v-else class="layout">
        <div class="list" aria-label="Installed plugins">
          <button
            v-for="p in installed"
            :key="p.manifest.id"
            :aria-pressed="p === current"
            @click="selected = p.manifest.id"
          >
            {{ p.manifest.name
            }}<small>{{ p.enabled ? 'Enabled' : 'Disabled' }} · {{ p.manifest.version }}</small>
          </button>
        </div>
        <div class="detail" :key="current.manifest.id">
          <header>
            <strong>{{ current.manifest.name }}</strong>
            <button
              v-if="root"
              :disabled="busy"
              @click="change(current, current.enabled ? 'disable' : 'enable')"
            >
              {{ current.enabled ? 'Disable' : 'Enable for this folder' }}
            </button>
            <button v-if="current.previous" :disabled="busy" @click="change(current, 'rollback')">
              Roll back to {{ current.previous }}
            </button>
            <button :disabled="busy" @click="change(current, 'uninstall')">Uninstall</button>
          </header>
          <p v-if="!root">Open a folder to enable this plugin.</p>
          <p v-if="errors[current.manifest.id]" role="alert">{{ errors[current.manifest.id] }}</p>
          <p v-else-if="current.failures" role="alert">Recent plugin errors · {{ current.failures }}</p>
          <p>{{ current.manifest.description }}</p>
          <p>Compatible with plugin API {{ current.manifest.api }}{{ current.manifest.studio?' · Studio API 1':'' }}. Unsigned local package.</p>
          <p v-if="root" class="scope">{{ current.enabled?'Active for':'Selected folder' }} · {{ root }}</p>
          <details :open="!!current.manifest.studio">
            <summary>What this adds and what it can access</summary>
            <ul>
              <li v-for="row in describeStudio(current.manifest.studio)" :key="row">{{ row }}</li>
              <li v-for="cap in current.manifest.permissions" :key="cap">{{ permissions[cap] }}</li>
            </ul>
            <p>Disable removes these tools for this folder. Saved files stay intact. Review any wallet dependency before exporting again.</p>
          </details>
          <template v-if="current.enabled">
            <div class="commands">
              <form v-for="c in current.manifest.commands" :key="c.id" @submit.prevent="run(current, c)">
                <input
                  v-if="c.input"
                  :id="'plugin-input-' + c.id"
                  v-model="inputs[current.manifest.id + '/' + c.id]"
                  :aria-label="c.input"
                  :placeholder="c.input"
                  maxlength="4096"
                />
                <button type="submit" :disabled="busy">{{ c.title }}</button>
              </form>
            </div>
            <article v-if="panels[current.manifest.id]" aria-live="polite">
              <strong>{{ panels[current.manifest.id].title }}</strong>
              <pre>{{ panels[current.manifest.id].body }}</pre>
            </article>
          </template>
          <details v-if="root" class="settings">
            <summary>Folder settings and plugin data</summary>
            <label v-for="field in current.manifest.settings" :key="field.key">
              {{ field.label }}
              <input
                v-if="typeof field.default === 'boolean'"
                v-model="settings[field.key]"
                type="checkbox"
              />
              <input
                v-else-if="typeof field.default === 'number'"
                v-model.number="settings[field.key]"
                type="number"
              />
              <input v-else v-model="settings[field.key]" maxlength="1024" />
            </label>
            <button
              v-if="current.manifest.settings.length"
              :disabled="busy"
              @click="change(current, 'settings', { ...settings })"
            >
              Save settings
            </button>
            <button :disabled="busy" @click="change(current, 'clear')">Reset folder data</button>
          </details>
          <details>
            <summary>Permissions and identity</summary>
            <ul>
              <li v-for="cap in current.manifest.permissions" :key="cap">{{ permissions[cap] }}</li>
            </ul>
            <p>{{ current.manifest.id }} · {{ current.fingerprint }}</p>
          </details>
        </div>
      </div>
    </template>
  </section>
</template>
<style scoped>
.plugins {
  display: grid;
  gap: 10px;
  overflow-wrap: anywhere;
}
header,
.commands,
form,
label {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.layout {
  display: grid;
  grid-template-columns: minmax(115px, 21%) minmax(0, 1fr);
  gap: 12px;
}
.list {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.list button {
  text-align: left;
  display: grid;
  gap: 4px;
  min-height: 44px;
}
.list button[aria-pressed='true'],
article {
  background: var(--subtle);
  border-color: var(--acc);
}
small {
  color: var(--muted);
}
.detail {
  display: grid;
  min-width: 0;
  gap: 8px;
}
.preview,
article {
  padding: 10px;
  border-left: 2px solid var(--acc);
  border-radius: 4px;
}
input:not([type='file']) {
  min-width: 0;
  max-width: 100%;
  padding: 5px;
  border-radius: 5px;
  border: 1px solid var(--line);
  background: var(--bg);
  color: var(--text);
}
pre {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  margin: 5px 0 0;
  font: 12px/1.45 var(--mono, monospace);
}
p {
  margin: 2px 0;
}
summary {
  cursor: pointer;
  width: fit-content;
}
.settings label {
  margin: 8px 0;
}
.notice,
[role='alert'] {
  font-weight: 600;
  color: var(--warn, var(--text));
}
button:disabled {
  opacity: 0.6;
  cursor: default;
}
</style>

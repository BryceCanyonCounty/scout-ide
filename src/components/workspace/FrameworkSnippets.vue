<script setup lang="ts">
import { ref } from 'vue';
import { builtInPacks, readPack, compatible, type Pack } from '@/core/workspace/snippets';
import type { FrameworkBadge } from '@/composables/useBackend';

const props = defineProps<{ frameworks: FrameworkBadge[] }>();
const emit = defineEmits<{ insert: [snippet: string] }>();
const storage = 'scout:local-snippets:v1';
const local = ref<Pack[]>([]);
const message = ref('');
const picker = ref<HTMLInputElement>();
const version = (id: string) => props.frameworks.find((f) => f.id === id)?.version_hint;
try {
  const saved = localStorage.getItem(storage);
  if (saved) local.value = readPack(saved);
} catch {
  message.value = 'Saved snippet pack unreadable. Import it again.';
}
function save(packs: Pack[]) {
  const data = JSON.stringify({ version: '1.0.0', frameworks: packs });
  const parsed = readPack(data);
  localStorage.setItem(storage, data);
  local.value = parsed;
}
function remove(id: string) {
  try {
    save(local.value.filter((p) => p.id !== id));
    message.value = 'Pack removed.';
  } catch (e) {
    message.value = String(e);
  }
}
async function load() {
  const file = picker.value?.files?.[0];
  if (!file) return;
  picker.value!.value = '';
  try {
    if (file.size > 512 * 1024) throw Error('Pack exceeds 512 KiB.');
    const next = readPack(await file.text());
    if (!next.length) throw Error('No frameworks found.');
    save([...local.value.filter((p) => !next.some((n) => n.id === p.id)), ...next]);
    message.value =
      'Imported ' + next.map((n) => n.name).join(', ') + '. Review the code before inserting it.';
  } catch (e) {
    message.value = String(e);
  }
}
</script>
<template>
  <div class="snippet-scroll">
    <input ref="picker" type="file" hidden accept=".json" @change="load" />
    <button class="snip-card" @click="picker?.click()">Import framework pack</button>
    <p role="status">{{ message }}</p>
    <div v-for="(fw, i) in [...local, ...builtInPacks]" :key="fw.id + i" class="fw-group">
      <div class="fw-group-title">{{ fw.name }} {{ version(fw.id) || '' }}</div>
      <button v-if="i < local.length" class="snip-card" @click="remove(fw.id)">Remove local pack</button>
      <p v-if="!compatible(fw, version(fw.id))">
        This pack targets {{ fw.versions?.join(', ') }}. Check compatibility before use.
      </p>
      <details v-for="s in fw.snippets" :key="s.title" class="snip-card">
        <summary>{{ s.title }} · {{ s.context }}</summary>
        <pre>{{ s.code }}</pre>
        <button class="btn-ghost" @click="emit('insert', s.code)">Insert at cursor</button>
      </details>
    </div>
  </div>
</template>
<style scoped>
.snippet-scroll {
  overflow: auto;
  padding: 10px;
}
.fw-group {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin-bottom: 10px;
}
.fw-group-title {
  color: var(--acc);
  font-weight: 600;
}
.snip-card {
  padding: 8px;
  background: var(--chip);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
}
summary,
button {
  cursor: pointer;
  text-align: left;
}
pre {
  font: 11px/1.5 var(--mono);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  margin: 6px 0;
  user-select: text;
}
p {
  margin: 6px 0;
}
</style>

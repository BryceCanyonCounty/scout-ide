<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { friendlyError, type SimResult } from '@/composables/useBackend';

const props = defineProps<{
  file: { path: string; content: string } | null;
  line: number;
  breaks: number[];
}>();
const emit = defineEmits<{ toggle: []; jump: [line: number] }>();
interface Frame {
  line: number;
  locals: [string, string][];
}
const frames = ref<Frame[]>([]);
const step = ref(0);
const current = computed(() => frames.value[step.value]);
const busy = ref(false);
const status = ref('');
let generation = 0;
watch(
  () => [props.file?.path, props.file?.content],
  () => {
    generation++;
    frames.value = [];
    status.value = '';
  }
);
function go(i: number) {
  if (!frames.value[i]) return;
  step.value = i;
  emit('jump', frames.value[i].line);
}
function nextBreak(start: number) {
  const i = frames.value.findIndex((f, j) => j >= start && props.breaks.includes(f.line));
  go(i < 0 ? (start === 0 ? 0 : frames.value.length - 1) : i);
}
async function run() {
  if (!props.file) return;
  const id = ++generation;
  busy.value = true;
  frames.value = [];
  status.value = '';
  try {
    const res = await invoke<SimResult & { frames?: Frame[] }>('simulate_lua_cmd', {
      filePath: props.file.path,
      content: props.file.content,
      debug: true,
    });
    if (generation !== id) return;
    frames.value = res.frames ?? [];
    status.value =
      res.error || (frames.value.length === 1024 ? 'Showing first 1,024 steps.' : 'Simulation complete.');
    nextBreak(0);
  } catch (e) {
    status.value = friendlyError(e);
  } finally {
    busy.value = false;
  }
}
</script>
<template>
  <section aria-label="Recorded Lua debugger">
    <div class="actions">
      <button :disabled="busy || !file?.path.toLowerCase().endsWith('.lua')" @click="run">
        Record Lua run
      </button>
      <button :disabled="!file" @click="emit('toggle')">
        {{ breaks.includes(line) ? 'Remove' : 'Add' }} breakpoint at {{ line }} · F9
      </button>
      <button :disabled="!current || !step" @click="go(step - 1)">Back</button>
      <button :disabled="!current || step + 1 >= frames.length" @click="go(step + 1)">Step</button>
      <button :disabled="!current || step + 1 >= frames.length" @click="nextBreak(step + 1)">
        Next breakpoint
      </button>
      <span>Breakpoints · {{ breaks.join(', ') || 'none' }}</span>
    </div>
    <p role="status">
      {{ status || 'Record a sandbox run, then step through captured lines and local values.' }}
    </p>
    <template v-if="current">
      <strong>Step {{ step + 1 }}/{{ frames.length }} · Line {{ current.line }}</strong>
      <code v-for="([key, value], i) in current.locals" :key="i">{{ key }} = {{ value }}</code>
    </template>
  </section>
</template>
<style scoped>
.actions {
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
}
p,
code {
  display: block;
  margin: 5px 0;
}
</style>

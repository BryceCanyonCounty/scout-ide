<script setup lang="ts">
import { ListChecks, Hammer, Zap } from 'lucide-vue-next';
import type { ScoutMode } from '@/composables/useWorkspaceMode';

defineProps<{ mode: ScoutMode; disabled: boolean; storageError: boolean }>();
defineEmits<{ select: [mode: ScoutMode] }>();

const options = {
  plan: { label: 'Plan', icon: ListChecks, help: 'Plan changes without editing files.' },
  build: { label: 'Build', icon: Hammer, help: 'Review edits before saving.' },
  auto: { label: 'Auto', icon: Zap, help: 'Auto-save with undo checkpoints.' },
};
</script>

<template>
  <div class="mode-picker" role="group" aria-label="Scout mode">
    <button v-for="(option, key) in options" :key="key" type="button"
      :disabled="disabled" :aria-pressed="mode === key" :title="option.help"
      :class="key" @click="$emit('select', key)">
      <component :is="option.icon" :size="14" aria-hidden="true" />
      {{ option.label }}
    </button>
  </div>
  <p class="mode-help" aria-live="polite">
    {{ options[mode].help }}
    <span v-if="storageError">Couldn’t save this preference on your device.</span>
  </p>
</template>

<style scoped>
.mode-picker {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 2px;
  padding: 3px;
  background: var(--chip);
  border-radius: 11px;
}
button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  min-width: 0;
  padding: 0 3px;
  height: 30px;
  font: 500 12px var(--sans);
  color: var(--text3);
  background: transparent;
  border: 0;
  border-radius: 8px;
  cursor: pointer;
  transition: background-color 160ms var(--ease), color 160ms var(--ease);
}
button:enabled:hover { color: var(--text); background: var(--subtle); }
button[aria-pressed="true"], button[aria-pressed="true"]:hover {
  color: var(--text);
  font-weight: 650;
  background: var(--surface);
  box-shadow: 0 1px 3px oklch(15% 0.006 64 / .18), var(--hairline);
}
button[aria-pressed="true"] svg { color: var(--accent-ink); }
.auto[aria-pressed="true"] svg { color: var(--warn); fill: currentColor; }
button:focus-visible { outline: 2px solid var(--accent-ink); outline-offset: -2px; }
button:disabled { cursor: default; }
.mode-help {
  color: var(--text3);
  font: 400 11.5px/1.4 var(--sans);
  margin: 6px 3px 10px;
  text-align: center;
  text-wrap: balance;
}
.mode-help span { display: block; color: var(--warn); }
@media (prefers-reduced-motion: reduce) { button { transition: none; } }
</style>

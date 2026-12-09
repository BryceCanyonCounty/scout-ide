<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue';

export interface ContextMenuItem {
  id?: string;
  label?: string;
  shortcut?: string;
  danger?: boolean;
  disabled?: boolean;
  separator?: boolean;
  action?: () => void;
}

const props = defineProps<{
  open: boolean;
  x: number;
  y: number;
  items: ContextMenuItem[];
}>();

const emit = defineEmits<{
  (e: 'close'): void;
}>();

const stylePos = computed(() => {
  const maxW = typeof window !== 'undefined' ? window.innerWidth - 230 : 900;
  const maxH = typeof window !== 'undefined' ? window.innerHeight - 320 : 600;
  return {
    left: `${Math.max(8, Math.min(props.x, maxW))}px`,
    top: `${Math.max(8, Math.min(props.y, maxH))}px`,
  };
});

function pick(item: ContextMenuItem) {
  if (item.disabled || item.separator) return;
  item.action?.();
  emit('close');
}

function onKey(ev: KeyboardEvent) {
  if (props.open && ev.key === 'Escape') emit('close');
}

onMounted(() => window.addEventListener('keydown', onKey));
onBeforeUnmount(() => window.removeEventListener('keydown', onKey));
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="ctx-backdrop"
      @mousedown.self="emit('close')"
      @contextmenu.prevent="emit('close')"
    >
      <div class="ctx-menu" :style="stylePos" role="menu">
        <template v-for="(item, idx) in items" :key="item.id ?? idx">
          <div v-if="item.separator" class="ctx-sep"></div>
          <button
            v-else
            class="ctx-item"
            :class="{ danger: item.danger, disabled: item.disabled }"
            :disabled="item.disabled"
            role="menuitem"
            @click="pick(item)"
          >
            <span class="ctx-label">{{ item.label }}</span>
            <span v-if="item.shortcut" class="ctx-kbd">{{ item.shortcut }}</span>
          </button>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.ctx-backdrop {
  position: fixed;
  inset: 0;
  z-index: 1500;
}
.ctx-menu {
  position: fixed;
  min-width: 215px;
  max-width: 280px;
  padding: 5px;
  border-radius: 10px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.ctx-sep {
  height: 1px;
  background: var(--line);
  margin: 4px 6px;
}
.ctx-item {
  width: 100%;
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 14px;
  padding: 6px 10px;
  border-radius: 6px;
  border: none;
  background: transparent;
  color: var(--text);
  font-size: 12.5px;
  text-align: left;
  cursor: pointer;
}
.ctx-item:hover:not(.disabled) {
  background: var(--acc-soft);
  color: var(--acc);
}
.ctx-item.danger {
  color: var(--err);
}
.ctx-item.danger:hover:not(.disabled) {
  background: var(--err-bg);
  color: var(--err);
}
.ctx-item.disabled {
  opacity: 0.42;
  cursor: default;
}
.ctx-kbd {
  font-family: var(--mono);
  font-size: 10.5px;
  color: var(--faint);
}
</style>

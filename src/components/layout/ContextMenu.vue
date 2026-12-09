<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue';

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

const menuEl = ref<HTMLElement | null>(null);
// What had the keyboard before the menu opened, so it can be handed back on close.
let returnFocusTo: HTMLElement | null = null;
// A menu opened from the keyboard starts on its first item; one opened with the mouse
// starts with nothing highlighted, like a native menu.
let lastInputWasKeyboard = false;

const stylePos = computed(() => {
  const maxW = typeof window !== 'undefined' ? window.innerWidth - 230 : 900;
  const maxH = typeof window !== 'undefined' ? window.innerHeight - 320 : 600;
  return {
    left: `${Math.max(8, Math.min(props.x, maxW))}px`,
    top: `${Math.max(8, Math.min(props.y, maxH))}px`,
  };
});

function restoreFocus() {
  const el = returnFocusTo;
  returnFocusTo = null;
  if (el?.isConnected) el.focus({ preventScroll: true });
}

/** Items the keyboard can land on: separators and disabled items are skipped. */
function usableItems(): HTMLElement[] {
  return Array.from(
    menuEl.value?.querySelectorAll<HTMLElement>('.ctx-item:not([aria-disabled="true"])') ?? []
  );
}

function moveFocus(to: 'first' | 'last' | 'next' | 'prev') {
  const list = usableItems();
  if (!list.length) return;
  const at = list.indexOf(document.activeElement as HTMLElement);
  let idx = 0;
  if (to === 'last') idx = list.length - 1;
  else if (to === 'next') idx = at < 0 ? 0 : (at + 1) % list.length;
  else if (to === 'prev') idx = at < 0 ? list.length - 1 : (at - 1 + list.length) % list.length;
  list[idx].focus();
}

watch(
  () => props.open,
  async (open) => {
    if (open) {
      returnFocusTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      const fromKeyboard = lastInputWasKeyboard;
      await nextTick();
      if (!props.open) return;
      if (fromKeyboard && usableItems().length) moveFocus('first');
      else menuEl.value?.focus({ preventScroll: true });
    } else {
      // Closed some other way (Escape, a click outside, the parent). After an item is
      // picked this is already empty, so focus the item's action moved is left alone.
      restoreFocus();
    }
  }
);

function pick(item: ContextMenuItem) {
  if (item.disabled || item.separator) return;
  // Hand the keyboard back first, so an action that moves focus itself (rename, new file) wins.
  restoreFocus();
  item.action?.();
  emit('close');
}

function hoverItem(ev: MouseEvent, item: ContextMenuItem) {
  // The pointer and the keyboard share one highlight.
  if (item.disabled) menuEl.value?.focus({ preventScroll: true });
  else (ev.currentTarget as HTMLElement).focus({ preventScroll: true });
}

function onKey(ev: KeyboardEvent) {
  lastInputWasKeyboard = true;
  if (!props.open) return;
  switch (ev.key) {
    case 'Escape':
    case 'Tab':
      emit('close');
      break;
    case 'ArrowDown':
      moveFocus('next');
      break;
    case 'ArrowUp':
      moveFocus('prev');
      break;
    case 'Home':
      moveFocus('first');
      break;
    case 'End':
      moveFocus('last');
      break;
    default:
      // Enter and Space press the focused item, which is a real button.
      return;
  }
  ev.preventDefault();
  ev.stopPropagation();
}

function onPointer() {
  lastInputWasKeyboard = false;
}

onMounted(() => {
  window.addEventListener('keydown', onKey, true);
  window.addEventListener('pointerdown', onPointer, true);
});
onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKey, true);
  window.removeEventListener('pointerdown', onPointer, true);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      class="ctx-backdrop"
      @mousedown.self="emit('close')"
      @contextmenu.prevent="emit('close')"
    >
      <div
        ref="menuEl"
        class="ctx-menu"
        :style="stylePos"
        role="menu"
        aria-label="Actions"
        aria-orientation="vertical"
        tabindex="-1"
      >
        <template v-for="(item, idx) in items" :key="item.id ?? idx">
          <div v-if="item.separator" class="ctx-sep" role="separator"></div>
          <button
            v-else
            type="button"
            class="ctx-item"
            :class="{ danger: item.danger, disabled: item.disabled }"
            role="menuitem"
            tabindex="-1"
            :aria-disabled="item.disabled ? 'true' : undefined"
            @click="pick(item)"
            @mouseenter="hoverItem($event, item)"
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
.ctx-item:hover:not(.disabled),
.ctx-item:focus:not(.disabled) {
  background: var(--acc-soft);
  color: var(--acc);
}
.ctx-item.danger {
  color: var(--err);
}
.ctx-item.danger:hover:not(.disabled),
.ctx-item.danger:focus:not(.disabled) {
  background: var(--err-bg);
  color: var(--err);
}
.ctx-item:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: -2px;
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

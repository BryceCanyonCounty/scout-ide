<script setup lang="ts">
import { nextTick, ref, watch } from 'vue';
import { answerConfirm, confirmState } from '@/composables/useConfirm';

const dialogEl = ref<HTMLElement | null>(null);
let returnFocusTo: HTMLElement | null = null;

watch(
  () => confirmState.open,
  async (open) => {
    if (open) {
      returnFocusTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      await nextTick();
      // Start on the safe, expected choice so Enter does the right thing.
      const start =
        dialogEl.value?.querySelector<HTMLElement>('button.primary') ??
        dialogEl.value?.querySelector<HTMLElement>('button');
      start?.focus();
    } else {
      returnFocusTo?.focus?.();
      returnFocusTo = null;
    }
  }
);

function onKeydown(ev: KeyboardEvent) {
  if (ev.key === 'Escape') {
    ev.preventDefault();
    ev.stopPropagation();
    answerConfirm('cancel');
    return;
  }
  if (ev.key !== 'Tab') return;
  // Keep the keyboard inside the dialog while it is open.
  const buttons = Array.from(dialogEl.value?.querySelectorAll<HTMLElement>('button') ?? []);
  if (!buttons.length) return;
  const at = buttons.indexOf(document.activeElement as HTMLElement);
  const next = ev.shiftKey ? (at <= 0 ? buttons.length - 1 : at - 1) : at === buttons.length - 1 ? 0 : at + 1;
  ev.preventDefault();
  buttons[next].focus();
}
</script>

<template>
  <Transition name="confirm">
    <div
      v-if="confirmState.open"
      class="confirm-backdrop"
      @mousedown.self="answerConfirm('cancel')"
      @keydown="onKeydown"
    >
      <div
        ref="dialogEl"
        class="confirm-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="confirm-title"
        aria-describedby="confirm-message"
      >
        <h2 id="confirm-title">{{ confirmState.title }}</h2>
        <p id="confirm-message">{{ confirmState.message }}</p>
        <footer>
          <button
            v-for="btn in confirmState.buttons"
            :key="btn.id"
            :class="btn.kind ?? 'plain'"
            @click="answerConfirm(btn.id)"
          >
            {{ btn.label }}
          </button>
        </footer>
      </div>
    </div>
  </Transition>
</template>

<style scoped>
.confirm-backdrop {
  position: fixed;
  inset: 0;
  z-index: 3000;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(0, 0, 0, 0.56);
}
.confirm-dialog {
  width: min(420px, 100%);
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 20px 20px 16px;
  border-radius: 14px;
  background: var(--surface);
  border: 1px solid var(--line2);
  box-shadow: var(--shadow);
  color: var(--text);
}
h2 {
  margin: 0;
  font-size: 15px;
  font-weight: 650;
  line-height: 1.35;
  overflow-wrap: anywhere;
}
p {
  margin: 0;
  font-size: 13px;
  line-height: 1.5;
  color: var(--text2);
  overflow-wrap: anywhere;
}
footer {
  display: flex;
  justify-content: flex-end;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 10px;
}
button {
  padding: 8px 14px;
  border-radius: 8px;
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
  background: var(--subtle);
  color: var(--text);
  border: 1px solid var(--line2);
}
button.primary {
  background: var(--acc);
  color: var(--on-acc);
  border-color: transparent;
}
button.danger { color: var(--warn); }
button:focus-visible {
  outline: 2px solid var(--acc);
  outline-offset: 2px;
}
.confirm-enter-active,
.confirm-leave-active { transition: opacity 140ms ease; }
.confirm-enter-active .confirm-dialog,
.confirm-leave-active .confirm-dialog { transition: transform 160ms ease; }
.confirm-enter-from,
.confirm-leave-to { opacity: 0; }
.confirm-enter-from .confirm-dialog,
.confirm-leave-to .confirm-dialog { transform: scale(0.97); }
@media (prefers-reduced-motion: reduce) {
  .confirm-enter-active,
  .confirm-leave-active,
  .confirm-enter-active .confirm-dialog,
  .confirm-leave-active .confirm-dialog { transition: none; }
}
</style>

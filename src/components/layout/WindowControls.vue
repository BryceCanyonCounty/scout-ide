<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { isTauriRuntime } from '@/composables/useBackend';

const isDesktop = isTauriRuntime();
const maximized = ref(false);
let unlistenResize: (() => void) | null = null;

async function win() {
  return getCurrentWindow();
}

async function syncMaximized() {
  if (!isDesktop) return;
  try {
    maximized.value = await (await win()).isMaximized();
  } catch {
    // ignore
  }
}

async function minimize() {
  try {
    await (await win()).minimize();
  } catch {
    // ignore
  }
}

async function toggleMaximize() {
  try {
    await (await win()).toggleMaximize();
    window.setTimeout(syncMaximized, 60);
  } catch {
    // ignore
  }
}

async function closeWindow() {
  try {
    await (await win()).close();
  } catch {
    // ignore
  }
}

onMounted(async () => {
  if (!isDesktop) return;
  await syncMaximized();
  try {
    unlistenResize = await (await win()).onResized(() => syncMaximized());
  } catch {
    // ignore
  }
});

onBeforeUnmount(() => unlistenResize?.());

defineExpose({ toggleMaximize });
</script>

<template>
  <div v-if="isDesktop" class="win-controls" aria-label="Window controls">
    <button class="wc-btn" title="Minimize" aria-label="Minimize" @click="minimize">
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
        <path d="M0 5h10" stroke="currentColor" stroke-width="1" />
      </svg>
    </button>
    <button
      class="wc-btn"
      :title="maximized ? 'Restore Down' : 'Maximize'"
      :aria-label="maximized ? 'Restore Down' : 'Maximize'"
      @click="toggleMaximize"
    >
      <svg v-if="!maximized" width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
        <rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" stroke-width="1" />
      </svg>
      <svg v-else width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
        <path d="M2.5 0.5h7v7" fill="none" stroke="currentColor" stroke-width="1" />
        <rect x="0.5" y="2.5" width="7" height="7" fill="none" stroke="currentColor" stroke-width="1" />
      </svg>
    </button>
    <button class="wc-btn wc-close" title="Close" aria-label="Close" @click="closeWindow">
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
        <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" stroke-width="1" />
      </svg>
    </button>
  </div>
</template>

<style scoped>
.win-controls {
  display: flex;
  align-self: stretch;
  margin-left: 6px;
  margin-right: -10px;
}
.wc-btn {
  width: 46px;
  height: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: none;
  border-radius: 0;
  background: transparent;
  color: var(--text2);
  cursor: default;
  transition: background-color 120ms var(--ease), color 120ms var(--ease);
}
.wc-btn:hover {
  background: var(--chip);
  color: var(--text);
}
.wc-btn:active {
  transform: none;
  background: var(--line2);
}
.wc-close:hover {
  background: #c42b1c;
  color: #fff;
}
.wc-close:active {
  background: #a52416;
  color: #fff;
}
</style>

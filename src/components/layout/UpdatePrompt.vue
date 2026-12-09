<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { ArrowUpCircle, ChevronDown, RefreshCw, TriangleAlert, X } from 'lucide-vue-next';
import {
  appUpdate,
  dismissAppUpdate,
  downloadAppUpdate,
  installAppUpdate,
  retryAppUpdate,
} from '@/composables/useAppUpdate';

const props = defineProps<{
  /** Files with unsaved changes. Restarting would lose them, so the popup says so. */
  unsavedCount: number;
}>();

const emit = defineEmits<{ (e: 'save-all'): void }>();

const notesOpen = ref(false);
watch(
  () => appUpdate.version,
  () => (notesOpen.value = false)
);

const visible = computed(
  () =>
    appUpdate.promptOpen &&
    !appUpdate.pageOpen &&
    ['available', 'downloading', 'ready', 'installing', 'error'].includes(appUpdate.status)
);

const percent = computed(() =>
  appUpdate.total > 0 ? Math.min(100, Math.round((appUpdate.received / appUpdate.total) * 100)) : 0
);

function mb(n: number) {
  return `${(n / 1e6).toFixed(n >= 1e7 ? 0 : 1)} MB`;
}

const title = computed(() => {
  switch (appUpdate.status) {
    case 'downloading':
      return `Downloading Scout IDE ${appUpdate.version}`;
    case 'ready':
      return `Scout IDE ${appUpdate.version} is ready`;
    case 'installing':
      return 'Installing the update…';
    case 'error':
      return 'Update problem';
    default:
      return `Scout IDE ${appUpdate.version} is available`;
  }
});
</script>

<template>
  <Transition name="update-pop">
    <aside v-if="visible" class="update-prompt" role="dialog" aria-live="polite" :aria-label="title">
      <header>
        <TriangleAlert v-if="appUpdate.status === 'error'" :size="18" class="icon warn" />
        <ArrowUpCircle v-else :size="18" class="icon" />
        <strong>{{ title }}</strong>
        <button
          v-if="appUpdate.status !== 'installing'"
          class="close"
          aria-label="Close"
          title="Close"
          @click="dismissAppUpdate"
        >
          <X :size="14" />
        </button>
      </header>

      <template v-if="appUpdate.status === 'available'">
        <p>
          You have {{ appUpdate.currentVersion || 'an older version' }}. It downloads while you keep working.
        </p>
        <template v-if="appUpdate.notes">
          <button class="notes-toggle" :aria-expanded="notesOpen" @click="notesOpen = !notesOpen">
            <ChevronDown :size="13" :class="{ flipped: notesOpen }" /> What's new
          </button>
          <div v-if="notesOpen" class="notes">{{ appUpdate.notes }}</div>
        </template>
        <footer>
          <button class="ghost" @click="dismissAppUpdate">Later</button>
          <button class="primary" @click="downloadAppUpdate">Update</button>
        </footer>
      </template>

      <template v-else-if="appUpdate.status === 'downloading'">
        <div class="bar" :class="{ unknown: !appUpdate.total }">
          <span :style="{ width: appUpdate.total ? `${percent}%` : '100%' }"></span>
        </div>
        <p class="small">
          <template v-if="appUpdate.total">{{ mb(appUpdate.received) }} of {{ mb(appUpdate.total) }}</template>
          <template v-else>{{ mb(appUpdate.received) }} so far</template>
          · you can keep working
        </p>
      </template>

      <template v-else-if="appUpdate.status === 'ready'">
        <p>Restart Scout to finish. It takes a few seconds and reopens by itself.</p>
        <p v-if="props.unsavedCount > 0" class="unsaved">
          <TriangleAlert :size="13" />
          {{ props.unsavedCount }} unsaved {{ props.unsavedCount === 1 ? 'file' : 'files' }}. Save before
          restarting.
          <button class="link" @click="emit('save-all')">Save all</button>
        </p>
        <footer>
          <button class="ghost" @click="dismissAppUpdate">Later</button>
          <button class="primary" @click="installAppUpdate">
            <RefreshCw :size="13" /> Restart now
          </button>
        </footer>
      </template>

      <template v-else-if="appUpdate.status === 'installing'">
        <div class="bar unknown"><span style="width: 100%"></span></div>
        <p class="small">Scout will close and reopen.</p>
      </template>

      <template v-else>
        <p>{{ appUpdate.error }}</p>
        <footer>
          <button class="ghost" @click="dismissAppUpdate">Close</button>
          <button class="primary" @click="retryAppUpdate">Try again</button>
        </footer>
      </template>
    </aside>
  </Transition>
</template>

<style scoped>
.update-prompt {
  position: fixed;
  top: 52px;
  right: 18px;
  z-index: 2500;
  width: 340px;
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 13px 14px 12px;
  border-radius: 12px;
  background: var(--surface);
  border: 1px solid var(--acc-border);
  box-shadow: var(--shadow);
  color: var(--text);
  font-size: 12.5px;
  line-height: 1.45;
}
header {
  display: flex;
  align-items: center;
  gap: 8px;
}
header strong {
  flex: 1;
  font-size: 13px;
}
.icon { color: var(--acc); flex-shrink: 0; }
.icon.warn { color: var(--warn); }
.close {
  display: grid;
  place-items: center;
  width: 22px;
  height: 22px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
}
.close:hover { background: var(--subtle); color: var(--text); }
p { margin: 0; color: var(--text2); }
.small { font-size: 11.5px; color: var(--muted); }
.notes-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  align-self: flex-start;
  padding: 0;
  border: none;
  background: none;
  color: var(--acc);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.notes-toggle svg { transition: transform 0.15s ease; }
.notes-toggle svg.flipped { transform: rotate(180deg); }
.notes {
  max-height: 170px;
  overflow: auto;
  padding: 8px 10px;
  border-radius: 8px;
  background: var(--subtle);
  border: 1px solid var(--line2);
  color: var(--text2);
  font-size: 12px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.unsaved {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  color: var(--warn);
}
.link {
  padding: 0;
  border: none;
  background: none;
  color: var(--acc);
  font: inherit;
  font-weight: 600;
  text-decoration: underline;
  cursor: pointer;
}
footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 2px;
}
.primary,
.ghost {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 13px;
  border-radius: 8px;
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}
.primary { background: var(--acc); color: var(--on-acc); border: none; }
.ghost { background: var(--subtle); color: var(--text); border: 1px solid var(--line2); }
.bar {
  height: 6px;
  border-radius: 999px;
  background: var(--line2);
  overflow: hidden;
}
.bar span {
  display: block;
  height: 100%;
  border-radius: 999px;
  background: var(--acc);
  transition: width 0.2s linear;
}
.bar.unknown span { animation: update-pulse 1.1s ease-in-out infinite; }
@keyframes update-pulse {
  50% { opacity: 0.4; }
}
.update-pop-enter-active,
.update-pop-leave-active { transition: opacity 180ms ease, transform 220ms ease; }
.update-pop-enter-from,
.update-pop-leave-to { opacity: 0; transform: translateY(-8px); }
@media (prefers-reduced-motion: reduce) {
  .update-pop-enter-active,
  .update-pop-leave-active { transition: none; }
  .bar.unknown span { animation: none; }
}
</style>

<script setup lang="ts">
import { computed, inject, ref, watch, onBeforeUnmount } from 'vue';
import { liveKey } from '@/core/workspace/live';
import { isTauriRuntime } from '@/composables/useBackend';
const props = defineProps<{ visible: boolean; serverRunning: boolean; root: string | null }>();
const emit = defineEmits<{ setup: []; open: [path: string, line: number] }>();
const {
  status,
  visible: debugVisible,
  error,
  busy,
  side,
  lines,
  dirty,
  target,
  syncNeeded,
  clearBreakpoints,
  outOfSync,
  control,
  attach,
} = inject(liveKey)!;
watch(
  () => props.visible,
  (v) => {
    debugVisible.value = v;
  },
  { immediate: true }
);
onBeforeUnmount(() => {
  debugVisible.value = false;
});
const watchName = ref('');
const watches = ref<string[]>([]);
watch(
  () => props.root,
  () => {
    watches.value = [];
    watchName.value = '';
  }
);
const vars = computed(() => status.value?.pause?.locals ?? []);
const canAttach = computed(
  () =>
    !busy.value &&
    status.value?.private &&
    target.value &&
    !dirty.value &&
    (side.value === 'server' || status.value.client)
);
function pin(key: string) {
  if (/^[a-zA-Z_]\w*$/.test(key) && !watches.value.includes(key)) watches.value.push(key);
  watchName.value = '';
}
</script>
<template>
  <section class="live" aria-label="Live Lua debugger">
    <p v-if="!isTauriRuntime()">Use the Windows desktop app to attach to a live resource.</p>
    <template v-else-if="status?.recovery">
      <p role="alert">{{ status.message }}</p>
      <button :disabled="busy" @click="control('recover')">Save original as a separate copy</button>
    </template>
    <template v-else-if="!status?.id">
      <div class="actions">
        <strong>{{ status?.connected ? 'Local debugger connected' : 'Live Lua debugging' }}</strong>
        <template v-if="!status?.connected">
          <button :disabled="!root || busy" @click="emit('setup')">Update Live Reload</button>
          <button :disabled="!serverRunning || busy" @click="control('enable')">
            Enable for this server
          </button>
        </template>
        <template v-else>
          <select v-model="side" aria-label="Debug runtime">
            <option value="server">FXServer</option>
            <option value="client">RedM client</option>
          </select>
          <button :disabled="!canAttach" @click="attach()">
            Attach to {{ side === 'client' ? 'RedM' : 'FXServer' }}
          </button>
          <button v-if="serverRunning" :disabled="busy" @click="control('disable')">Disable debugging</button>
        </template>
      </div>
      <p v-if="!status?.connected">
        Update the companion, start a local test server, then enable debugging. For an external development
        server, run <code>set scout_live_debug 1</code> in its console.
      </p>
      <p v-else-if="!status.private">
        Disconnect remote players before attaching. Only a private server with at most one loopback player is
        supported.
      </p>
      <p v-else-if="side === 'client' && !status.client">
        Join the local server in RedM to debug a client script.
      </p>
      <p v-else-if="!target || dirty">Open a saved resource Lua file and save any changes.</p>
      <p v-else>
        {{ target.path }} · Press F9 on a statement to toggle a breakpoint. A pause stops one Lua task for up
        to two minutes.
      </p>
    </template>
    <template v-else>
      <div class="actions">
        <strong>{{ status.side === 'client' ? 'RedM' : 'FXServer' }} · {{ status.resource }}</strong>
        <button v-if="status.phase === 'running'" :disabled="busy" @click="control('pause')">
          Pause next
        </button>
        <template v-if="status.phase === 'paused'">
          <button :disabled="busy" @click="control('continue')">Continue · F5</button>
          <button :disabled="busy" @click="control('over')">Step over · F10</button>
          <button :disabled="busy" @click="control('into')">Step into · F11</button>
          <button :disabled="busy" @click="control('out')">Step out · ⇧F11</button>
        </template>
        <button :disabled="busy || status.phase === 'stopping'" @click="control('stop')">Detach · ⇧F5</button>
      </div>
      <button
        class="source"
        v-if="status.path"
        :disabled="outOfSync"
        @click="emit('open', status.path, status.pause?.line || 1)"
      >
        {{ status.path }}
      </button>
      <p v-if="outOfSync" role="alert">
        The editor differs from the running script. Detach, save your changes and attach again to update line
        numbers.
      </p>
    </template>
    <div v-if="status?.connected && !status.recovery && (target || status.id)" class="actions">
      <span>Breakpoints · {{ (outOfSync ? status.breaks : lines).join(', ') || 'none' }}</span>
      <button v-if="lines.length && !outOfSync" :disabled="busy" @click="clearBreakpoints">
        Clear breakpoints
      </button>
      <button
        v-if="syncNeeded && ['paused', 'running'].includes(status.phase)"
        :disabled="busy"
        @click="control('breaks')"
      >
        Sync breakpoints
      </button>
    </div>
    <p v-if="status?.message && !status.recovery" role="status">{{ status.message }}</p>
    <p v-if="error" role="alert">{{ error }}</p>
    <div v-if="status?.pause" class="columns">
      <section>
        <strong>Locals</strong>
        <p v-if="!vars.length">No visible locals.</p>
        <button v-for="v in vars" :key="v.name" :title="'Watch ' + v.name" @click="pin(v.name)">
          <code>{{ v.name }} = {{ v.value }}</code> <small>{{ v.kind }}</small>
        </button>
      </section>
      <section>
        <strong>Watch</strong>
        <form @submit.prevent="pin(watchName.trim())">
          <input v-model="watchName" placeholder="Variable name" aria-label="Watch variable" maxlength="80" />
          <button :disabled="!/^[a-zA-Z_]\w*$/.test(watchName.trim())">Pin</button>
        </form>
        <button v-for="key in watches" :key="key" @click="watches = watches.filter((w) => w !== key)">
          <code>{{ key }} = {{ vars.find((v) => v.name === key)?.value ?? 'out of scope' }}</code> ×
        </button>
      </section>
      <section>
        <strong>Call stack</strong>
        <p v-for="(frame, i) in status.pause.stack" :key="i">
          {{ frame.name }} · {{ frame.file }} {{ frame.line > 0 ? '· ' + frame.line : '' }}
        </p>
      </section>
    </div>
  </section>
</template>
<style scoped>
.live {
  display: grid;
  gap: 6px;
  overflow-wrap: anywhere;
}
.actions,
form {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
}
input,
select {
  color: var(--text);
  background: var(--surface, var(--bg));
  border: 1px solid var(--line);
  padding: 4px;
  border-radius: 4px;
  min-width: 0;
  max-width: 100%;
}
p {
  margin: 0;
}
[role='alert'] {
  color: var(--danger, var(--text));
}
.columns {
  display: grid;
  gap: 10px;
  grid-template-columns: repeat(auto-fit, minmax(195px, 1fr));
}
.columns section {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.columns button,
.source {
  text-align: left;
  overflow-wrap: anywhere;
}
strong {
  color: var(--acc);
}
small {
  opacity: 0.8;
}
</style>

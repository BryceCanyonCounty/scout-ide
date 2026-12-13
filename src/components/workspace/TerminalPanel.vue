<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { friendlyError } from '@/composables/useBackend';

const props = defineProps<{ root: string }>();
const host = ref<HTMLDivElement>();
const id = crypto.randomUUID();
let off: UnlistenFn | undefined;
let closed = false;
let input = Promise.resolve();
const term = new Terminal({
  fontSize: 13,
  scrollback: 4000,
  theme: { background: '#151313' },
  cursorBlink: false,
});
const fit = new FitAddon();
const resize = new ResizeObserver(() => {
  if (host.value?.clientWidth) fit.fit();
});
function send(args: Record<string, unknown>) {
  input = input
    .then(() => invoke<void>('terminal_input', { id, ...args }))
    .catch((e) => term.writeln(friendlyError(e)));
}
onMounted(async () => {
  term.loadAddon(fit);
  term.open(host.value!);
  fit.fit();
  try {
    off = await listen<[string, number[]]>('terminal-data', ({ payload: [session, bytes] }) => {
      if (id !== session || closed) return;
      if (bytes.length) term.write(new Uint8Array(bytes));
      else term.writeln('\r\nShell exited. Use Restart Terminal in the command palette.');
    });
    if (closed) return off();
    // Listen before launch so the Windows console receives its initial cursor reply.
    term.onData((data) => send({ data }));
    await invoke('open_terminal', { root: props.root, id, rows: term.rows, cols: term.cols });
    if (closed) return send({});
    term.onResize(({ rows, cols }) => send({ rows, cols }));
    resize.observe(host.value!);
    term.focus();
  } catch (e) {
    term.writeln(friendlyError(e));
  }
});
onBeforeUnmount(() => {
  closed = true;
  resize.disconnect();
  off?.();
  send({});
  term.dispose();
});
</script>

<template><div ref="host" class="terminal" aria-label="Workspace terminal"></div></template>
<style scoped>
.terminal {
  min-height: 0;
  overflow: hidden;
  padding: 4px 10px;
  background: #151313;
  flex: 1;
}
</style>

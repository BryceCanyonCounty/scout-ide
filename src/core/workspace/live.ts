import { invoke } from '@tauri-apps/api/core';
import { computed, onBeforeUnmount, provide, ref, shallowRef, watch, type InjectionKey, type Ref } from 'vue';
import { isTauriRuntime, friendlyError } from '@/composables/useBackend';
import { askUser } from '@/composables/useConfirm';

export type LiveSide = 'server' | 'client';
interface StopPoint {
  line: number;
  hit: number;
  locals: { name: string; value: string; kind: string }[];
  stack: { file: string; line: number; name: string }[];
}
export interface LiveStatus {
  connected: boolean;
  private: boolean;
  client: boolean;
  recovery: boolean;
  message: string;
  phase: 'idle' | 'inspecting' | 'loading' | 'paused' | 'running' | 'resuming' | 'stopping';
  id: string | null;
  resource: string | null;
  path: string | null;
  side: LiveSide | null;
  pause: StopPoint | null;
  breaks: number[];
}
type Editor = { path: string; content: string; savedContent: string; kind: string };
export const liveKey: InjectionKey<ReturnType<typeof useLiveDebugger>> = Symbol('Live debugger');

export function useLiveDebugger(
  root: Ref<string | null>,
  file: Ref<Editor | undefined | null>,
  points: Ref<Record<string, number[]>>,
  documents: Ref<Editor[]>,
  paused: (path: string, line: number) => void
) {
  const status = shallowRef<LiveStatus>();
  const visible = ref(false);
  const busy = ref(false);
  const error = ref('');
  const selected = ref<LiveSide>('server');
  const sideChosen = ref(false);
  const target = computed(() =>
    file.value?.kind === 'code' &&
    file.value.path.toLowerCase().endsWith('.lua') &&
    !file.value.path.startsWith('playground/')
      ? file.value
      : undefined
  );
  const dirty = computed(() => target.value && target.value.content !== target.value.savedContent);
  const side = computed({
    get: () =>
      sideChosen.value
        ? selected.value
        : /(^|[/\\])client([/\\.]|$)/i.test(target.value?.path ?? '')
          ? 'client'
          : 'server',
    set: (value: LiveSide) => {
      selected.value = value;
      sideChosen.value = true;
    },
  });
  const savedAtAttach = shallowRef<string>();
  const outOfSync = computed(() => {
    const path = status.value?.path;
    if (!path || savedAtAttach.value == null) return false;
    const tab = documents.value.find((item) => item.path === path);
    return !!tab && (tab.content !== savedAtAttach.value || tab.savedContent !== savedAtAttach.value);
  });
  const empty: number[] = [];
  const breakpointFile = computed(() => status.value?.path ?? target.value?.path);
  const lines = computed(() => points.value[breakpointFile.value ?? ''] ?? empty);
  function clearBreakpoints() {
    if (breakpointFile.value) points.value[breakpointFile.value] = [];
  }
  const currentLine = computed(() =>
    status.value?.path === target.value?.path && !outOfSync.value ? status.value?.pause?.line : undefined
  );
  const syncNeeded = computed(
    () => !!status.value?.id && !outOfSync.value && lines.value.join(',') !== status.value.breaks.join(',')
  );
  let version = 0;
  let timer: number | undefined;
  let disposed = false;
  let lastSync = '';
  let activeRoot: string | null = null;

  function receive(value: LiveStatus) {
    if (!value || disposed) return;
    const previous = status.value;
    status.value = value;
    if (
      value.phase === 'paused' &&
      value.pause &&
      value.path &&
      (value.pause.hit !== previous?.pause?.hit || previous?.id !== value.id)
    ) {
      if (root.value === activeRoot) paused(value.path, outOfSync.value ? 0 : value.pause.line);
    }
    if (!value.id) {
      lastSync = '';
      activeRoot = null;
      savedAtAttach.value = undefined;
    }
  }
  function schedule(delay = 320) {
    window.clearTimeout(timer);
    if (!disposed && (status.value?.id || visible.value)) timer = window.setTimeout(poll, delay);
  }
  async function poll() {
    if (!isTauriRuntime() || disposed) return;
    if (busy.value) return schedule();
    const before = ++version;
    try {
      const next = await invoke<LiveStatus>('debug_live_status');
      if (version === before) receive(next);
      if (status.value?.id && activeRoot !== root.value && status.value.phase !== 'stopping')
        await control('stop');
      else if (syncNeeded.value && ['paused', 'running'].includes(status.value?.phase ?? '')) {
        const key = lines.value.join(',') + '|' + status.value?.id;
        if (key !== lastSync) {
          lastSync = key;
          await control('breaks');
        }
      }
    } catch (e) {
      error.value = friendlyError(e);
    } finally {
      schedule(status.value?.id ? 260 : 1000);
    }
  }
  async function run(name: string, args: Record<string, unknown>) {
    if (busy.value) return;
    ++version;
    busy.value = true;
    error.value = '';
    try {
      receive(await invoke<LiveStatus>(name, args));
    } catch (e) {
      error.value = friendlyError(e);
    } finally {
      busy.value = false;
      schedule();
    }
  }
  async function control(action: string) {
    await run('debug_live_control', {
      action,
      id: status.value?.id ?? '',
      hit: status.value?.pause?.hit ?? null,
      breaks: action === 'breaks' ? lines.value : null,
    });
  }
  async function attach() {
    const tab = target.value;
    const folder = root.value;
    if (!folder || !tab || dirty.value) return;
    const choice = await askUser({
      title: 'Debug this resource live?',
      message:
        'Use a private local server. Scout restarts the resource and briefly replaces the saved Lua file with a debug build. It restores the original as soon as the script loads. Local values will be visible here. Detaching restarts the resource again.',
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'go', label: 'Attach debugger', kind: 'primary' },
      ],
    });
    if (choice !== 'go' || folder !== root.value || tab.path !== target.value?.path || dirty.value) return;
    activeRoot = folder;
    savedAtAttach.value = tab.content;
    await run('debug_live_attach', {
      target: { root: folder, path: tab.path, content: tab.content, side: side.value, breaks: lines.value },
    });
  }
  function shortcut(ev: KeyboardEvent) {
    if (!status.value?.id || ev.altKey || ev.ctrlKey || ev.metaKey || ev.repeat) return false;
    const action =
      ev.key === 'F5' && ev.shiftKey
        ? 'stop'
        : status.value.phase !== 'paused'
          ? null
          : ev.key === 'F5'
            ? 'continue'
            : ev.key === 'F10'
              ? 'over'
              : ev.key === 'F11'
                ? ev.shiftKey
                  ? 'out'
                  : 'into'
                : null;
    if (!action) {
      if (ev.key !== 'F5') return false;
      ev.preventDefault();
      return true;
    }
    ev.preventDefault();
    void control(action);
    return true;
  }
  watch(visible, () => schedule(0));
  watch(
    () => target.value?.path,
    () => {
      sideChosen.value = false;
    }
  );
  watch(lines, () => {
    lastSync = '';
    schedule(0);
  });
  watch(root, () => {
    if (status.value?.id) void control('stop');
  });
  onBeforeUnmount(() => {
    disposed = true;
    window.clearTimeout(timer);
    if (status.value?.id) void control('stop');
  });
  const live = {
    status,
    visible,
    error,
    busy,
    side,
    lines,
    currentLine,
    dirty,
    target,
    syncNeeded,
    clearBreakpoints,
    outOfSync,
    control,
    attach,
    shortcut,
  };
  provide(liveKey, live);
  return live;
}

// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createApp, nextTick, ref } from 'vue';
import { useLiveDebugger, type LiveStatus } from './live';

const { invoke, askUser } = vi.hoisted(() => ({ invoke: vi.fn(), askUser: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@/composables/useConfirm', () => ({ askUser }));
vi.mock('@/composables/useBackend', () => ({ isTauriRuntime: () => true, friendlyError: String }));

let cleanup = () => {};
afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.clearAllMocks();
});

function setup() {
  vi.useFakeTimers();
  const root = ref('C:/fixture');
  const path = root.value + '/client.lua';
  const tab = { kind: 'code', path, content: 'print(3)', savedContent: 'print(3)' };
  const file = ref(tab);
  const points = ref({ [path]: [1] });
  const paused = vi.fn();
  askUser.mockResolvedValue('go');
  const state: LiveStatus = {
    id: 'test',
    path,
    side: 'client',
    connected: true,
    private: true,
    client: true,
    recovery: false,
    resource: 'fixture',
    message: '',
    phase: 'paused',
    pause: { hit: 1, line: 1, locals: [], stack: [] },
    breaks: [1],
  };
  invoke.mockImplementation(async (method: string, params?: { action?: string; breaks?: number[] }) => {
    if (method === 'debug_live_control' && params?.action === 'stop')
      return { ...state, id: null, pause: null, phase: 'idle', breaks: [] };
    if (params?.action === 'breaks') state.breaks = params.breaks ?? [];
    return { ...state };
  });
  let live!: ReturnType<typeof useLiveDebugger>;
  const app = createApp({
    setup() {
      live = useLiveDebugger(root, file, points, ref([tab]), paused);
      return () => null;
    },
  });
  app.mount(document.createElement('div'));
  cleanup = () => app.unmount();
  return { live, file, points, paused, root, path, state };
}

describe('live Lua controls', () => {
  it('prefers client scripts, waits for approval, and binds stepping to this hit', async () => {
    const { live, paused, path } = setup();
    expect(live.side.value).toBe('client');
    askUser.mockResolvedValueOnce('cancel');
    await live.attach();
    expect(invoke).not.toHaveBeenCalled();
    await live.attach();
    expect(paused).toHaveBeenCalledWith(path, 1);
    expect(live.currentLine.value).toBe(1);
    expect(live.shortcut(new KeyboardEvent('keydown', { key: 'F11', shiftKey: true }))).toBe(true);
    expect(invoke).toHaveBeenLastCalledWith('debug_live_control', {
      id: 'test',
      action: 'out',
      hit: 1,
      breaks: null,
    });
    await vi.advanceTimersByTimeAsync(1100);
    expect(paused).toHaveBeenCalledTimes(1);
  });

  it('does not attach a draft or move active runtime breakpoints onto a newer revision', async () => {
    const { live, points, file, path, state, paused } = setup();
    file.value.content = 'draft';
    await live.attach();
    expect(askUser).not.toHaveBeenCalled();
    file.value.content = file.value.savedContent;
    await live.attach();
    file.value.content = '\nprint(3)';
    points.value[path] = [2];
    await nextTick();
    expect(live.currentLine.value).toBeUndefined();
    expect(live.outOfSync.value).toBe(true);
    state.pause = { line: 1, hit: 2, stack: [], locals: [] };
    await vi.advanceTimersByTimeAsync(500);
    expect(paused).toHaveBeenLastCalledWith(path, 0);
    expect(invoke.mock.calls.some(([_, args]) => args?.action === 'breaks')).toBe(false);
    file.value.savedContent = file.value.content;
    expect(live.outOfSync.value).toBe(true);
  });

  it('synchronizes clearing all points and detaches on workspace changes', async () => {
    const { live, root } = setup();
    await live.attach();
    live.clearBreakpoints();
    await nextTick();
    await vi.advanceTimersByTimeAsync(500);
    expect(invoke).toHaveBeenCalledWith(
      'debug_live_control',
      expect.objectContaining({ action: 'breaks', breaks: [] })
    );
    expect(live.syncNeeded.value).toBe(false);
    root.value = 'C:/other';
    await nextTick();
    expect(invoke).toHaveBeenLastCalledWith(
      'debug_live_control',
      expect.objectContaining({ action: 'stop', id: 'test' })
    );
  });
});

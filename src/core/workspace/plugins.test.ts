// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createApp, nextTick, ref } from 'vue';
import { usePlugins, type Installed } from './plugins';
import type { Diagnostic } from '@/composables/useBackend';
import type { LiveStatus } from './live';

const { invoke, askUser } = vi.hoisted(() => ({ invoke: vi.fn(), askUser: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));
vi.mock('@/composables/useConfirm', () => ({ askUser }));
vi.mock('@/composables/useBackend', () => ({ isTauriRuntime: () => true, friendlyError: String }));

const folder = 'C:/shop';
const path = folder + '/client.lua';
const issue: Diagnostic = {
  file_path: path,
  code: 'sample.notes',
  category: 'plugin',
  message: 'An open note',
  severity: 'info',
  line: 1,
  col: 1,
  end_col: 2,
};
const empty = { diagnostics: [], edits: [], notifications: [], truncated: false };
function plugin(): Installed {
  return {
    manifest: {
      api: 1,
      id: 'sample.notes',
      name: 'Notes',
      description: 'Sample plugin',
      version: '1.0.0',
      permissions: ['editor.read', 'changes.propose', 'diagnostics', 'debug.observe'],
      events: ['open', 'save', 'debug_pause'],
      settings: [],
      commands: [{ id: 'fix', title: 'Fix', input: 'Enter note' }],
    },
    settings: {},
    fingerprint: '1234',
    enabled: true,
    failures: 0,
  };
}
const flush = () => new Promise<void>((resolve) => setTimeout(resolve, 0));
let unmount = () => {};
afterEach(() => {
  unmount();
  vi.resetAllMocks();
});

async function setup() {
  const p = plugin();
  const root = ref<string | null>(folder);
  const doc = ref({ kind: 'code', path, content: '-- TODO' });
  const live = ref<LiveStatus>();
  const diagnostics = ref<Diagnostic[]>([]);
  const review = vi.fn().mockResolvedValue([]);
  const notify = vi.fn(),
    show = vi.fn();
  const run = vi.fn().mockImplementation(async (req) => {
    if (req.event === 'open' || req.event === 'save') {
      return { ...empty, diagnostics: req.editor.content.includes('TODO') ? [issue] : [] };
    }
    if (req.event === 'activate') return { ...empty, panel: { title: 'Activated', body: 'Ready' } };
    return empty;
  });
  invoke.mockImplementation(async (method, params) => {
    if (method === 'plugin_list') return params.root === folder ? [p] : [];
    if (method === 'plugin_run') return run(params.request);
    if (method === 'plugin_change') p.enabled = params.change.action === 'enable';
  });
  let host!: ReturnType<typeof usePlugins>;
  const app = createApp({
    setup() {
      host = usePlugins(
        root,
        doc,
        ref({ line: 1, col: 2, selectedText: 'TODO' }),
        live,
        diagnostics,
        review,
        show,
        notify
      );
      return () => null;
    },
  });
  app.mount(document.createElement('div'));
  unmount = () => app.unmount();
  await flush();
  return { host, root, doc, p, diagnostics, run, live, review, show, notify };
}

describe('plugin workspace lifecycle', () => {
  it('publishes matching diagnostics only, including grouped saves of background tabs', async () => {
    const { host, doc, diagnostics, run } = await setup();
    expect(run.mock.calls.map(([r]) => r.event)).toEqual(['activate', 'open']);
    expect(diagnostics.value).toEqual([issue]);
    host.saved({ ...doc.value, path: folder + '/server.lua', content: 'print(3)' });
    await flush();
    expect(run.mock.lastCall?.[0].editor.selection).toBe('');
    expect(diagnostics.value).toEqual([issue]);
    doc.value.content = '-- fixed';
    await nextTick();
    expect(diagnostics.value).toEqual([]);
    host.saved(doc.value);
    await flush();
    expect(diagnostics.value).toEqual([]);
  });

  it('sends one metadata-only event per real stop in this workspace', async () => {
    const { live, run } = await setup();
    run.mockClear();
    const stop: LiveStatus = {
      connected: true,
      private: true,
      client: true,
      recovery: false,
      message: '',
      phase: 'paused',
      id: 'abc',
      resource: 'shop',
      path,
      side: 'client',
      breaks: [7],
      pause: { hit: 1, line: 7, stack: [], locals: [{ name: 'count', value: '5', kind: 'number' }] },
    };
    live.value = stop;
    await flush();
    live.value = { ...stop, message: 'same stop' };
    await flush();
    live.value = { ...stop, path: 'C:/shop2/server.lua', id: 'other-session' };
    await flush();
    expect(run).toHaveBeenCalledTimes(1);
    expect(run.mock.calls[0][0]).toMatchObject({
      event: 'debug_pause',
      editor: null,
      debug: { resource: 'shop', side: 'client', line: 7 },
    });
    expect(run.mock.calls[0][0].debug).not.toHaveProperty('locals');
  });

  it('routes a palette command through the review gate and honors denied permission', async () => {
    const { host, p, run, doc, show, review, notify } = await setup();
    host.commands.value[0].run();
    expect(show).toHaveBeenCalledOnce();
    expect(host.focusedInput.value).toBe('fix');
    host.inputs.value['sample.notes/fix'] = 'note';
    const edit = { path, expected: doc.value.content, content: '-- done' };
    run.mockResolvedValueOnce({ ...empty, edits: [edit] });
    await host.run(p, p.manifest.commands[0]);
    expect(run).toHaveBeenLastCalledWith(
      expect.objectContaining({ event: 'command', input: 'note', fingerprint: '1234' })
    );
    expect(review).toHaveBeenCalledWith([edit], folder, 'Plugin · Notes');
    expect(notify).toHaveBeenCalledWith('Plugin changes discarded.');
    expect(doc.value.content).toBe('-- TODO');
    await host.change(p, 'disable');
    expect(host.commands.value).toHaveLength(0);
    expect(host.panels.value).toEqual({});
    askUser.mockResolvedValueOnce('cancel');
    await host.change(p, 'enable');
    expect(host.enabled.value).toHaveLength(0);
  });

  it('ignores a late command when the user has switched folders', async () => {
    const { host, root, p, run, review, diagnostics, notify } = await setup();
    let deliver!: (output: unknown) => void;
    run.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          deliver = resolve;
        })
    );
    const command = host.run(p, p.manifest.commands[0]);
    await flush();
    root.value = 'C:/elsewhere';
    await nextTick();
    deliver({
      ...empty,
      notifications: ['late'],
      panel: { title: 'old', body: 'stale' },
      edits: [{ path, content: 'stale' }],
    });
    await command;
    await flush();
    expect(host.panels.value).toEqual({});
    expect(diagnostics.value).toEqual([]);
    expect(review).not.toHaveBeenCalled();
    expect(notify).not.toHaveBeenCalled();
    expect(run.mock.lastCall?.[0]).toMatchObject({ root: folder, event: 'deactivate' });
  });
});

import {updateExtensions,type StudioAdditions} from '@/core/studio/extensions'
import { computed, provide, ref, shallowRef, watch, type InjectionKey, type Ref } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { askUser } from '@/composables/useConfirm';
import { friendlyError, isTauriRuntime, type Diagnostic, type FileEdit } from '@/composables/useBackend';
import type { IdeCommand } from '@/components/layout/CommandPalette.vue';
import type { Review } from './review';
import type { LiveStatus } from './live';
import { keyOf } from '@/core/editor/documents';

export const permissions = {
  'editor.read': 'Read source files you open or save, including editor drafts and selected text',
  'workspace.read': 'Read source files from this folder when you run a command',
  'changes.propose': 'Propose edits for your review',
  storage: 'Save plugin data for this folder on this PC',
  panel: 'Display a text panel in Plugins',
  diagnostics: 'Show editor diagnostics',
  'studio.extend':'Offer Studio actions, player account adapters, field options and test suites for you to select',
  'debug.observe': 'Receive the resource, side and line number of live pauses',
} as const;
type Permission = keyof typeof permissions;
interface Command {
  id: string;
  title: string;
  input?: string;
}
type Setting = string | number | boolean;
interface Manifest {
  api:number
  studio?:StudioAdditions
  id: string;
  name: string;
  description: string;
  version: string;
  permissions: Permission[];
  events: string[];
  settings: { key: string; label: string; default: Setting }[];
  commands: Command[];
}
interface Preview {
  manifest: Manifest;
  fingerprint: string;
}
export interface Installed extends Preview {
  enabled: boolean;
  previous?: string;
  failures: number;
  settings: Record<string, Setting>;
}
interface Result {
  panel?: { title: string; body: string };
  diagnostics: Diagnostic[];
  notifications: string[];
  edits: FileEdit[];
  truncated: boolean;
}
interface Editor {
  path: string;
  kind: string;
  content: string;
}
interface Column {
  line: number;
  col: number;
  selectedText: string;
}
type Event = 'open' | 'activate' | 'save' | 'deactivate' | 'debug_pause' | 'command';
export const pluginKey: InjectionKey<ReturnType<typeof usePlugins>> = Symbol('Scout plugins');

export function usePlugins(
  root: Ref<string | null>,
  file: Ref<Editor | null>,
  pos: Ref<Column>,
  live: Ref<LiveStatus | undefined>,
  sink: Ref<Diagnostic[]>,
  review: Review,
  show: () => void,
  notify: (text: string, kind?: 'info' | 'error') => void
) {
  const installed = shallowRef<Installed[]>([]);
  const enabled = computed(() => installed.value.filter((p) => p.enabled));
  watch(enabled,value=>updateExtensions(root.value?value:[]),{immediate:true,flush:'sync'})
  const preview = shallowRef<(Preview & { raw: string; source: string; replacing?: Installed }) | null>(null);
  const panels = ref<Record<string, NonNullable<Result['panel']>>>({});
  const issues = shallowRef<Record<string, { path: string; content: string; items: Diagnostic[] }>>({});
  const errors = ref<Record<string, string>>({});
  const error = ref('');
  const busy = ref(false);
  const selected = ref('');
  const inputs = ref<Record<string, string>>({});
  const focusedInput = ref('');
  let serial = 0;
  let operations = Promise.resolve();
  function queue(work: () => Promise<void>) {
    operations = operations.then(work).catch((e) => {
      error.value = friendlyError(e);
    });
    return operations;
  }
  watch([issues, enabled, () => file.value?.path, () => file.value?.content], () => {
    sink.value = enabled.value.flatMap((p) => {
      const entry = issues.value[p.manifest.id];
      return entry && file.value?.path === entry.path && file.value.content === entry.content
        ? entry.items
        : [];
    });
  });
  async function refresh() {
    if (!isTauriRuntime()) return;
    const expected = root.value;
    const version = serial;
    const list = await invoke<Installed[]>('plugin_list', { root: expected });
    if (version === serial && root.value === expected && Array.isArray(list)) installed.value = list;
  }
  function editor(e: Editor | null) {
    if (!e || e.kind !== 'code' || e.path.startsWith('playground/') || e.content.length > 256 * 1024)
      return null;
    const active = e.path === file.value?.path;
    return {
      path: e.path,
      content: e.content,
      line: active ? pos.value.line : 1,
      column: active ? pos.value.col : 1,
      selection: active ? pos.value.selectedText.slice(0, 64000) : '',
    };
  }
  async function execute(
    p: Installed,
    event: Event,
    folder: string,
    source: ReturnType<typeof editor> = null,
    command?: Command,
    input?: string,
    debug?: { line: number; side: string; resource: string }
  ) {
    if (event !== 'deactivate' && folder !== root.value) return;
    const id = p.manifest.id;
    const snapshot = p.manifest.permissions.includes('editor.read') ? source : null;
    const version = serial;
    try {
      const result = await invoke<Result>('plugin_run', {
        request: {
          root: folder,
          id,
          event,
          fingerprint: p.fingerprint,
          editor: snapshot,
          command: command?.id,
          input,
          debug,
        },
      });
      if (version !== serial || folder !== root.value || event === 'deactivate') return;
      delete errors.value[id];
      if (result.panel) panels.value[id] = result.panel;
      // A multi-file review can also save background tabs. Only the matching
      // editor revision may publish diagnostics or clear the active document's results.
      if (
        snapshot &&
        snapshot.path === file.value?.path &&
        snapshot.content === file.value.content &&
        (event === 'open' || event === 'save' || result.diagnostics.length)
      ) {
        issues.value = {
          ...issues.value,
          [id]: { path: snapshot.path, content: snapshot.content, items: result.diagnostics },
        };
      }
      for (const msg of result.notifications) notify(p.manifest.name + ' · ' + msg);
      if (event === 'command' && result.panel) {
        selected.value = id;
        show();
      }
      if (result.truncated) notify(p.manifest.name + ' used a partial workspace snapshot.');
      if (event === 'command' && result.edits.length) {
        const applied = await review(result.edits, folder, 'Plugin · ' + p.manifest.name);
        if (version !== serial || folder !== root.value) return;
        notify(
          applied.length
            ? `Applied changes from ${p.manifest.name} to ${applied.length} ${applied.length === 1 ? 'file' : 'files'}.`
            : 'Plugin changes discarded.'
        );
      }
    } catch (e) {
      if (version !== serial || folder !== root.value || event === 'deactivate') return;
      errors.value[id] = friendlyError(e);
      if (event === 'command' || event === 'activate')
        notify(p.manifest.name + ' · ' + errors.value[id], 'error');
      await refresh();
    }
  }
  function dispatch(event: 'open' | 'save', doc: Editor | null) {
    const folder = root.value;
    const snapshot = editor(doc);
    if (!folder || !snapshot || !enabled.value.length) return;
    const version = serial;
    void queue(async () => {
      if (version !== serial || (event === 'open' && file.value?.path !== snapshot.path)) return;
      for (const p of enabled.value.filter((p) => p.manifest.events.includes(event))) {
        await execute(p, event, folder, snapshot);
      }
    });
  }
  async function deactivate(folder: string | null, list = enabled.value) {
    if (folder) for (const p of list) await execute(p, 'deactivate', folder);
  }
  watch(
    root,
    (folder, old) => {
      const previous = enabled.value;
      const v = ++serial;
      installed.value = [];
      panels.value = {};
      errors.value = {};
      issues.value = {};
      preview.value = null;
      selected.value = '';
      inputs.value = {};
      focusedInput.value = '';
      error.value = '';
      void queue(async () => {
        await deactivate(old ?? null, previous);
        if (v !== serial) return;
        await refresh();
        if (!folder || v !== serial) return;
        for (const p of enabled.value) {
          if (v !== serial) return;
          await execute(p, 'activate', folder);
        }
        if (v === serial) dispatch('open', file.value);
      });
    },
    { immediate: true }
  );
  watch(
    () => file.value?.path,
    () => dispatch('open', file.value),
    { flush: 'post' }
  );
  watch(
    () => (live.value?.phase === 'paused' ? live.value.id + '-' + live.value.pause?.hit : null),
    (key) => {
      const status = live.value;
      const folder = root.value;
      if (!key || !status?.pause || !folder || !status.side || !status.resource) return;
      if (!status.path || !keyOf(status.path).startsWith(keyOf(folder).replace(/\/+$/, '') + '/')) return;
      const debug = { line: status.pause.line, side: status.side, resource: status.resource };
      const v = serial;
      void queue(async () => {
        if (v !== serial) return;
        for (const p of enabled.value.filter((p) => p.manifest.events.includes('debug_pause')))
          await execute(p, 'debug_pause', folder, null, undefined, undefined, debug);
      });
    }
  );
  async function guarded(action: () => Promise<void>) {
    if (busy.value) return;
    busy.value = true;
    error.value = '';
    try {
      await action();
    } catch (e) {
      error.value = friendlyError(e);
    } finally {
      busy.value = false;
    }
  }
  function inspect(raw: string) {
    return guarded(async () => {
      preview.value = null;
      const generation = serial;
      const inspected = await invoke<Preview>('plugin_inspect', { raw });
      if (generation !== serial) return;
      preview.value = {
        ...inspected,
        raw,
        source: JSON.parse(raw.replace(/^\uFEFF/, '')).main,
        replacing: installed.value.find((p) => p.manifest.id === inspected.manifest.id),
      };
    });
  }
  function install() {
    const p = preview.value;
    if (!p) return;
    const generation = serial;
    return guarded(() =>
      queue(async () => {
        if (generation !== serial) return;
        if (p.replacing?.enabled) await deactivate(root.value, [p.replacing]);
        await invoke('plugin_install', {
          raw: p.raw,
          fingerprint: p.fingerprint,
          replace: p.replacing?.fingerprint ?? null,
        });
        if (generation !== serial) return;
        preview.value = null;
        clear(p.manifest.id);
        selected.value = p.manifest.id;
        await refresh();
        notify(`Installed ${p.manifest.name} ${p.manifest.version}. Enable it for a folder to run it.`);
      })
    );
  }
  function clear(id: string) {
    for (const key of Object.keys(inputs.value)) if (key.startsWith(id + '/')) delete inputs.value[key];
    delete panels.value[id];
    delete errors.value[id];
    const copy = { ...issues.value };
    delete copy[id];
    issues.value = copy;
  }
  async function change(p: Installed, action: string, settings?: Record<string, Setting>) {
    const folder = root.value;
    const m = p.manifest;
    const prompts: Record<string, [string, string, string]> = {
      enable: [
        `Enable ${m.name} for this folder?`,
        folder +
          '\n\n' +
          (m.permissions.map((x) => '• ' + permissions[x]).join('\n') || 'No extra permissions.') +
          '\n\nOnly enable plugins from authors you trust.',
        'Enable plugin',
      ],
      uninstall: [
        'Uninstall ' + m.name + '?',
        'Remove the package, previous version, permissions and saved data for every folder.',
        'Uninstall',
      ],
      rollback: [
        'Roll back ' + m.name + '?',
        'Restore version ' + p.previous + ' and clear saved settings, data and permissions for all folders.',
        'Roll back',
      ],
      clear: ['Reset ' + m.name + '?', 'Clear settings and stored data for this folder.', 'Reset data'],
    };
    if (prompts[action]) {
      const [title, message, label] = prompts[action];
      const ok = await askUser({
        title,
        message,
        buttons: [
          { id: 'cancel', label: 'Cancel' },
          { id: 'yes', label, kind: action === 'enable' ? 'primary' : 'danger' },
        ],
      });
      if (ok !== 'yes' || folder !== root.value) return;
    }
    const generation = serial;
    await guarded(() =>
      queue(async () => {
        if (generation !== serial || folder !== root.value) return;
        const id = m.id;
        if (p.enabled && action !== 'settings') await deactivate(folder, [p]);
        await invoke('plugin_change', {
          change: { id, root: folder ?? '', action, settings, fingerprint: p.fingerprint },
        });
        if (generation !== serial) return;
        clear(id);
        await refresh();
        const updated = enabled.value.find((item) => item.manifest.id === id);
        if (folder && folder === root.value && updated) {
          await execute(updated, 'activate', folder);
          if (updated.manifest.events.includes('open') && enabled.value.includes(updated))
            await execute(updated, 'open', folder, editor(file.value));
        }
      })
    );
  }
  function run(p: Installed, cmd: Command) {
    const folder = root.value;
    if (!folder || !p.enabled) return;
    const key = p.manifest.id + '/' + cmd.id;
    const input = inputs.value[key] ?? '';
    const snapshot = editor(file.value);
    const generation = serial;
    focusedInput.value = '';
    return guarded(async () => {
      await queue(async () => {
        if (generation === serial && root.value === folder)
          await execute(p, 'command', folder, snapshot, cmd, input);
      });
    });
  }
  const commands = computed<IdeCommand[]>(() =>
    enabled.value.flatMap((p) =>
      p.manifest.commands.map((cmd) => ({
        id: 'plugin/' + p.manifest.id + '/' + cmd.id,
        category: p.manifest.name,
        label: cmd.title,
        run: () => {
          if (cmd.input) {
            preview.value = null;
            selected.value = p.manifest.id;
            focusedInput.value = cmd.id;
            show();
          } else void run(p, cmd);
        },
      }))
    )
  );
  const api = {
    installed,
    enabled,
    panels,
    errors,
    error,
    busy,
    selected,
    preview,
    inputs,
    focusedInput,
    inspect,
    install,
    change,
    run,
    refresh,
    commands,
    saved: (tab: Editor) => dispatch('save', tab),
    shutdown: () => queue(() => deactivate(root.value)),
  };
  provide(pluginKey, api);
  return api;
}

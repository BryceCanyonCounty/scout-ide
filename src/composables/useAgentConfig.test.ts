// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { nextTick } from 'vue';

// Every backend call goes through Tauri's `invoke`; the tests stand in for the desktop app.
const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock('@tauri-apps/api/core', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@tauri-apps/api/core')>()),
  invoke,
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

type AgentConfigModule = typeof import('./useAgentConfig');

/** A promise the test settles by hand, to hold a save "on its way". */
function deferred() {
  let resolve!: () => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<void>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const flush = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
};

const commands = () => invoke.mock.calls.map(([cmd]) => cmd as string);
const saves = () => invoke.mock.calls.filter(([cmd]) => cmd === 'save_api_key_cmd').map(([, args]) => args);

/** Load a fresh copy of the module, as the app does on start. */
async function load({ desktop = true, saved = [] as string[] } = {}): Promise<AgentConfigModule> {
  vi.resetModules();
  if (desktop) (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  else delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  invoke.mockImplementation(async (cmd: string) => (cmd === 'saved_api_keys_cmd' ? saved : undefined));
  const mod = await import('./useAgentConfig');
  await flush();
  return mod;
}

/** Type a key the way the settings field does, and let Vue see it. */
async function typeKey(mod: AgentConfigModule, key: string) {
  mod.agentConfig.apiKey = key;
  await nextTick();
}

beforeEach(() => {
  vi.useFakeTimers();
  invoke.mockReset();
  localStorage.clear();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('saved API keys', () => {
  it('lists the providers that already have a saved key', async () => {
    const mod = await load({ saved: ['openai'] });
    expect(commands()).toEqual(['saved_api_keys_cmd']);
    expect([...mod.savedKeyProviders.value]).toEqual(['openai']);
    expect(mod.providerHasKey('openai')).toBe(true);
    expect(mod.providerHasKey('gemini')).toBe(false);
  });

  it('saves a typed key once typing stops, trimmed and under the provider it was typed for', async () => {
    const mod = await load();
    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(500);
    await typeKey(mod, '  sk-ab  ');
    await vi.advanceTimersByTimeAsync(799);
    expect(saves()).toEqual([]);

    await vi.advanceTimersByTimeAsync(1);
    await flush();
    expect(saves()).toEqual([{ provider: 'anthropic', key: 'sk-ab' }]);
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(true);
    expect(mod.keySaveError.value).toBe('');
  });

  it('never writes the key itself to localStorage', async () => {
    const mod = await load();
    await typeKey(mod, 'sk-secret');
    mod.agentConfig.mode = 'byok';
    await nextTick();
    const stored = localStorage.getItem('scout-ide:agent-cfg:v1') ?? '';
    expect(stored).toContain('"mode":"byok"');
    expect(stored).not.toContain('sk-secret');
  });

  it('does not save a key that was removed before typing stopped', async () => {
    const mod = await load();
    await typeKey(mod, 'sk-a');
    await mod.forgetSavedKey('anthropic');
    await vi.advanceTimersByTimeAsync(5000);
    await flush();
    expect(saves()).toEqual([]);
    expect(commands()).toContain('forget_api_key_cmd');
    expect(mod.agentConfig.apiKey).toBe('');
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(false);
  });

  it('lets a save already on its way finish first, so the removal is the last word', async () => {
    const mod = await load();
    const gate = deferred();
    invoke.mockImplementation(async (cmd: string) => (cmd === 'save_api_key_cmd' ? gate.promise : undefined));

    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(800);
    expect(saves()).toEqual([{ provider: 'anthropic', key: 'sk-a' }]);

    const forgetting = mod.forgetSavedKey('anthropic');
    await flush();
    // The removal waits for the save it would otherwise race.
    expect(commands()).not.toContain('forget_api_key_cmd');

    gate.resolve();
    await forgetting;
    expect(commands().filter((c) => c !== 'saved_api_keys_cmd')).toEqual(['save_api_key_cmd', 'forget_api_key_cmd']);
    // The save finished after Remove was pressed, so it must not mark the key saved again.
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(false);
    expect(mod.providerHasKey('anthropic')).toBe(false);
    expect(mod.agentConfig.apiKey).toBe('');
    expect(mod.keySaveError.value).toBe('');
  });

  it('shows no error for a save that fails after the key was removed', async () => {
    const mod = await load();
    const gate = deferred();
    invoke.mockImplementation(async (cmd: string) => (cmd === 'save_api_key_cmd' ? gate.promise : undefined));

    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(800);
    const forgetting = mod.forgetSavedKey('anthropic');
    gate.reject(new Error('Credential Manager is full'));
    await forgetting;
    expect(commands()).toContain('forget_api_key_cmd');
    expect(mod.keySaveError.value).toBe('');
  });

  it('says why a save failed', async () => {
    const mod = await load();
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'save_api_key_cmd') throw new Error('Credential Manager is full');
    });
    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(800);
    await flush();
    expect(mod.keySaveError.value).toBe('Could not save the key. Credential Manager is full');
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(false);
  });

  it('saves a later key normally after an earlier one was removed', async () => {
    const mod = await load();
    await typeKey(mod, 'sk-old');
    await vi.advanceTimersByTimeAsync(800);
    await mod.forgetSavedKey('anthropic');
    await typeKey(mod, 'sk-new');
    await vi.advanceTimersByTimeAsync(800);
    await flush();
    expect(saves()).toEqual([
      { provider: 'anthropic', key: 'sk-old' },
      { provider: 'anthropic', key: 'sk-new' },
    ]);
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(true);
  });

  it('saves nothing outside the desktop app', async () => {
    const mod = await load({ desktop: false });
    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(5000);
    expect(invoke).not.toHaveBeenCalled();
    // The key still works for this session.
    expect(mod.providerHasKey('anthropic')).toBe(true);
  });
});

describe('switching provider', () => {
  it('puts each provider\'s key and model away and brings them back', async () => {
    const mod = await load();
    await typeKey(mod, 'sk-ant');
    mod.selectByokProvider('openai');
    expect(mod.agentConfig.apiKey).toBe('');
    expect(mod.agentConfig.byokModel).toBe('gpt-6.2-sol');
    mod.agentConfig.byokModel = 'gpt-6-luna';
    // A key typed for one provider is never sent to another.
    expect(mod.providerHasKey('anthropic')).toBe(true);
    expect(mod.providerHasKey('openai')).toBe(false);

    mod.selectByokProvider('anthropic');
    expect(mod.agentConfig.apiKey).toBe('sk-ant');
    expect(mod.agentConfig.byokModel).toBe('claude-opus-5-5');
    mod.selectByokProvider('openai');
    expect(mod.agentConfig.byokModel).toBe('gpt-6-luna');
  });

  it('moves a default an earlier version saved to the current one', async () => {
    localStorage.setItem('scout-ide:agent-cfg:v1', JSON.stringify({ byokProvider: 'openai', byokModel: 'gpt-4.1' }));
    const mod = await load();
    expect(mod.agentConfig.byokModel).toBe('gpt-6.2-sol');
  });
});

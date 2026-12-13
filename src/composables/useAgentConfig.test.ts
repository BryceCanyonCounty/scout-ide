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
  if (desktop) (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = { invoke };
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

describe('session model selection', () => {
  const installed = { model_tier: 'Scout 1.0', running: false, model_present: true, llama_server_present: true };
  const custom = { ...installed, custom: true, model_tier: 'Scout Custom', model_alias: 'scout-1', model_path: 'C:/private/tiny.gguf', model_sha256: 'f'.repeat(64), model_bytes: 1024 };

  it('ignores a slow health check after a new selection and keeps the file out of preferences', async () => {
    const mod = await load();
    const wait = deferred();
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'get_slm_status_cmd') { await wait.promise; return installed; }
      if (cmd === 'plugin:dialog|open') return custom.model_path;
      if (cmd === 'select_local_model_cmd') return custom;
    });
    const pending = mod.refreshAgentHealth();
    mod.agentConfig.slmModel = 'scout-1-lite';
    expect(await mod.chooseLocalModel()).toBe(true);
    wait.resolve();
    await pending;
    expect(mod.activeModelId.value).toBe('scout-1');
    expect(mod.localModelName.value).toBe('Local GGUF · ffffffffff');
    expect(invoke).toHaveBeenCalledWith('select_local_model_cmd', { modelPath:custom.model_path });
    expect(JSON.stringify(localStorage)).not.toContain('private');
    expect(await mod.installLocalModel()).toBe(false);
    expect(commands()).not.toContain('slm_install_cmd');
  });

  it('shares one start between views and rejects another selection until stopped', async () => {
    const mod = await load();
    const wait = deferred();
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'start_slm_cmd') { await wait.promise; return {...custom, running:true}; }
      if (cmd === 'stop_slm_cmd') return custom;
      if (cmd === 'select_local_model_cmd') return installed;
    });
    const a = mod.startLocalModel();
    const b = mod.startLocalModel();
    expect(mod.localModelStarting.value).toBe(true);
    expect(await mod.chooseLocalModel(true)).toBe(false);
    wait.resolve();
    await Promise.all([a,b]);
    expect(commands().filter(c=>c==='start_slm_cmd')).toHaveLength(1);
    expect(mod.localModelStarting.value).toBe(false);
    expect(await mod.chooseLocalModel(true)).toBe(false);
    await mod.stopLocalModel();
    expect(await mod.chooseLocalModel(true)).toBe(true);
    expect(mod.localModelName.value).toBe('Scout 1.0');
  });

  it('leaves the current choice alone when the dialog is cancelled', async () => {
    const mod = await load();
    invoke.mockImplementation(async (cmd: string) => cmd === 'get_slm_status_cmd' ? custom : null);
    await mod.refreshAgentHealth();
    expect(await mod.chooseLocalModel()).toBe(false);
    expect(mod.slmStatus.value).toEqual(custom);
    expect(commands()).not.toContain('select_local_model_cmd');
  });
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

  it('saves the key just typed when the provider is switched before typing stopped', async () => {
    const mod = await load();
    await typeKey(mod, 'sk-ant');
    await vi.advanceTimersByTimeAsync(300);
    mod.selectByokProvider('openai');
    await nextTick();
    await flush();
    // Saved at once, under the provider it was typed for.
    expect(saves()).toEqual([{ provider: 'anthropic', key: 'sk-ant' }]);
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(true);
    expect(mod.savedKeyProviders.value.has('openai')).toBe(false);

    // Coming back brings the same key into the field; it is not saved a second time.
    mod.selectByokProvider('anthropic');
    await nextTick();
    await vi.advanceTimersByTimeAsync(5000);
    await flush();
    expect(saves()).toHaveLength(1);
  });

  it('names the provider when a key left behind could not be saved', async () => {
    const mod = await load();
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'save_api_key_cmd') throw new Error('Credential Manager is full');
    });
    await typeKey(mod, 'sk-ant');
    mod.selectByokProvider('openai');
    await nextTick();
    await flush();
    expect(mod.keySaveError.value).toBe('Could not save the Claude key. Credential Manager is full');
  });

  it('never shows a key as saved, even briefly, once Remove was pressed', async () => {
    const mod = await load();
    const save = deferred();
    const removal = deferred();
    invoke.mockImplementation(async (cmd: string) =>
      cmd === 'save_api_key_cmd' ? save.promise : cmd === 'forget_api_key_cmd' ? removal.promise : undefined
    );
    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(800);
    const forgetting = mod.forgetSavedKey('anthropic');
    // The field empties as soon as Remove is pressed.
    expect(mod.agentConfig.apiKey).toBe('');

    save.resolve();
    await flush();
    // The save has finished and the removal has not: the key must not show as saved in between.
    expect(commands()).toContain('forget_api_key_cmd');
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(false);
    expect(mod.keySaveError.value).toBe('');

    removal.resolve();
    expect(await forgetting).toBe(true);
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(false);
  });

  it('shows no save error, even briefly, once Remove was pressed', async () => {
    const mod = await load();
    const save = deferred();
    const removal = deferred();
    invoke.mockImplementation(async (cmd: string) =>
      cmd === 'save_api_key_cmd' ? save.promise : cmd === 'forget_api_key_cmd' ? removal.promise : undefined
    );
    await typeKey(mod, 'sk-a');
    await vi.advanceTimersByTimeAsync(800);
    const forgetting = mod.forgetSavedKey('anthropic');
    save.reject(new Error('Credential Manager is full'));
    await flush();
    expect(mod.keySaveError.value).toBe('');
    removal.resolve();
    await forgetting;
    expect(mod.keySaveError.value).toBe('');
  });

  it('does not let Remove for one provider undo a save for another', async () => {
    const mod = await load();
    const save = deferred();
    invoke.mockImplementation(async (cmd: string) => (cmd === 'save_api_key_cmd' ? save.promise : undefined));
    await typeKey(mod, 'sk-ant');
    mod.selectByokProvider('openai');
    await nextTick();
    const forgetting = mod.forgetSavedKey('openai');
    save.resolve();
    await forgetting;
    expect(commands().filter((c) => c !== 'saved_api_keys_cmd')).toEqual(['save_api_key_cmd', 'forget_api_key_cmd']);
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(true);
  });

  it('saves a key typed while a removal is on its way after the removal', async () => {
    const mod = await load({ saved: ['anthropic'] });
    const removal = deferred();
    invoke.mockImplementation(async (cmd: string) => (cmd === 'forget_api_key_cmd' ? removal.promise : undefined));
    const forgetting = mod.forgetSavedKey('anthropic');
    await typeKey(mod, 'sk-new');
    await vi.advanceTimersByTimeAsync(800);
    await flush();
    // Waiting its turn: sent now, the removal could land after it and delete the new key.
    expect(saves()).toEqual([]);

    removal.resolve();
    await forgetting;
    await flush();
    expect(commands().filter((c) => c !== 'saved_api_keys_cmd')).toEqual(['forget_api_key_cmd', 'save_api_key_cmd']);
    expect(mod.agentConfig.apiKey).toBe('sk-new');
    expect(mod.savedKeyProviders.value.has('anthropic')).toBe(true);
  });

  it('says why a key could not be removed and keeps showing it as saved', async () => {
    const mod = await load({ saved: ['anthropic'] });
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'forget_api_key_cmd') throw new Error('Access is denied');
      return cmd === 'saved_api_keys_cmd' ? ['anthropic'] : undefined;
    });
    expect(await mod.forgetSavedKey('anthropic')).toBe(false);
    expect(mod.keySaveError.value).toBe('Could not remove the key. Access is denied');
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

describe('saved settings', () => {
  const store = (value: unknown) => localStorage.setItem('scout-ide:agent-cfg:v1', JSON.stringify(value));

  it('goes back to defaults for values this version cannot use', async () => {
    store({ mode: 'turbo', byokProvider: 'mistral', byokModel: 'mistral-large', disabledSkills: 'all', byokModels: [], mcpUrl: 7 });
    const mod = await load();
    expect(mod.agentConfig).toMatchObject({
      mode: 'slm',
      byokProvider: 'anthropic',
      byokModel: 'claude-opus-5-5',
      disabledSkills: [],
      byokModels: {},
      mcpUrl: 'http://localhost:3001/mcp',
    });
    // Everything the settings page reads still works.
    expect(mod.cloudModelOptions.value.length).toBeGreaterThan(0);
    expect(mod.enabledSkillNames.value).toEqual([]);
    expect(mod.activeModelDisplayName.value).toBe('Scout 1.0');
  });

  it.each(['"text"', '[1, 2]', 'null', '{broken'])('ignores a saved value of %s', async (raw) => {
    localStorage.setItem('scout-ide:agent-cfg:v1', raw);
    const mod = await load();
    expect(mod.agentConfig.byokProvider).toBe('anthropic');
    expect(mod.agentConfig.mode).toBe('slm');
  });

  it('keeps good values', async () => {
    store({ mode: 'byok', byokProvider: 'gemini', byokModel: 'gemini-4-neon', disabledSkills: ['a'], thinkingMode: 'deep' });
    const mod = await load();
    expect(mod.agentConfig).toMatchObject({ mode: 'byok', byokProvider: 'gemini', byokModel: 'gemini-4-neon', disabledSkills: ['a'], thinkingMode: 'deep' });
    expect(mod.activeProviderId.value).toBe('gemini');
    expect(mod.activeModelId.value).toBe('gemini-4-neon');
  });
});

describe('cloud model list', () => {
  const models = (...ids: string[]) => ids.map((id) => ({ id, label: id, context: null }));
  const lists = () => invoke.mock.calls.filter(([cmd]) => cmd === 'list_cloud_models_cmd').map(([, args]) => args);

  /** Start in cloud mode on `provider`, with nothing loading. */
  async function cloud(provider: string, extra: Record<string, unknown> = {}) {
    localStorage.setItem('scout-ide:agent-cfg:v1', JSON.stringify({ mode: 'byok', byokProvider: provider, ...extra }));
    return load();
  }

  it('does not ask a provider that needs a key before there is one', async () => {
    const mod = await cloud('anthropic');
    await vi.advanceTimersByTimeAsync(700);
    expect(lists()).toEqual([]);
    expect(mod.cloudModels.status).toBe('idle');
    // Until the live list loads, the short built-in list is offered.
    expect(mod.cloudModelOptions.value.map((m) => m.id)).toContain('claude-opus-5-5');
  });

  it('asks once typing stops, and offers what the provider answers', async () => {
    const mod = await cloud('anthropic');
    invoke.mockImplementation(async (cmd: string) => (cmd === 'list_cloud_models_cmd' ? models('claude-opus-5-5', 'claude-new') : undefined));
    await typeKey(mod, 'sk-a');
    await typeKey(mod, 'sk-ab');
    await vi.advanceTimersByTimeAsync(699);
    expect(lists()).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    await flush();
    expect(lists()).toEqual([{ provider: 'anthropic', apiKey: 'sk-ab', baseUrl: null }]);
    expect(mod.cloudModels.status).toBe('ready');
    expect(mod.cloudModelOptions.value.map((m) => m.id)).toEqual(['claude-opus-5-5', 'claude-new']);
    expect(mod.cloudModelMissing.value).toBe(false);
    mod.agentConfig.byokModel = 'claude-retired';
    expect(mod.cloudModelMissing.value).toBe(true);
  });

  it('lists OpenRouter without a key, and a custom endpoint only once it has an address', async () => {
    const mod = await cloud('openrouter');
    await vi.advanceTimersByTimeAsync(700);
    expect(lists()).toEqual([{ provider: 'openrouter', apiKey: null, baseUrl: null }]);

    mod.selectByokProvider('custom');
    await nextTick();
    await vi.advanceTimersByTimeAsync(700);
    expect(lists()).toHaveLength(1);
    mod.agentConfig.customBaseUrl = ' https://llm.example/v1 ';
    await nextTick();
    await vi.advanceTimersByTimeAsync(700);
    expect(lists()[1]).toEqual({ provider: 'custom', apiKey: null, baseUrl: 'https://llm.example/v1' });
  });

  it('picks the suggested model when none is chosen, but never for a custom endpoint', async () => {
    const mod = await cloud('openai', { byokModel: '' });
    invoke.mockImplementation(async (cmd: string) => (cmd === 'list_cloud_models_cmd' ? models('gpt-x', 'gpt-6.2-sol') : undefined));
    mod.agentConfig.apiKey = 'sk-o';
    await mod.refreshCloudModels();
    expect(mod.agentConfig.byokModel).toBe('gpt-6.2-sol');

    mod.selectByokProvider('custom');
    mod.agentConfig.customBaseUrl = 'https://llm.example/v1';
    await mod.refreshCloudModels();
    expect(mod.agentConfig.byokModel).toBe('');
  });

  it('drops an answer that arrives after the provider was switched', async () => {
    const mod = await cloud('anthropic', { byokModel: '' });
    const slow = deferred();
    invoke.mockImplementation(async (cmd: string, args: { provider: string }) => {
      if (cmd !== 'list_cloud_models_cmd') return undefined;
      if (args.provider === 'anthropic') {
        await slow.promise;
        return models('claude-opus-5-5');
      }
      return models('gpt-6.2-sol');
    });
    mod.agentConfig.apiKey = 'sk-a';
    const first = mod.refreshCloudModels();
    mod.selectByokProvider('openai');
    slow.resolve();
    await first;
    // The old provider's list and model must not land on the new provider.
    expect(mod.cloudModels.items).toEqual([]);
    expect(mod.agentConfig.byokModel).toBe('gpt-6.2-sol');
    expect(mod.agentConfig.byokProvider).toBe('openai');
  });

  it('keeps only the newest answer when two requests overlap', async () => {
    const mod = await cloud('anthropic');
    const first = deferred();
    let call = 0;
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd !== 'list_cloud_models_cmd') return undefined;
      if (++call === 1) {
        await first.promise;
        return models('old');
      }
      return models('new');
    });
    mod.agentConfig.apiKey = 'sk-a';
    const a = mod.refreshCloudModels();
    await mod.refreshCloudModels();
    first.resolve();
    await a;
    expect(mod.cloudModels.items.map((m) => m.id)).toEqual(['new']);
    expect(mod.cloudModels.status).toBe('ready');
  });

  it('says why the list could not be loaded', async () => {
    const mod = await cloud('anthropic');
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'list_cloud_models_cmd') throw new Error('Error: That key was not accepted');
    });
    mod.agentConfig.apiKey = 'sk-bad';
    await mod.refreshCloudModels();
    expect(mod.cloudModels).toMatchObject({ status: 'error', error: 'That key was not accepted', items: [] });
  });

  it('stops waiting when the built-in model is chosen instead', async () => {
    const mod = await cloud('openrouter');
    mod.agentConfig.mode = 'slm';
    await nextTick();
    await vi.advanceTimersByTimeAsync(5000);
    expect(lists()).toEqual([]);
    expect(mod.cloudModels.status).not.toBe('loading');
  });
});

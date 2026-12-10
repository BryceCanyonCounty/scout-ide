// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest';
import {
  DesktopOnlyError,
  backend,
  formatSnippet,
  friendlyError,
  gitRemoteState,
  isRemoteMarkedMine,
  markRemoteMine,
  type GitSetupInfo,
  type RedLookupEntry,
} from './useBackend';

const entry = (extra: Partial<RedLookupEntry>): RedLookupEntry => ({ id: 1, kind: 'native', name: 'X', hash_hex: '0x1', ...extra });

beforeEach(() => {
  localStorage.clear();
  delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
});

describe('friendlyError', () => {
  it('never shows a raw technical error', () => {
    expect(friendlyError(new DesktopOnlyError('save_file'))).toBe('This action needs the Scout IDE desktop app (save_file).');
    expect(friendlyError(new TypeError("Cannot read properties of undefined (reading 'invoke')"))).toBe('This action needs the Scout IDE desktop app.');
    expect(friendlyError('Error: disk is full')).toBe('disk is full');
    expect(friendlyError(new Error('disk is full'))).toBe('disk is full');
  });

  it('is what a desktop-only action fails with outside the desktop app', async () => {
    await expect(backend.saveApiKey('anthropic', 'sk-a')).rejects.toBeInstanceOf(DesktopOnlyError);
  });
});

describe('formatSnippet', () => {
  const native = entry({
    name: 'UI_PROMPT_SET_TEXT',
    camel_name: 'UiPromptSetText',
    hash_hex: '0x5DD02A8318420DD7',
    params_json: JSON.stringify([
      { name: 'prompt', type: 'Prompt' },
      { name: 'text', type: 'char*' },
    ]),
  });

  it('writes a native call in each language', () => {
    expect(formatSnippet(native, 'lua', 'pascal')).toBe('UiPromptSetText(prompt, text)');
    expect(formatSnippet(native, 'lua', 'screaming')).toBe('UI_PROMPT_SET_TEXT(prompt, text)');
    expect(formatSnippet(native, 'invoke', 'pascal')).toBe('Citizen.InvokeNative(0x5DD02A8318420DD7, prompt, text)');
    expect(formatSnippet(native, 'js', 'pascal')).toBe('UiPromptSetText(prompt, text);');
    expect(formatSnippet(native, 'cs', 'pascal')).toBe('Function.Call((Hash)0x5DD02A8318420DD7, prompt, text);');
  });

  it('writes a native with no parameters, or with parameters it cannot read, without them', () => {
    expect(formatSnippet(entry({ name: 'PLAYER_PED_ID', hash_hex: '0x2' }), 'invoke', 'pascal')).toBe('Citizen.InvokeNative(0x2)');
    expect(formatSnippet(entry({ name: 'A', params_json: '{broken' }), 'lua', 'pascal')).toBe('A()');
    expect(formatSnippet(entry({ name: 'A', params_json: '{"name":"x"}' }), 'lua', 'pascal')).toBe('A()');
    expect(formatSnippet(entry({ name: 'A', params_json: 'null' }), 'cs', 'pascal')).toBe('Function.Call((Hash)0x1);');
  });

  it('writes controls, blips and models', () => {
    const control = entry({ kind: 'control', name: 'INPUT_ENTER', hash_hex: '0xCEFD9220', key_hint: 'E' });
    expect(formatSnippet(control, 'lua', 'pascal')).toBe('0xCEFD9220 -- INPUT_ENTER [E]');
    expect(formatSnippet({ ...control, key_hint: null }, 'js', 'pascal')).toBe('const INPUT_ENTER = 0xCEFD9220; // [?]');
    expect(formatSnippet(entry({ kind: 'blip', name: 'blip_saloon' }), 'lua', 'pascal')).toContain('SetBlipSprite(blip, `blip_saloon`, true)');
    expect(formatSnippet(entry({ kind: 'ped', name: 'a_c_horse' }), 'lua', 'pascal')).toContain('local ped = CreatePed(model, coords.x');
    expect(formatSnippet(entry({ kind: 'vehicle', name: 'wagon02x' }), 'js', 'pascal')).toBe('const model = GetHashKey("wagon02x");');
    expect(formatSnippet(entry({ kind: 'object', name: 'p_chair05x' }), 'lua', 'pascal')).toBe(
      'local obj = CreateObject(`p_chair05x`, coords.x, coords.y, coords.z, true, true, false)'
    );
  });
});

describe('gitRemoteState', () => {
  const info = (extra: Partial<GitSetupInfo>) =>
    ({ remote_url: 'https://github.com/me/shop.git', remote_usable: true, remote_owner: 'me', remote_repo: 'shop', remote_host: 'github.com', remote_looks_foreign: false, ...extra }) as GitSetupInfo;

  it('is connected to a usable repository of the user\'s own', () => {
    expect(gitRemoteState(info({}), 'C:/shop')).toMatchObject({ connected: true, foreign: false, unusable: false, shortName: 'me/shop' });
    expect(gitRemoteState(null, null)).toMatchObject({ connected: false, foreign: false, unusable: false, shortName: '' });
  });

  it('warns about someone else\'s repository until the user says it is theirs', () => {
    const theirs = info({ remote_looks_foreign: true, remote_owner: 'vorp', remote_repo: 'core', remote_url: 'https://github.com/vorp/core.git' });
    expect(gitRemoteState(theirs, 'C:/core')).toMatchObject({ connected: false, foreign: true, foreignName: 'vorp/core' });
    expect(isRemoteMarkedMine('C:/core', theirs.remote_url)).toBe(false);
    markRemoteMine('C:/core', theirs.remote_url);
    expect(gitRemoteState(theirs, 'C:/core')).toMatchObject({ connected: true, foreign: false });
    // Only that folder, and only that address.
    expect(gitRemoteState(theirs, 'C:/other').foreign).toBe(true);
    expect(gitRemoteState({ ...theirs, remote_url: 'https://github.com/vorp/other.git' }, 'C:/core').foreign).toBe(true);
  });

  it('says an address with no owner or repository cannot be used', () => {
    const broken = info({ remote_usable: false, remote_owner: '', remote_repo: '', remote_looks_foreign: true });
    expect(gitRemoteState(broken, 'C:/shop')).toMatchObject({ connected: false, unusable: true, foreignName: "someone else's repository on github.com" });
  });
});

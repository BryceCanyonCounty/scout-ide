import { test, expect } from '@playwright/test';

// Exercise the real UI against a deterministic IPC boundary. No host files, keys or server needed.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    const root = 'C:/fixture';
    const path = root + '/sample.lua';
    const file = { name: 'sample.lua', path, is_dir: false, rel_path: 'sample.lua', context: 'client' };
    const data = { content: 'local item = 1\nprint("separator")\nprint(item)\n', writes: 0 };
    const callbacks = new Map<number, (event: unknown) => void>();
    Object.assign(window, {
      fixture: data,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: (cb: (event: unknown) => void) => {
          callbacks.set(callbacks.size + 1, cb);
          return callbacks.size;
        },
        unregisterCallback: () => {},
        invoke: async (
          cmd: string,
          args: { edits?: { expected: string; content: string }[]; snapshot?: string; rename?: string; root?: string; path?: string; text?: string } = {}
        ) => {
          switch (cmd) {
            case 'lua_semantic_tokens':
              if (args.root !== root || args.path !== path) return null;
              return {
                legend: { tokenTypes: ['variable', 'function'], tokenModifiers: [] },
                data: [2, 6, 4, args.text?.includes('function()') ? 1 : 0, 0],
              };
            case 'launch_folder_cmd':
              return root;
            case 'list_directory':
            case 'list_workspace_files_cmd':
              return [file];
            case 'scan_workspace':
              return {
                root_path: root,
                workspace_kind: 'folder',
                resources: [],
                events: [],
                frameworks: [],
                diagnostics: [],
                total_files: 1,
              };
            case 'read_optional_file':
            case 'read_file':
              return data.content;
            case 'get_redlookup_stats':
              return { total: 12, natives: 12 };
            case 'inspect_lua_file':
              return { diagnostics: [], symbols: [], context: 'client' };
            case 'get_hmr_status':
              return { companion_connected: false, fxserver_running: false };
            case 'check_ai_providers_cmd':
              return {};
            case 'verify_proposal':
              return {
                passed: true,
                errors: 0,
                warnings: 0,
                unverified_hashes: 0,
                not_natives: 0,
                diagnostics: [],
              };
            case 'simulate_lua_cmd':
              return {
                ok: true,
                frames: [
                  { line: 1, locals: [] },
                  { line: 3, locals: [['item', '1']] },
                ],
              };
            case 'save_recovery':
              sessionStorage.setItem('recovery', args.snapshot!);
              return;
            case 'load_recovery':
              return sessionStorage.getItem('recovery');
            case 'lua_symbols':
              return [
                [0, 6],
                [2, 6],
              ].map(([line, character]) => ({
                path,
                range: { start: { line, character }, end: { line, character: character + 4 } },
                text: args.rename,
              }));
            case 'commit_files':
              if (args.edits![0].expected !== data.content) throw Error('stale');
              data.content = args.edits![0].content;
              data.writes++;
              return [{ path, tool: 'review', id: 'cp1' }];
            default:
              return cmd.startsWith('list_') ||
                [
                  'get_hmr_logs',
                  'saved_api_keys_cmd',
                  'discover_local_redm_workspaces',
                  'search_redlookup',
                ].includes(cmd)
                ? []
                : null;
          }
        },
      },
    });
  });
  await page.goto('/');
  await page.getByText('sample.lua', { exact: true }).first().click({ timeout: 8000 });
  await expect(page.locator('.cm-content').first()).toContainText('local item');
});
test('semantic highlighting recolors references after an unsaved edit', async ({ page }) => {
  const editor = page.locator('.cm-content').first();
  await expect(editor.locator('[data-lua-token="variable"]')).toHaveText('item');
  await editor.focus();
  await page.keyboard.press('Control+a');
  await page.keyboard.insertText('local item = function() end\nprint("separator")\nprint(item)');
  const ref = editor.locator('[data-lua-token="function"]');
  await expect(ref).toHaveText('item');
  await expect(ref).toHaveCSS('color', 'rgb(220, 220, 170)');
});
test('cancel close keeps the draft and save on close writes once', async ({ page }) => {
  const editor = page.locator('.cm-content').first();
  await editor.focus();
  await page.keyboard.press('Control+Home');
  await page.keyboard.type('--draft ');
  async function closeFolder() {
    await page.locator('.ws-switch').click();
    await page.getByText('Close Folder', { exact: true }).click();
    await expect(page.getByText('Save changes to sample.lua?')).toBeVisible();
  }
  await closeFolder();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(editor).toContainText('--draft');
  await closeFolder();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Save', exact: true }).click();
  await expect
    .poll(() => page.evaluate(() => (window as Window & { fixture: { writes: number } }).fixture.writes))
    .toBe(1);
  await expect(page.getByRole('tab', { name: /sample\.lua/ })).toHaveCount(0);
});
test('Lua rename supports excluding a hunk, checks first, then writes once', async ({ page }) => {
  const editor = page.locator('.cm-content').first();
  await editor.focus();
  await page.keyboard.press('Control+Home');
  for (let i = 0; i < 8; i++) await page.keyboard.press('ArrowRight');
  await page.getByRole('tab', { name: 'Tools' }).click();
  await page.getByLabel('New Lua name').fill('cost');
  await page.getByRole('button', { name: 'Review rename' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('checkbox').last().uncheck();
  await dialog.getByText('Check selected Lua').click();
  await expect(dialog.getByText(/Lua file checks passed/)).toBeVisible();
  expect(await page.evaluate(() => (window as Window & { fixture: { writes: number } }).fixture.writes)).toBe(
    0
  );
  await dialog.getByText(/Apply to/).click();
  await expect(editor).toContainText('local cost = 1');
  await expect(editor).toContainText('print(item)');
  expect(await page.evaluate(() => (window as Window & { fixture: { writes: number } }).fixture.writes)).toBe(
    1
  );
});
test('restore after an interrupted session recovers the dirty document without writing', async ({ page }) => {
  const editor = page.locator('.cm-content').first();
  await editor.focus();
  await page.keyboard.press('Control+Home');
  await page.keyboard.type('--recover me ');
  await expect.poll(() => page.evaluate(() => sessionStorage.getItem('recovery'))).toContain('recover me');
  await page.reload();
  await page.getByRole('button', { name: 'Recover', exact: true }).click();
  await expect(editor).toContainText('recover me');
  expect(await page.evaluate(() => (window as Window & { fixture: { writes: number } }).fixture.writes)).toBe(
    0
  );
});

test('a new scratch file cannot reuse a recovered tab ID', async ({ page }) => {
  async function openScratch() {
    await page.keyboard.press('Control+Shift+p');
    const input = page.getByPlaceholder('Type a command…');
    await input.fill('New Scratch File');
    await input.press('Enter');
  }
  await openScratch();
  await expect
    .poll(() => page.evaluate(() => sessionStorage.getItem('recovery')))
    .toContain('untitled-1.lua');
  await page.reload();
  await page.getByRole('button', { name: 'Recover', exact: true }).click();
  await expect(page.getByRole('tab', { name: /untitled-1\.lua/ })).toBeVisible();
  await openScratch();
  await expect(page.getByRole('tab', { name: /untitled-2\.lua/ })).toBeVisible();
  await expect(page.getByRole('tab', { name: /untitled-1\.lua/ })).toHaveCount(1);
});

test('breakpoints follow Lua edits, survive draft recovery and stay separate from live controls', async ({
  page,
}) => {
  const editor = page.locator('.cm-content').first();
  await editor.focus();
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('F9');
  const marker = page.locator('.cm-lineNumbers .cm-gutterElement').filter({ hasText: '●' });
  await expect(marker).toHaveText('● 2');
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Enter');
  await expect(marker).toHaveText('● 3');
  await expect
    .poll(() =>
      page.evaluate(
        () =>
          JSON.parse(sessionStorage.getItem('recovery') ?? '{}').tabs?.find(
            (t: { name: string }) => t.name === 'sample.lua'
          )?.breakpoints
      )
    )
    .toEqual([3]);
  await page.reload();
  await page.getByRole('button', { name: 'Recover', exact: true }).click();
  await expect(marker).toHaveText('● 3');
  await page.getByRole('tab', { name: 'Tools', exact: true }).click();
  await page.getByRole('button', { name: 'Debug', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Record Lua run' })).toBeVisible();
  await page.getByRole('button', { name: 'Live Debug', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Record Lua run' })).not.toBeVisible();
  await expect(page.getByRole('region', { name: 'Live Lua debugger' })).toBeVisible();
  await page.getByRole('button', { name: 'Plugins', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Plugin manager' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Live Lua debugger' })).not.toBeVisible();
});

test('debugger jumps to recorded frames and shows locals', async ({ page }) => {
  await page.locator('.cm-content').first().focus();
  await page.keyboard.press('F9');
  await page.getByRole('button', { name: 'Record Lua run' }).click();
  await page.getByRole('button', { name: 'Step', exact: true }).click();
  const playback = page.getByRole('region', { name: 'Recorded Lua debugger' });
  await expect(playback.locator('code')).toHaveText('item = 1');
});

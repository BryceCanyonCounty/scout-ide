// Windows opt-in desktop integration. Separate WebView2 profile, real Tauri IPC,
// loopback-only fixture and nothing installed in the developer's normal workspace.
import { chromium, expect } from '@playwright/test';
import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import {
  closeSync,
  lstatSync,
  openSync,
  readSync,
  mkdtempSync,
  mkdirSync,
  cpSync,
  existsSync,
  readFileSync,
  writeFileSync,
  readdirSync,
  rmSync,
  realpathSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve, dirname, basename } from 'node:path';
import assert from 'node:assert/strict';
import { setTimeout as delay } from 'node:timers/promises';
import { createServer } from 'node:net';
import { randomBytes } from 'node:crypto';

import {withDatabase} from './disposable-database.mjs'
import {prepareMarket,runMarket} from './live-market.mjs'
const creator = process.argv.includes('--creator');
const market=process.argv.includes('--market')
const reconnect=process.argv.includes('--reconnect')
const game = process.argv.includes('--game');
if(reconnect&&(!game||!market))throw Error('Use --reconnect with --game --market for the supervised client exit.')
let fixture
const model = process.argv.includes('--model');
const cpuGuard = process.argv.includes('--cpu-guard');
if (cpuGuard && !(game && model)) throw Error('Use --cpu-guard with --game --model.');
const release = JSON.parse(readFileSync('src-tauri/local-model.json','utf8'));
const gguf = process.env.SCOUT_TEST_GGUF || join(process.env.LOCALAPPDATA || '', 'scout-ide/models/studio-v5', release.model.name);
const server = market || game || process.argv.includes('--server');
if (creator && (server || model || process.argv.includes('--reference'))) throw Error('Run --creator separately, with no services.');
const bin = resolve('src-tauri/target/debug/scout-ide.exe');
const local = process.env.SCOUT_E2E_SERVER;
if (process.platform !== 'win32' || !existsSync(bin))
  throw Error('Build the Windows debug executable with --features custom-protocol first.');
if (server && !local)
  throw Error('Set SCOUT_E2E_SERVER to the test installation with cfx and server-data folders.');
function running() {
  return execFileSync('tasklist.exe', ['/NH', '/FO', 'CSV'], {
    encoding: 'utf8',
    windowsHide: true,
  }).toLowerCase();
}
const processes = running();
if (
  processes.includes('"scout-ide.exe"') ||
  (model && processes.includes('"llama-server.exe"')) ||
  (game && /"(redm[^"]*|rdr2)\.exe"/.test(processes))
)
  throw Error(
    'This test needs its own desktop, server, game and model processes. Leave existing sessions alone.'
  );
if (server) for(const port of [31179,47321]) {
  const portCheck = createServer();
  await new Promise((ok, fail) =>
    portCheck.once('error', () => fail(Error('Test port '+port+' is busy. Leave its owner running and retry later.'))).listen(port, '127.0.0.1', () => portCheck.close(ok))
  );
}
const out = resolve(
  'output/playwright/desktop',
  creator ? 'creator' : market ? (game?'market-game':'market-server') : game ? 'game' : server ? 'server' : model ? 'model' : 'plugins'
);
mkdirSync(out, { recursive: true });
const home = mkdtempSync(join(tmpdir(), 'scout-e2e-'));
const userData = join(home, 'webview');
const root = join(home, 'server-data');
const resource = join(root, 'resources/scout-live-test');
const cfg = join(root, 'server.cfg');
const tag = randomBytes(5).toString('hex');
const read = (path) => readFileSync(path, 'utf8');
const copyResource = (src, dst) =>
  cpSync(src, dst, { recursive: true, filter: (path) => !lstatSync(path).isSymbolicLink() });
let app, browser, page;
const frontendErrors = [];
const evidence = { run: tag, started: new Date().toISOString(), checks: [] };
function passed(message) {
  console.log('PASS', message);
  evidence.checks.push(message);
  writeFileSync(join(out, 'evidence.json'), JSON.stringify(evidence, null, 2));
}
async function until(label, check, timeout = 12000, interval = 180) {
  const end = Date.now() + timeout;
  do {
    const value = await check();
    if (value) return value;
    if (app && app.exitCode !== null) throw Error('Scout exited while waiting for ' + label);
    await delay(interval);
  } while (Date.now() < end);
  throw Error('Timed out waiting for ' + label);
}

function script(side) {
  return `local function subtotal(price)
    local tax = 2
    local result = price + tax
    return result
end

CreateThread(function()
    Wait(1400)
    local item = 'bread'
    local quantity = 3
    local sum = subtotal(quantity * 4)
    print('[scout-${tag}-${side}] cost='..sum..' item='..item)
    for i=1,30 do
        Wait(500)
    end
end)
`;
}
function setup() {
  if (creator) {
    mkdirSync(join(root, 'resources', '[local]'), { recursive:true });
    writeFileSync(cfg, '# Offline practice only.\n');
    return;
  }
  if (model) {
    assert(existsSync(gguf) && lstatSync(gguf).isFile() && lstatSync(gguf).size === release.model.size,
      'Set SCOUT_TEST_GGUF to the pinned Studio v5 GGUF. The normal profile is never modified.');
    if (process.env.SCOUT_TEST_RUNTIME) {
      cpSync(process.env.SCOUT_TEST_RUNTIME, join(home, 'profile/bin', release.runtime.name.split('-bin-')[0]),
        { recursive: true, errorOnExist: true, force: false });
    }
    const staged = join(home, 'profile/models', release.model.name);
    mkdirSync(dirname(staged), { recursive: true });
    cpSync(gguf, staged, { force: false, errorOnExist: true });
  }
  mkdirSync(resource, { recursive: true });
  writeFileSync(
    join(resource, 'fxmanifest.lua'),
    `fx_version 'cerulean'
game 'rdr3'
rdr3_warning 'I acknowledge that this is a prerelease build of RedM, and I am aware my resources *will* become incompatible once RedM ships.'
server_script 'server.lua'
client_script 'client.lua'
`
  );
  writeFileSync(
    join(resource, 'notes.lua'),
    '-- TODO document the shop\nlocal quantity = 3\nprint(quantity)\n'
  );
  for (const side of ['server', 'client']) writeFileSync(join(resource, side + '.lua'), script(side));
  let settings =
    'endpoint_add_tcp "127.0.0.1:31179"\nendpoint_add_udp "127.0.0.1:31179"\nsv_master1 ""\nsv_endpointprivacy true\nsv_maxclients 2\nsv_hostname "Scout local desktop test"\nsets sv_projectName "Scout desktop test"\nsets sv_projectDesc "Private local checks"\nset gamename rdr3\nsv_enforceGameBuild 1491\nset onesync on\n';
  if (server) {
    copyResource(join(local, 'cfx'), join(home, 'cfx'));
    for (const folder of [
      '[managers]/mapmanager',
      '[managers]/spawnmanager',
      '[gamemodes]/[maps]/redm-map-one',
      '[gamemodes]/basic-gamemode',
    ]) {
      const name = basename(folder);
      copyResource(join(local, 'server-data', 'resources', folder), join(root, 'resources', name));
      settings += 'ensure ' + name + '\n';
    }
  }
  writeFileSync(cfg, settings);
}
async function launch() {
  app = spawn(bin, [root], {
    stdio: 'ignore',
    windowsHide: true,
    env: {
      ...process.env,
      SCOUT_TEST_HOME: home,
      WEBVIEW2_USER_DATA_FOLDER: userData,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
        '--remote-debugging-port=0 --remote-debugging-address=127.0.0.1 --disable-background-timer-throttling --disable-renderer-backgrounding',
    },
  });
  const port = await until(
    'isolated WebView2 session',
    () => {
      for (const dir of [userData, join(userData, 'EBWebView')]) {
        const path = join(dir, 'DevToolsActivePort');
        if (existsSync(path)) return Number(read(path).split(/\r?\n/)[0]);
      }
    },
    30000
  );
  assert(existsSync(join(home, 'profile', 'memory.db')), 'Missing isolated Scout profile');
  browser = await chromium.connectOverCDP('http://127.0.0.1:' + port, { timeout: 12000 });
  page = await until('Scout page', () =>
    browser
      .contexts()
      .flatMap((c) => c.pages())
      .find((p) => p.url().includes('tauri.localhost'))
  );
  page.setDefaultTimeout(12000);
  page.on('pageerror', (e) => frontendErrors.push(e.name));
  await page.locator('.ws-switch').waitFor({ timeout: 20000 });
  await page.getByRole('tab', { name: 'Tools', exact: true }).waitFor();
  passed('Packaged Scout opened a disposable workspace in WebView2.');
}
const button = (name, scope = page) => scope.getByRole('button', { name, exact: typeof name === 'string' });
const openTab = (name) =>
  page
    .getByRole('tab', { name: new RegExp('^' + name) })
    .first()
    .click();
const label = (name) => page.getByLabel(name, { exact: true });
const editor = () => page.locator('.cm-content').first();
async function firstSale() {
  const folder = join(root, 'resources', '[local]', 'river-bakery');
  const snapshot = join(folder, '.scout', 'studio.json');
  const service = (command, args) => page.evaluate(
    ([name, params]) => globalThis.__TAURI_INTERNALS__.invoke(name, params), [command, args]);
  assert.equal((await service('get_redlookup_stats', {})).total, 0);
  assert(!existsSync(join(home, 'profile/models', release.model.name)));
  await palette('New Resource');
  const wizard = page.getByRole('dialog');
  await wizard.getByLabel('Resource name').fill('river-bakery');
  await button(/^Shop\b/, wizard).click();
  await button('Design in Studio', wizard).click();
  const guide = page.getByRole('region', { name:'First sale' });
  const exact = button('Try a purchase', guide);
  const low = button('Try $1 short', guide);
  const price = page.getByLabel('Total price ($)');
  await expect(page.getByRole('combobox', { name:'Player accounts' })).toHaveValue('standalone');
  await expect(price).toHaveValue('5');
  const menu = page.frameLocator('iframe[title="Generated player menu"]');
  await expect(menu.getByRole('button', {name:/Buy Bread/})).toBeVisible();
  await expect(guide).toContainText('separate from your server economy');
  const check = async (amount) => {
    await exact.focus();
    await page.keyboard.press('Enter');
    await expect(guide).toContainText('Wallet $' + amount + ' → $0');
    await expect(guide).toContainText('Bread in bag 0 → 1');
    await expect(exact).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(low).toBeFocused();
    await page.keyboard.press('Space');
    await expect(guide).toContainText('Wallet $' + (amount-1) + ' → $' + (amount-1));
    await expect(guide).toContainText('Bread in bag 0 → 0');
    await expect(button('Review and save', guide)).toBeVisible();
  };
  await check(5);
  // Give the recovery debounce time to persist the draft before saving it.
  await delay(1000);
  await price.fill('6');
  await expect(guide).toContainText('Your shop changed');
  await expect(guide).not.toContainText('Passed');
  await check(6);
  passed('Keyboard-only test of both bakery buyers in generated Lua. Checked wallet, bag and stale results at $5 and $6.');
  await screenshot('buyers');
  const review = page.locator('dialog[aria-labelledby=review-title]');
  await button('Review and save', guide).click();
  await expect(review).toContainText('config.lua');
  await button('Back to Studio', review).click();
  assert(!existsSync(folder));
  await button('Review and save', guide).click();
  await button(/^Save \d+ files$/, review).click();
  await until('saved Studio project', () => existsSync(snapshot));
  const saved = read(snapshot);
  assert.equal(read(cfg),'# Offline practice only.\n');
  assert(!saved.includes(home));
  const audit = await service('audit_release_cmd', { targetDir:folder });
  assert.equal(audit.resource_name, 'river-bakery');
  assert.equal(audit.included.length,5);
  assert(!audit.included.some(f => f.includes('.scout')));
  const packaged = await service('package_resource_zip_cmd', {
    targetDir:folder, expectedDigest:audit.digest, outZipPath:join(home, 'River Café.zip')
  });
  assert.equal(packaged.digest,audit.digest);
  assert.equal(packaged.files_included,5);
  assert(existsSync(packaged.zip_path));
  passed('Cancelled a write, reviewed and saved to a fresh folder. Checked and zipped five files, excluding private design data.');
  await page.reload();
  await page.locator('.ws-switch').waitFor();
  if (!(await guide.isVisible())) {
    await button(/Change a script.*river-bakery/i).click();
  }
  await expect(price).toHaveValue('6');
  await expect(guide).toContainText('Bread');
  assert.equal(read(snapshot), saved);
  passed('Reopened the bakery with the edited price intact. No server, plugin, AI model or reference download required.');
}

async function referenceDownload() {
  const stats = () => page.evaluate(() => globalThis.__TAURI_INTERNALS__.invoke('get_redlookup_stats'));
  assert.equal((await stats()).total, 0, 'Expected a new profile without preloaded reference data');
  await page.keyboard.press('Control+k');
  const dialog = page.getByRole('dialog', {name:'Search RedLookup'});
  const field = dialog.getByRole('combobox');
  await field.fill('0x4EDE34FBADD967A6');
  await button('Download reference', dialog).click();
  await expect(dialog.getByRole('option').first()).toContainText(/wait/i, { timeout: 120000 });
  await expect(field).toBeFocused();
  const cached = await stats();
  assert.equal(cached.origin, 'api-v1');
  assert(cached.natives > 7000 && cached.controls > 600);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  passed('Downloaded RedLookup on demand, found WAIT by hash, cached ' + cached.total + ' entries.');
}
async function palette(text, isFile = false) {
  await page.keyboard.press(isFile ? 'Control+p' : 'Control+Shift+p');
  const input = page.getByPlaceholder(isFile ? 'Type a file name…' : 'Type a command…');
  await input.fill(text);
  await page.locator('.cp-options [role=option]').first().click();
  await input.waitFor({ state: 'hidden' });
}
async function file(name) {
  await palette('scout-live-test ' + name, true);
  const tab=new RegExp('(?:^|[^\\w.-])'+name.replaceAll('.','\\.')+'(?:$|[^\\w.-])')
  await expect(page.getByRole('tab', { name: tab }).first()).toHaveAttribute(
    'aria-selected',
    'true'
  );
  await editor().waitFor();
}
async function screenshot(name) {
  await page.screenshot({ path: join(out, name + '.png') });
}
async function plugins() {
  await file('notes.lua');
  await palette('Show Plugins');
  const manifest = JSON.parse(read('packages/plugins/resource-notes/plugin.json'));
  const main = read('packages/plugins/resource-notes/main.lua');
  const raw = Buffer.from(JSON.stringify({ manifest, main }));
  await label('Choose Scout plugin').setInputFiles({
    name: 'example.scout-plugin',
    mimeType: 'application/json',
    buffer: raw,
  });
  await button('Install disabled').click();
  await button('Enable for this folder').click();
  await button('Enable plugin').click();
  await page.getByText('Ready for this workspace.', { exact: true }).waitFor();
  await openTab('Problems');
  await page.getByText('Unfinished TODO', { exact: false }).first().waitFor();
  await openTab('Tools');
  await page.locator('.plugins .settings summary').click();
  await label('Show TODOs as warnings').uncheck();
  await button('Save settings').click();
  await expect(label('Show TODOs as warnings')).not.toBeChecked();
  await openTab('Problems');
  await expect(
    page.locator('.diag-row').filter({ hasText: 'Unfinished TODO' }).locator('.diag-sev')
  ).toHaveClass(/sev-info/);
  await openTab('Tools');
  await button('Find resource TODOs').click();
  await expect(page.locator('.plugins article')).toContainText('notes.lua');
  await screenshot('plugins');
  const note = join(resource, 'notes.lua');
  const original = read(note);
  await palette('Add a Lua file note');
  await label('Note to add at the top of the active Lua file').fill('Reviewed note');
  await button('Add a Lua file note').click();
  await button('Discard proposal').click();
  assert.equal(read(note), original);
  await button('Add a Lua file note').click();
  await button('Check selected Lua').click();
  await expect(page.getByRole('dialog')).toContainText('Lua file checks passed', { timeout: 18000 });
  await button(/Apply to 1 file/).click();
  await expect(editor()).toContainText('-- Reviewed note');
  assert.equal(read(note), '-- Reviewed note\n' + original);
  await openTab('Problems');
  await expect(page.locator('.diag-row').filter({ hasText: 'Unfinished TODO' })).toContainText('Ln 2');
  await openTab('Tools');
  await button('Disable').click();
  await button('Enable for this folder').click();
  await button('Enable plugin').click();
  await page.getByText('Ready for this workspace.', { exact: true }).waitFor();
  passed(
    'Real plugin process, workspace approval, activation, diagnostics, command palette, scope, discard and review/apply.'
  );
}
async function upgradePlugins() {
  await palette('Show Plugins');
  const manifest = JSON.parse(read('packages/plugins/resource-notes/plugin.json'));
  const main = read('packages/plugins/resource-notes/main.lua');
  const send = async (m) =>
    label('Choose Scout plugin').setInputFiles({
      name: 'update.scout-plugin',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify({ manifest: m, main })),
    });
  await send({ ...manifest, permissions: ['unknown.permission'] });
  await expect(page.locator('.plugins [role=alert]').first()).toContainText(
    'Unknown or repeated plugin permission'
  );
  await expect(button('Disable')).toBeVisible();
  await send({ ...manifest, version: '1.1.0' });
  await button('Update and reset permissions').click();
  await expect(button('Enable for this folder')).toBeVisible();
  await expect(button('Show last live breakpoint')).not.toBeVisible();
  await button('Roll back to 1.0.0').click();
  await button('Roll back', page.getByRole('alertdialog')).click();
  await expect(page.locator('.plugins .list')).toContainText('Disabled · 1.0.0');
  await button('Enable for this folder').click();
  await button('Enable plugin').click();
  await button('Show last live breakpoint').click();
  await expect(page.locator('.plugins article')).toContainText('No breakpoint recorded');
  await button('Uninstall').click();
  await button('Uninstall', page.getByRole('alertdialog')).click();
  await expect(page.locator('.plugins')).toContainText('0 active · 0 installed');
  passed(
    'Plugin settings, save event, invalid package rejection, update, revoked grants, rollback, storage reset and uninstall.'
  );
}
async function launchServer() {
  await palette('Show Live Debug');
  await button('Update Live Reload', page.locator('.live')).click();
  await until(
    'companion installation',
    () =>
      existsSync(join(root, 'resources/[scout]/scout-hmr/server/debug.lua')) &&
      read(cfg).includes('ensure scout-hmr')
  );
  const source = read(join(local, 'server-data/server.cfg'));
  const key = source.match(/^\s*sv_licenseKey\s+"?([a-z0-9_.-]{12,})/im)?.[1];
  if (!key) throw Error('The local test server needs a configured license.');
  // No other server settings, scripts or data are borrowed from the existing installation.
  writeFileSync(cfg, 'sv_licenseKey "' + key + '"\n' + read(cfg) + '\nensure scout-live-test\n'+(fixture?.startup??''));
  try {
    await page.locator('.statusbar').getByTitle('Start the server on this PC').click();
    try {
      await label('server connected').waitFor({ timeout: 90000 });
    } catch {
      await openTab('Server Console');
      const output = (await page.locator('.hmr-logs .sim-line').allTextContents()).join('\n');
      const reasons = [
        [/too many requests|rate limit|HTTP 429/i,'service rate limit'],
        [/invalid key|invalid license|license key authentication failed/i,'license authentication'],
        [/bind failed|address already in use|could not bind/i,'port conflict'],
        [/timed out|CURL error|could not resolve|HTTP 5\d\d/i,'upstream connectivity'],
        [/couldn.t find resource|could not start resource/i,'resource startup'],
        [/authenticated server license key/i,'license authenticated'],
      ].filter(([pattern]) => pattern.test(output)).map(([, reason]) => reason);
      throw Error('FXServer did not connect. ' + (reasons.join(', ') || 'Inspect the local server console.'));
    }
  } finally {
    writeFileSync(cfg, 'endpoint_add_tcp "127.0.0.1:31179"\nset gamename rdr3\n');
  }
  await palette('Show Live Debug');
  if (await button('Enable for this server').isVisible()) await button('Enable for this server').click();
  await page.getByText('Local debugger connected').waitFor();
  passed('Real FXServer started from Scout, installed companion connected, debug enabled.');
  if(fixture){
    await openTab('Server Console')
    await until('market server script initialization',async()=>await page.locator('.hmr-logs .sim-line').filter({hasText:fixture.prefix+'LOADED '+fixture.revision}).count(),55000)
    const resources=(await (await fetch('http://127.0.0.1:31179/info.json')).json()).resources
    for(const name of ['scout_market_wallet',fixture.driver,fixture.resource])assert(resources.includes(name),'Missing test dependency '+name)
    passed('FXServer loaded the Market Kit wallet, real '+fixture.driver+' and generated Studio server script.')
  }
}
async function modelEvidence(inspection = false) {
  const status = await page.evaluate((command) => globalThis.__TAURI_INTERNALS__.invoke(command),
    inspection ? 'inspect_installed_model_cmd' : 'get_slm_status_cmd');
  assert.equal(status.model_sha256, release.model.sha256, 'Unexpected GGUF checksum');
  assert.equal(status.model_bytes, release.model.size, 'Unexpected GGUF size');
  assert.equal(status.custom, false);
  assert.equal(realpathSync(status.model_path), realpathSync(join(home, 'profile/models', release.model.name)));
  if (!inspection) {
    assert(status.running && !status.loading);
    if (cpuGuard) assert.equal(status.execution_mode,'cpu_rdr2_guard');
    evidence.inference = {
      release: release.release, alias: status.model_alias, sha256: status.model_sha256,
      bytes: status.model_bytes, mode: status.execution_mode,
    };
  }
  return status;
}
async function checkModel() {
  const status = await modelEvidence();
  const response = await fetch('http://127.0.0.1:47322/health', { signal: AbortSignal.timeout(3500) });
  assert.ok(
    response.ok && (await response.json()).status === 'ok',
    'Local inference endpoint is unavailable.'
  );
  const api = 'http://127.0.0.1:47322/v1';
  const request = (path, options) => fetch(api + path, {
    ...options, redirect: 'error', signal: AbortSignal.timeout(3500),
  });
  assert.equal((await request('/models')).status, 401);
  for (const headers of [{}, { Authorization: 'Bearer invalid' }]) {
    const denied = await request('/chat/completions', { method: 'POST', headers, body: '{}' });
    assert.equal(denied.status, 401);
  }
  for (const Origin of ['https://example.invalid', 'null', 'http://localhost:8080']) {
    const preflight = await request('/chat/completions', {
      method: 'OPTIONS', headers: { Origin, 'Access-Control-Request-Method': 'POST',
        'Access-Control-Request-Headers': 'authorization,content-type' },
    });
    assert.equal(preflight.headers.get('access-control-allow-origin'), null);
    assert.notEqual(preflight.headers.get('access-control-allow-credentials'), 'true');
    const actual = await request('/chat/completions', { method: 'POST', headers: { Origin }, body: '{}' });
    assert.equal(actual.status, 403);
    assert.equal(actual.headers.get('access-control-allow-origin'), null);
  }
  return status.model_alias;
}
async function startModel() {
  const menu = page.locator('.model-popover');
  await page.locator('.model-ctl').click();
  await button('Start', menu).click();
  await expect(menu).toContainText('Running on this PC', { timeout: 100000 });
  await page.locator('.model-ctl').click();
  passed('Started ' + (await checkModel()) + ' from the Scout model menu and verified its health endpoint.');
}
async function askModel() {
  await file('client.lua');
  const target = join(resource, 'client.lua');
  const original = read(target);
  const expected = original.replace('local tax = 2', 'local tax = 3');
  const review = page.locator('dialog[aria-labelledby=review-title]');
  await expect(page.locator('.model-label')).toHaveText(/Scout 1/);
  await expect(page.getByRole('group', { name: 'Scout mode' }).getByRole('button', { name: 'Build' })).toHaveAttribute('aria-pressed', 'true');
  await label('Message to Scout').fill(
    'Edit the open client.lua file in this resource now with edit_file. Replace the one exact line "    local tax = 2" with "    local tax = 3". Keep its indentation. No other changes or game commands. Stop after preparing that edit for review.'
  );
  await button('Send').and(page.locator('.send-circle')).click();
  await until(
    'a real model edit proposal',
    async () => {
      if (await review.isVisible()) return true;
      if (await page.locator('.approval-card').isVisible())
        throw Error('Unexpected permission request. Refusing additional actions.');
      if ((await page.locator('.turn-assistant').count()) && !(await button('Stop Scout').isVisible()))
        throw Error('The model finished without a review.');
    },
    cpuGuard ? 300000 : 150000,
    400
  );
  const id = await checkModel();
  if (!cpuGuard) {
    const suggestion = await page.evaluate((model) => globalThis.__TAURI_INTERNALS__.invoke(
      'slm_fim_complete_cmd', { model, prefix: 'local answer = 40 + ', suffix: '\nprint(answer)',
        filePath: 'client.lua', endpointBase: 'http://127.0.0.1:1', apiKey: 'ignored' }), id);
    assert(suggestion.trim(), 'Expected a real inline suggestion from the managed runtime');
    passed('Authenticated inline completion ignored caller credentials and endpoint overrides.');
  }
  passed('Rejected anonymous and invalid keys and denied cross-origin requests.');
  assert.equal(read(target), original, 'Model must not write changes before review');
  const summary = review.locator('summary');
  await expect(summary).toHaveCount(1);
  const destination = (await summary.innerText()).replace(/^\\\\\?\\/, '');
  assert.equal(resolve(root, destination).toLowerCase(), target.toLowerCase());
  assert.deepEqual(
    (await review.locator('.removed').allTextContents()).map((s) => s.trimEnd()),
    ['    local tax = 2']
  );
  assert.deepEqual(
    (await review.locator('.added').allTextContents()).map((s) => s.trimEnd()),
    ['    local tax = 3']
  );
  await button('Check selected Lua', review).click();
  await expect(review).toContainText('Lua file checks passed', { timeout: 18000 });
  await screenshot('model');
  await button(/Apply to 1 file/, review).click();
  await expect(editor()).toContainText('local tax = 3');
  assert.equal(read(target), expected);
  const reply = page.locator('.turn-assistant').last();
  await expect(reply.locator('.review-outcome')).toHaveText('Applied selected changes to 1 file.');
  await expect(reply.locator('details.md-body summary')).toHaveText('Original proposal summary');
  await expect(reply.locator('details.md-body')).not.toHaveAttribute('open', '');
  assert.doesNotMatch(await reply.innerText(), /no changes were saved|ready for your review/i);
  if (server) {
    if (game) assert.equal(await printed('client', 15), 0);
    const before = await printed('server', 14);
    await button('Reload in Game').click();
    await until('client resource reload', async () => (await printed('server', 14)) > before, 25000, 500);
    if (game) {
      await until(
        'the model edit executing in RedM',
        async () => (await printed('client', 15)) > 0,
        25000,
        500
      );
      passed('Reload in Game changed the RedM client output from cost=14 to cost=15.');
    }
  }
  passed(
    `Local ${id} inference, one-line client.lua proposal, pre-write review, simulator checks, exact approved change on disk.`
  );
}
// Match only this run's random tag. Keep reads local and bounded even with a large game log.
// The second launch must produce fresh markers, even if the previous session's
// log is still in the directory or RedM reuses a log file.
const sessionOffsets = new Map();
function markGameLogs() {
  sessionOffsets.clear();
  const logs = join(process.env.LOCALAPPDATA, 'RedM/RedM.app/logs');
  if (!existsSync(logs)) return;
  for (const name of readdirSync(logs)) {
    if (!/^CitizenFX_log_.*\.log$/i.test(name)) continue;
    const file = join(logs, name);
    const info = lstatSync(file, { throwIfNoEntry: false });
    if (info?.isFile()) sessionOffsets.set(file, info);
  }
}
function gameCount(match) {
  const logs = join(process.env.LOCALAPPDATA, 'RedM/RedM.app/logs');
  if (!existsSync(logs)) return 0;
  let hits = 0;
  for (const name of readdirSync(logs)) {
    if (!/^CitizenFX_log_.*\.log$/i.test(name)) continue;
    const file = join(logs, name);
    const info = lstatSync(file, { throwIfNoEntry: false });
    if (!info?.isFile() || info.mtimeMs < Date.parse(evidence.started) - 1000) continue;
    const previous = sessionOffsets.get(file);
    const offset = previous?.birthtimeMs === info.birthtimeMs && previous.size <= info.size ? previous.size : 0;
    if (offset === info.size) continue;
    const tail = Buffer.alloc(Math.min(info.size - offset, 2 * 1024 * 1024));
    const fd = openSync(file, 'r');
    try {
      const bytes = readSync(fd, tail, 0, tail.length, info.size - tail.length);
      hits += tail.toString('utf8', 0, bytes).split(match).length - 1;
    } finally {
      closeSync(fd);
    }
  }
  return hits;
}
function marker(side, cost) {
  return `[scout-${tag}-${side}] cost=${cost} item=bread`;
}
async function printed(side, cost) {
  const match = marker(side, cost);
  if (side === 'client') return gameCount(match);
  await openTab('Server Console');
  return page.locator('.hmr-logs .sim-line').filter({ hasText: match }).count();
}
async function joinGame() {
  const info = await (
    await fetch('http://127.0.0.1:31179/info.json', { signal: AbortSignal.timeout(5000) })
  ).json();
  assert(
    info.resources.includes('scout-live-test') && info.resources.includes('scout-hmr'),
    'Wrong FXServer test instance.'
  );
  assert(!/"(redm[^"]*|rdr2)\.exe"/.test(running()), 'A new game session was opened. Leaving it alone.');
  markGameLogs();
  await page.locator('.statusbar').getByTitle('Launch RedM client on your desktop', { exact: true }).click();
  await until(
    'launch on the right port',
    async () =>
      (await page.locator('.hmr-logs .sim-line').filter({ hasText: '127.0.0.1:31179' }).count()) > 0,
    14000
  );
  await until('RedM startup', () => /"redm[^"]*\.exe"/.test(running()), 25000, 1300);
  passed('Launched installed RedM through Scout for the temporary FXServer on 127.0.0.1:31179.');
  await until(
    'the local RedM player executing client.lua',
    async () => (await printed('client', 14)) > 0,
    300000,
    1500
  );
  await palette('Show Live Debug');
  await label('Debug runtime').selectOption('client');
  await expect(button('Attach to RedM')).toBeEnabled({ timeout: 25000 });
  if (model && (!cpuGuard || evidence.inference)) await checkModel();
  passed('RedM ran client.lua in the game and joined the private debug session.');
}
async function runDebug(side, cost = 14) {
  const original = read(join(resource, side + '.lua'));
  await until(side + ' baseline output', async () => (await printed(side, cost)) > 0, 20000);
  await file(side + '.lua');
  await editor().focus();
  await page.keyboard.press('Control+Home');
  for (let i = 1; i < 11; i++) await page.keyboard.press('ArrowDown');
  await page.keyboard.press('F9');
  await palette('Show Live Debug');
  const live = page.locator('.live');
  await expect(live).toContainText('Breakpoints · 11');
  await expect(button('Record Lua run')).not.toBeVisible();
  await label('Debug runtime').selectOption(side);
  await button('Attach to ' + (side === 'server' ? 'FXServer' : 'RedM'), live).click();
  await button('Attach debugger').click();
  async function paused(line, name, value) {
    await expect(live).toContainText('Paused before line ' + line + '.', { timeout: 35000 });
    await expect(live.locator('.columns section').first()).toContainText(name + ' = ' + value);
    assert.equal(
      read(join(resource, side + '.lua')),
      original,
      'The original source must be restored before stepping.'
    );
  }
  await paused(11, 'quantity', 3);
  await live.getByTitle('Watch quantity').click();
  await button('Clear breakpoints', live).click();
  await expect(live).toContainText('Breakpoints · none');
  await expect(button('Sync breakpoints', live)).not.toBeVisible();
  await expect(live.locator('.columns section').nth(1)).toContainText('quantity = 3');
  if (side === 'client') await page.keyboard.press('F11');
  else await button(/^Step into/, live).click();
  await paused(2, 'price', 12);
  if (side === 'client') await page.keyboard.press('F10');
  else await button(/^Step over/, live).click();
  await paused(3, 'tax', cost - 12);
  await expect(live.locator('.columns section').nth(1)).toContainText('quantity = out of scope');
  await expect(live.locator('.columns section').last()).toContainText(side + '.lua');
  if (side === 'client') await page.keyboard.press('Shift+F11');
  else await button(/^Step out/, live).click();
  await paused(12, 'sum', cost);
  await expect(live.locator('.columns section').nth(1)).toContainText('quantity = 3');
  await screenshot(side);
  const before = await printed(side, cost);
  await openTab('Tools');
  if (side === 'client') await page.keyboard.press('F5');
  else await button(/^Continue/, live).click();
  await until(
    'new ' + side + ' output after continuing',
    async () => (await printed(side, cost)) > before,
    15000,
    300
  );
  await openTab('Tools');
  await button('Pause next', live).click();
  await paused(14, 'sum', cost);
  if (side === 'client') await page.keyboard.press('Shift+F5');
  else await button(/^Detach/, live).click();
  await expect(live).toContainText('Detached.', { timeout: 16000 });
  await label('Debug runtime').waitFor({ timeout: 16000 });
  assert.equal(read(join(resource, side + '.lua')), original);
  passed(
    `${side} F9, ${side === 'client' ? 'F11, F10, Shift+F11, F5, Shift+F5' : 'step buttons'}, live pause 11 → into 2 → over 3 → out 12, locals, watch, stack, continue, pause next at 14, console "${marker(side, cost)}", detach and original source.`
  );
  await palette('Show Plugins');
  await button('Show last live breakpoint').click();
  await expect(page.locator('.plugins article')).toContainText(`scout-live-test · ${side} · line 14`);
  passed(`Plugin observed real ${side} pauses and persisted the latest line.`);
}
async function close() {
  if (page && !page.isClosed()) {
    await page
      .locator('.wc-close')
      .click({ timeout: 2500 })
      .catch(() => {});
  }
  if (browser) await browser.close().catch(() => {});
  if (app && app.exitCode === null) {
    await Promise.race([once(app, 'exit'), delay(4500)]);
    if (app.exitCode === null) app.kill();
  }
  // Only this newly-created disposable folder is removed. No links into a server install.
  assert(dirname(realpathSync(home)) === realpathSync(tmpdir()) && basename(home).startsWith('scout-e2e-'));
  for (let round = 0; round < 25; round++) {
    try {
      rmSync(home, { recursive: true, force: true });
      return;
    } catch (err) {
      if (round === 24) throw err;
      await delay(450);
    }
  }
}

async function rejoinMarket(){
  // A supervised operator exits only the client started by this test, then the IDE
  // launches a fresh process. Never force-kill a RedM client or an unrelated session.
  passed('Waiting for supervised exit of the first test client before reconnecting.')
  await until('test game client exit',()=>!/"(redm[^"]*|rdr2)\.exe"/.test(running()),270000,1600)
  await joinGame()
}

async function desktop(db){
try {
  setup();
  if(market)fixture=await prepareMarket({db,root,tag,copyResource,passed})
  await launch();
  if (creator) await firstSale();
  else {
  if (process.argv.includes('--reference')) await referenceDownload();
  if(model) {
    await modelEvidence(true);
    passed('Verified ' + release.release + ' before startup with SHA-256 ' + release.model.sha256 + '.');
  }
  await plugins();
  if (server) await launchServer();
  if (server) await runDebug('server');
  if (game && model && !cpuGuard) await startModel();
  if (game) await joinGame();
  if (cpuGuard) await startModel();
  if(game&&market)await runMarket(fixture,{page,openTab,gameCount,until,passed,out,reconnect:reconnect?rejoinMarket:null})
  if (model) await askModel();
  if (game) {
    await runDebug('client', model ? 15 : 14);
    if (model) {
      const id = await checkModel();
      passed(`${id} stayed available throughout RedM and FXServer debugging.`);
    }
  }
  if (server) {
    await palette('Show Live Debug');
    await button('Disable debugging').click();
    await expect(page.locator('.live')).toContainText('Debugging disabled for this server.');
    await button('Enable for this server').waitFor();
    passed('Live debugging disabled independently of normal Live Reload.');
  }
  await upgradePlugins();
  if (server) {
    await openTab('Server Console');
    await button('Stop Server').click();
    await page.locator('.statusbar').getByTitle('Start the server on this PC').waitFor({ timeout: 18000 });
    await until(
      'graceful shutdown',
      async () =>
        (await page.locator('.hmr-logs .sim-line').filter({ hasText: 'Stopped local FXServer.' }).count()) >
        0,
      5000
    );
    passed('Stopped the temporary FXServer gracefully from the desktop app.');
  }
  }
  assert.deepEqual(frontendErrors, [], 'Unexpected WebView2 errors');
} catch (err) {
  if (page && !page.isClosed()) {
    if(market && await page.locator('.hmr-console').count()){
      // Save only marker fields from synthetic events. Never export console contents or players.
      const messages=await page.locator('.hmr-logs .sim-line').allTextContents().catch(()=>[])
      const stages=messages.flatMap(t=>t.match(/(?:"stage":"[a-z]+"|STATE balance=\d+ held=\d+ sold=\d+|LOADED [\d.]+|SCRIPT ERROR: @[A-Za-z0-9_./-]+:\d+)/g)||[])
      console.log('Market milestones',Array.from(new Set(stages)).slice(-20))
      if(game)for(const item of ['READY','BUTTON true','NEAR true','UI complete','REPLAY complete','CLOSED focus=false','OPEN focus=true','STOP focus=false'])
        console.log('RedM',item,gameCount((fixture?.prefix||'')+item))
    }
    if (!market&&(await page.locator('.hmr-console').count()) === 0) await screenshot('failure').catch(() => {});
    const alerts = await page
      .locator('.plugins [role=alert],.live [role=alert],.live [role=status]')
      .allTextContents()
      .catch(() => []);
    if (alerts.length) console.log('Panel messages', alerts);
  }
  throw err;
} finally {
  await close();
}
evidence.finished = new Date().toISOString();
passed('No WebView2 exceptions. Closed Scout and removed the disposable profile and server copy.');
}
if(market)await withDatabase(desktop)
else await desktop()

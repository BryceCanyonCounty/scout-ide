import { mkdir, readFile, writeFile, stat } from 'node:fs/promises';
import { resolve, join, basename } from 'node:path';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';

const [action, folder, extra] = process.argv.slice(2);
if (!folder || !['new', 'pack', 'check'].includes(action))
  throw Error(
    'Use npm run plugin:new -- <folder> <publisher.name>, plugin:check -- <folder>, or plugin:pack -- <folder> [output].'
  );
const dir = resolve(folder);
const exe = resolve(
  process.env.SCOUT_PLUGIN_EXE ||
    'src-tauri/target/debug/scout-ide' + (process.platform === 'win32' ? '.exe' : '')
);
function host(flag, input) {
  const result = spawnSync(exe, [flag], {
    encoding: 'utf8',
    input,
    env: process.env.SystemRoot ? { SystemRoot: process.env.SystemRoot } : {},
    timeout: 6000,
    windowsHide: true,
  });
  if (result.error?.code === 'ENOENT')
    throw Error('Build Scout first or set SCOUT_PLUGIN_EXE to the installed Scout executable.');
  if (result.error) throw result.error;
  if (result.status !== 0 || !result.stdout)
    throw Error('The Scout plugin host failed. Check the installed version.');
  const response = JSON.parse(result.stdout);
  if (!response.Ok) throw Error(response.Err || 'Invalid response from the Scout plugin host.');
  return response.Ok;
}
const idPattern = /^[a-z][a-z0-9_-]*(?:\.[a-z][a-z0-9_-]*)+$/;
if (action === 'new') {
  const id = extra || 'local.' + basename(dir).toLowerCase();
  if (
    id.length > 96 ||
    id.split('.').some((part) => part.length > 48 || ['constructor', 'prototype'].includes(part)) ||
    !idPattern.test(id)
  )
    throw Error('Use a lowercase publisher.name ID.');
  await mkdir(dir, { recursive: true });
  for (const file of ['plugin.json', 'main.lua']) {
    const found = await stat(join(dir, file)).catch((e) => {
      if (e.code !== 'ENOENT') throw e;
      return null;
    });
    if (found) throw Error('A plugin file already exists in this folder.');
  }
  const manifest = {
    api: 1,
    id,
    name: basename(dir),
    version: '1.0.0',
    description: 'My Scout plugin',
    permissions: ['panel'],
    commands: [{ id: 'hello', title: 'Hello Scout' }],
  };
  await writeFile(join(dir, 'plugin.json'), JSON.stringify(manifest, null, 2) + '\n', { flag: 'wx' });
  await writeFile(
    join(dir, 'main.lua'),
    "return { commands = { hello = function(ctx)\n    scout.panel('Hello Scout', 'Command ' .. ctx.command)\nend } }\n",
    { flag: 'wx' }
  );
  console.log('Created', dir);
} else {
  const manifest = JSON.parse(await readFile(join(dir, 'plugin.json'), 'utf8'));
  const main = await readFile(join(dir, 'main.lua'), 'utf8');
  const raw = JSON.stringify({ manifest, main }, null, 2) + '\n';
  if (Buffer.byteLength(raw) > 256 * 1024 || Buffer.byteLength(main) > 128 * 1024)
    throw Error('Package too large.');
  const preview = host('--scout-plugin-inspect', raw);
  console.log('Scout package fingerprint', preview.fingerprint);
  const studio=preview.manifest.studio
  console.log('Compatible with plugin API',preview.manifest.api)
  if(studio){
    console.log('Studio API',studio.api)
    for(const kind of ['adapters','fields','actions','cases'])for(const row of studio[kind])console.log(kind,row.id,row.label,row.resource||row.event||'')
  }
  if (action === 'check') {
    const input = JSON.stringify({
      package: { manifest, main },
      ctx: {
        event: 'activate',
        settings: Object.fromEntries((manifest.settings ?? []).map((s) => [s.key, s.default])),
        truncated: false,
      },
      files: {},
      storage: {},
    });
    host('--scout-plugin-worker', input);
    console.log('Validated manifest, handlers and activation in the isolated worker for', manifest.id);
  } else {
    const dest = resolve(extra || 'output/plugins');
    await mkdir(dest, { recursive: true });
    const file = join(dest, manifest.id + '-' + manifest.version + '.scout-plugin');
    await writeFile(file, raw);
    console.log(file);
    console.log('File SHA-256', createHash('sha256').update(raw).digest('hex'));
  }
}

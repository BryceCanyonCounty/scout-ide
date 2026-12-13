import { createServer } from 'vite';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve, join } from 'node:path';
import assert from 'node:assert/strict';

const dir = mkdtempSync(join(tmpdir(), 'scout-templates-'));
const env = {
  ...process.env,
  SCOUT_VERIFIER_DB: join(dir, 'scratch.db'),
  REDLOOKUP_DATA: resolve('src-tauri/resources/redlookup-data'),
};
const exe = resolve(
  process.env.CARGO_TARGET_DIR || 'src-tauri/target',
  'debug',
  process.platform === 'win32' ? 'scout-verifier.exe' : 'scout-verifier'
);
const vite = await createServer({
  server: { middlewareMode: true, watch: null, hmr: false, ws:false },
  optimizeDeps: { noDiscovery: true, include: [] },
});
let tested = 0;
function verify(code, side = 'server') {
  const input = JSON.stringify({ code, file_path: side + '/main.lua' });
  const r = spawnSync(exe, [], { env, input, encoding: 'utf8', timeout: 60000 });
  if (r.status !== 0) throw new Error(r.stderr || String(r.error));
  return JSON.parse(r.stdout);
}
try {
  const { featherDbFixture } = await vite.ssrLoadModule('/src/core/studio/drivers.ts')
  const { FLOW_TEMPLATES, compileFlowGraph } = await vite.ssrLoadModule('/src/components/flow/flowModel.ts');
  for (const template of FLOW_TEMPLATES) {
    const { nodes, edges } = template.build();
    const event = nodes[0].config.serverEvent;
    for (const framework of ['feather', 'vorp', 'rsg', 'standalone', 'bcc']) {
      for (const driver of ['oxmysql', 'feathersql', 'feather-mysql']) {
        const { clientLua, serverLua, issues, policies } = compileFlowGraph(nodes, edges, framework, driver, 'fixture');
        if (template.id === 'shop-purchase' && ['standalone', 'bcc'].includes(framework)) {
          assert(issues.length > 0 && !serverLua.includes('RegisterNetEvent'));
          continue;
        }
        assert.deepEqual(issues, []);
        // Exercise registered callbacks too. Stop the repeating prompt when it yields.
        const fixture = `local handlers={}
function RegisterNetEvent(name,fn) handlers[name]=fn end
local response
function TriggerClientEvent(name,src,payload) response=payload end
source=1
`;
        const auth=policies.length?`
local authorized=false
local send=TriggerEvent
function TriggerEvent(name,...)
    if name=='${policies[0]}' then
        local player,characterId,decide=...
        assert(player==1 and characterId)
        if authorized then decide(true) authorized=false end
        return
    end
    return send(name,...)
end
`:''
        const refused=policies.length?`
handlers['${event}']({approved=true})
assert(response and response.ok==false and response.code=='approval','missing approval must refuse')
response=nil
authorized=true
`:''
        const steps = nodes.map((n) => `['${n.id}']=true`).join(',');
        const server =
          fixture +
          (driver==='feather-mysql'?featherDbFixture+'\n':'')+
          auth+serverLua+refused +
          `\nhandlers['${event}']({})\nassert(response and response.ok and response.steps['${nodes.at(-1).id}'])`;
        const client = fixture + clientLua + `\nhandlers['${event}:response']({steps={${steps}}})`;
        for (const [side, code] of [
          ['client', client],
          ['server', server],
        ]) {
          const result = verify(code, side);
          tested++;
          if (!result.syntax_ok || !result.sim_ok || result.unverified_hashes || result.lint_errors) {
            console.error(template.id, framework, driver, side, result);
            process.exitCode = 1;
          }
        }
      }
    }
  }
  assert.equal(verify('local broken =').syntax_ok, false);
  assert.equal(verify('error("intentional")').sim_ok, false);
  assert(verify('Citizen.InvokeNative(0x000000000BADCAFE)').unverified_hashes > 0);
  console.log(
    `Checked ${tested} generated client and server scripts, unsupported targets and three negative controls.`
  );
} finally {
  await vite.close();
  rmSync(dir, { recursive: true, force: true });
}

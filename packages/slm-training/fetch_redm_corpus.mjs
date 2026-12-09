// Scout-RedM (Qwen3.5-4B / 2B) — Comprehensive RedM & Cfx.re Corpus Harvester
// Pulls official Cfx.re runtime/scripting codebase, RDR3 natives & community discoveries,
// and ALL major RedM frameworks & production scripts into packages/slm-training/raw_corpus/.
//
// Usage:
//   node packages/slm-training/fetch_redm_corpus.mjs
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

const CORPUS_DIR = path.resolve(process.cwd(), 'packages/slm-training/raw_corpus');
fs.mkdirSync(CORPUS_DIR, { recursive: true });

// High-signal Cfx.re codebase, RDR3 discoveries, native DBs & RedM ecosystem repos
const REPOS = [
  // 1. Official Cfx.re Runtime Codebase (sparse checkout of scripting/lua, rdr3, server, docs!)
  {
    group: 'cfx_core',
    url: 'https://github.com/citizenfx/fivem.git',
    name: 'citizenfx-fivem',
    sparse: [
      'data/shared/citizen/scripting/lua',
      'data/client/citizen/scripting/lua',
      'data/server/citizen/scripting/lua',
      'code/components/citizen-scripting-lua',
      'code/components/citizen-server-impl',
      'code/components/extra-natives-rdr3',
      'code/components/rage-scripting-rdr3',
      'ext/native-decls',
    ],
  },
  { group: 'cfx_core', url: 'https://github.com/citizenfx/natives.git', name: 'cfx-natives' },
  { group: 'cfx_core', url: 'https://github.com/citizenfx/fivem-docs.git', name: 'cfx-docs' },
  { group: 'cfx_core', url: 'https://github.com/citizenfx/cfx-server-data.git', name: 'cfx-server-data' },

  // 2. RDR3 Community Discoveries & Structured Native Databases
  { group: 'discoveries', url: 'https://github.com/femga/rdr3_discoveries.git', name: 'rdr3_discoveries' },
  { group: 'natives', url: 'https://github.com/alloc8or/rdr3-nativedb-data.git', name: 'rdr3-nativedb-data' },

  // 3. Feather Framework
  { group: 'feather', url: 'https://github.com/FeatherFramework/feather-core.git', name: 'feather-core' },
  { group: 'feather', url: 'https://github.com/FeatherFramework/feather-menu.git', name: 'feather-menu' },
  { group: 'feather', url: 'https://github.com/FeatherFramework/feather-character.git', name: 'feather-character' },
  { group: 'feather', url: 'https://github.com/FeatherFramework/feather-inventory.git', name: 'feather-inventory' },

  // 4. BCC (Bryce Canyon County) Ecosystem
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-utils.git', name: 'bcc-utils' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-stables.git', name: 'bcc-stables' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-boats.git', name: 'bcc-boats' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-housing.git', name: 'bcc-housing' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-mining.git', name: 'bcc-mining' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-camp.git', name: 'bcc-camp' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-crafting.git', name: 'bcc-crafting' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-ranch.git', name: 'bcc-ranch' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-banks.git', name: 'bcc-banks' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-farming.git', name: 'bcc-farming' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-train.git', name: 'bcc-train' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-guarma.git', name: 'bcc-guarma' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-society.git', name: 'bcc-society' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-medical.git', name: 'bcc-medical' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-water.git', name: 'bcc-water' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-oil.git', name: 'bcc-oil' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-portals.git', name: 'bcc-portals' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-robbery.git', name: 'bcc-robbery' },
  { group: 'bcc', url: 'https://github.com/BryceCanyonCounty/bcc-shops.git', name: 'bcc-shops' },

  // 5. VORP Core Ecosystem
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_core-lua.git', name: 'vorp_core-lua' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_inventory-lua.git', name: 'vorp_inventory-lua' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_character-lua.git', name: 'vorp_character-lua' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_menu.git', name: 'vorp_menu' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_utils.git', name: 'vorp_utils' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_admin.git', name: 'vorp_admin' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_inputs.git', name: 'vorp_inputs' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_stores.git', name: 'vorp_stores' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_banking.git', name: 'vorp_banking' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_clothingstores.git', name: 'vorp_clothingstores' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_hunting.git', name: 'vorp_hunting' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_mining.git', name: 'vorp_mining' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_lumberjack.git', name: 'vorp_lumberjack' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_weaponsv2.git', name: 'vorp_weaponsv2' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_metabolism.git', name: 'vorp_metabolism' },
  { group: 'vorp', url: 'https://github.com/VORPCORE/vorp_stables.git', name: 'vorp_stables' },

  // 6. RSG-Core Ecosystem
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-core.git', name: 'rsg-core' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-inventory.git', name: 'rsg-inventory' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-appearance.git', name: 'rsg-appearance' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-horses.git', name: 'rsg-horses' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-target.git', name: 'rsg-target' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-shops.git', name: 'rsg-shops' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-banking.git', name: 'rsg-banking' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-weapons.git', name: 'rsg-weapons' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-lawman.git', name: 'rsg-lawman' },
  { group: 'rsg', url: 'https://github.com/Rexshack-RedM/rsg-medic.git', name: 'rsg-medic' },

  // 7. RedEM:RP 2023 Reboot
  { group: 'redem', url: 'https://github.com/RedEM-RP/redem_roleplay.git', name: 'redem_roleplay' },
  { group: 'redem', url: 'https://github.com/RedEM-RP/redemrp_inventory.git', name: 'redemrp_inventory' },
  { group: 'redem', url: 'https://github.com/RedEM-RP/redemrp_skin.git', name: 'redemrp_skin' },
  { group: 'redem', url: 'https://github.com/RedEM-RP/redemrp_clothing.git', name: 'redemrp_clothing' },
  { group: 'redem', url: 'https://github.com/RedEM-RP/redemrp_menu_base.git', name: 'redemrp_menu_base' },
  { group: 'redem', url: 'https://github.com/RedEM-RP/redemrp_status.git', name: 'redemrp_status' },

  // 8. Core RedM Libraries, kibook & Overextended
  { group: 'libs', url: 'https://github.com/Jump-On-Studios/RedM-jo_libs.git', name: 'jo_libs' },
  { group: 'kibook', url: 'https://github.com/kibook/uiprompt.git', name: 'kibook-uiprompt' },
  { group: 'kibook', url: 'https://github.com/kibook/uifeed.git', name: 'kibook-uifeed' },
  { group: 'kibook', url: 'https://github.com/kibook/spooner.git', name: 'kibook-spooner' },
  { group: 'overextended', url: 'https://github.com/overextended/oxmysql.git', name: 'oxmysql' },
  { group: 'overextended', url: 'https://github.com/overextended/ox_lib.git', name: 'ox_lib' },
];

let ok = 0;
let skipped = 0;
let consecutiveFails = 0;

for (const repo of REPOS) {
  const dest = path.join(CORPUS_DIR, repo.group, repo.name);
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  try {
    if (fs.existsSync(path.join(dest, '.git'))) {
      console.log(`[update] ${repo.group}/${repo.name}`);
      execFileSync('git', ['-C', dest, 'pull', '--ff-only'], { stdio: 'ignore', timeout: 60_000 });
    } else if (repo.sparse) {
      console.log(`[sparse] ${repo.group}/${repo.name} (Cfx.re Lua/RDR3/Server core)`);
      execFileSync(
        'git',
        ['clone', '--depth', '1', '--filter=blob:none', '--sparse', repo.url, dest],
        { stdio: 'ignore', timeout: 180_000 }
      );
      execFileSync('git', ['-C', dest, 'sparse-checkout', 'set', ...repo.sparse], {
        stdio: 'ignore',
        timeout: 120_000,
      });
    } else {
      console.log(`[clone]  ${repo.group}/${repo.name}`);
      execFileSync('git', ['clone', '--depth', '1', repo.url, dest], {
        stdio: 'ignore',
        timeout: 90_000,
      });
    }
    ok++;
    consecutiveFails = 0;
  } catch (err) {
    console.warn(`[skip]   ${repo.group}/${repo.name} (${err.status ?? err.message})`);
    skipped++;
    consecutiveFails++;
    if (ok === 0 && consecutiveFails >= 3) {
      console.error('[Scout SLM Corpus] Network unreachable (3 consecutive failures). Aborting early.');
      process.exit(1);
    }
  }
}

console.log(`\n[Scout SLM Corpus] Synced ${ok}/${REPOS.length} repositories (${skipped} skipped) -> ${CORPUS_DIR}`);

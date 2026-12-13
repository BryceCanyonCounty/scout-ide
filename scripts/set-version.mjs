// Keeps the app version the same in every file that carries it.
//
//   node scripts/set-version.mjs 0.2.0     set the version everywhere
//   node scripts/set-version.mjs --check   fail if the files disagree (used by CI)
//
// The updater compares the installed version with the one in the release, so a file
// left behind means an update that never shows up, or one that shows up forever.

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const at = (rel) => resolve(root, rel);
const read = (rel) => readFileSync(at(rel), 'utf8');

const CARGO_TOML_VERSION = /(\[package\][^[]*?\nversion\s*=\s*")([^"]+)(")/;
const CARGO_LOCK_VERSION = /(name = "scout-ide"\r?\nversion = ")([^"]+)(")/;

function currentVersions() {
  const lock = JSON.parse(read('package-lock.json'));
  return {
    'package.json': JSON.parse(read('package.json')).version,
    'package-lock.json': lock.version,
    'package-lock.json (root package)': lock.packages?.['']?.version,
    'src-tauri/tauri.conf.json': JSON.parse(read('src-tauri/tauri.conf.json')).version,
    'src-tauri/Cargo.toml': read('src-tauri/Cargo.toml').match(CARGO_TOML_VERSION)?.[2],
    'src-tauri/Cargo.lock': read('src-tauri/Cargo.lock').match(CARGO_LOCK_VERSION)?.[2],
  };
}

function setJsonVersion(rel, version, alsoRootPackage = false) {
  const text = read(rel);
  const json = JSON.parse(text);
  json.version = version;
  if (alsoRootPackage && json.packages?.['']) json.packages[''].version = version;
  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  writeFileSync(at(rel), JSON.stringify(json, null, 2).replace(/\n/g, eol) + eol);
}

function setByPattern(rel, pattern, version) {
  const text = read(rel);
  if (!pattern.test(text)) throw new Error(`Could not find the version in ${rel}`);
  writeFileSync(at(rel), text.replace(pattern, `$1${version}$3`));
}

const arg = process.argv[2];

if (arg === '--check') {
  const versions = currentVersions();
  const distinct = new Set(Object.values(versions));
  if (distinct.size !== 1 || distinct.has(undefined)) {
    console.error('The app version is not the same everywhere:');
    for (const [file, version] of Object.entries(versions)) console.error(`  ${version ?? '(missing)'}  ${file}`);
    console.error('Fix it with: node scripts/set-version.mjs <version>');
    process.exit(1);
  }
  console.log(`Version ${[...distinct][0]} in all ${Object.keys(versions).length} places.`);
} else if (/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(arg ?? '')) {
  setJsonVersion('package.json', arg);
  setJsonVersion('package-lock.json', arg, true);
  setJsonVersion('src-tauri/tauri.conf.json', arg);
  setByPattern('src-tauri/Cargo.toml', CARGO_TOML_VERSION, arg);
  setByPattern('src-tauri/Cargo.lock', CARGO_LOCK_VERSION, arg);
  console.log(`Version set to ${arg}. Commit, then tag it: git tag v${arg}`);
} else {
  console.error('Usage: node scripts/set-version.mjs <version like 0.2.0> | --check');
  process.exit(1);
}

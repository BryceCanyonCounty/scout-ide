# Contributing to Scout IDE *(by BCC Scripts)*

Thank you for helping build the open-source RedM (`rdr3`) IDE & Agent Harness!

## Development Setup (Windows)

### Prerequisites
- **Node.js 20+**
- **Rust (stable)** + **Visual Studio 2022 Build Tools** (`Desktop development with C++`)
- **WebView2 Runtime** (pre-installed on Windows 10/11)

### Run Locally
```powershell
npm.cmd install
.\dev.ps1
```

### Run Tests & Production Builds
```powershell
# Frontend TypeScript & Vite bundle check
npm.cmd run build

# Rust backend unit tests
cd src-tauri
cargo test

# Full standalone .exe + Windows NSIS & MSI installers
npx tauri build --bundles nsis,msi -- --features custom-protocol
```

## Releasing a New Version

Installed copies of Scout IDE update themselves from this repository's GitHub releases, so a release is what users actually receive.

1. Set the version everywhere it lives (`package.json`, `package-lock.json`, `tauri.conf.json`, `Cargo.toml`, `Cargo.lock`):
   ```powershell
   npm.cmd run version:set 0.2.0
   ```
2. Commit, merge to `main`, then tag and push the tag:
   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```
3. The **Release** workflow tests, builds and signs the installers and creates a **draft** release with `latest.json` attached.
4. Edit the draft's description (users see it as "What's new" in the update popup), then **Publish** it. Updates reach users only after publishing.

One-time setup, and things to know:
- The workflow needs the repository secret `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key has one). The matching public key is in `src-tauri/tauri.conf.json`. Keep the private key backed up and never replace it: installed copies only accept updates signed with it.
- Release files must be publicly downloadable, because the app reads `releases/latest/download/latest.json` without signing in.
- To build installers on your own PC, point the build at the key first: `$env:TAURI_SIGNING_PRIVATE_KEY = "$HOME\.tauri\scout-ide.key"`. `.\dev.ps1` does not need it.

## Great Ways to Contribute
- **RedM Framework Skills:** Add or improve bundled `SKILL.md` guides in `src-tauri/src/harness/skills.rs` (VORP, Feather, BCC, RSG, RedEM:RP, `jo_libs`, `kibook`, `oxmysql`, `FeatherSQL`).
- **Visual Flow & NUI Templates:** Add new RedM templates in `src/components/flow/flowModel.ts` and `src/components/nui/nuiDesignerModel.ts`.
- **RedM Diagnostics & Linter Rules:** Add new static safety/resmon/hash rules in `src-tauri/src/analyzer/mod.rs` with unit tests.
- **Map & PolyZone Enhancements:** Improve RDR3 coordinate tooling in `src/components/map/Rdr3WorldMapTab.vue`.

## Pull Request Guidelines
1. Keep PRs focused and include verification steps (`npm run build` and `cargo test`). The **Checks** workflow runs both on every pull request.
2. Never commit API keys, `.env` files, personal filesystem paths, `.db` files, or `.gguf` weights.
3. Follow the existing Vue 3 `<script setup lang="ts">` and Rust module structure.

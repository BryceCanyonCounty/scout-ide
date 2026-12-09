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

## Great Ways to Contribute
- **RedM Framework Skills:** Add or improve bundled `SKILL.md` guides in `src-tauri/src/harness/skills.rs` (VORP, Feather, BCC, RSG, RedEM:RP, `jo_libs`, `kibook`, `oxmysql`, `FeatherSQL`).
- **Visual Flow & NUI Templates:** Add new RedM templates in `src/components/flow/flowModel.ts` and `src/components/nui/nuiDesignerModel.ts`.
- **RedM Diagnostics & Linter Rules:** Add new static safety/resmon/hash rules in `src-tauri/src/analyzer/mod.rs` with unit tests.
- **Map & PolyZone Enhancements:** Improve RDR3 coordinate tooling in `src/components/map/Rdr3WorldMapTab.vue`.

## Pull Request Guidelines
1. Keep PRs focused and include verification steps (`npm run build` and `cargo test`).
2. Never commit API keys, `.env` files, personal filesystem paths, `.db` files, or `.gguf` weights.
3. Follow the existing Vue 3 `<script setup lang="ts">` and Rust module structure.

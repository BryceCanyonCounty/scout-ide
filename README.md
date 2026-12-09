# Scout IDE *(by BCC Scripts · RedLookup Family)*

**Production-grade, RedM-first AI & Developer IDE / Visual Studio / Agent Harness** built with **Tauri v2 + Rust + Vue 3 + TypeScript + CodeMirror 6**.

> Build RedM (`rdr3`) scripts your way across **3 seamless routes**:
> 1. **No-Code / Low-Code Visual Studios:** Wix/Xcode-style Visual NUI Designer, n8n-style Visual Flow & SQL Studio (`oxmysql` + `FeatherSQL`), real Leaflet RDR2 World Map & PolyZone Studio (2-way Code ↔ Map sync), RDR2 Prompt Group Builder, and 1-Click Full Resource Assembler.
> 2. **Bleeding-Edge Scout AI Agent Harness:** Built-in local **`Scout 1.0`** / **`Scout 1.0 Lite`** OR **BYOK Cloud** (Anthropic, OpenAI, OpenRouter, Gemini, Custom), with `Ctrl+I` Inline AI Edit, `@file`/`@native`/`@diagnostics`/`@map` context mentions, 4-pillar memory, 8 RedM skills, checkpoints + visual diff, and automatic Lua 5.4 Simulator & RedLookup hash verification.
> 3. **Pro Hand-Code IDE:** CodeMirror 6 + 29,967-entry offline RedLookup SQLite FTS5 engine, `F12` cross-file Event/Export Go-to-Definition, Split Editor (`Ctrl+\`), Visual Resource Dependency Graph, Live `resmon` & Event Timeline Profiler, Clickable FXServer Stack Traces, Visual Git, Escrow Validator & 1-Click Clean `.zip` Packager.

---

## Quick Start (Windows)

```powershell
# 1. Install dependencies
npm.cmd install

# 2. Launch native Tauri v2 desktop app (dev mode)
.\dev.ps1

# 3. Build standalone Release .exe + Windows NSIS/MSI installers
npx tauri build --bundles nsis,msi -- --features custom-protocol
```

---

## Repository & Releases

- **Official Repository:** [BryceCanyonCounty/scout-ide](https://github.com/BryceCanyonCounty/scout-ide)
- **Automated Releases:** Tagging `v*` triggers `.github/workflows/release.yml` to test, build and sign the NSIS `.exe` and `.msi` installers. Installed copies update themselves from published releases. See [Releasing a New Version](CONTRIBUTING.md#releasing-a-new-version).

---

## License

MIT / Apache-2.0

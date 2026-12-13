# Scout IDE repository architecture

Scout ships a Tauri desktop app and a RedM server companion. A standard app checkout uses Node.js, Rust, and the Windows desktop toolchain.

| Location | Responsibility |
| --- | --- |
| [`src/`](src/) | Vue and CodeMirror UI for editing, Resource Studio, the agent, and settings. |
| [`src-tauri/`](src-tauri/) | Native desktop shell, workspace and Git commands, Lua analysis and simulation, RedLookup, local inference, and packaging. |
| [`packages/scout-hmr/`](packages/scout-hmr/) | RedM resource that Scout embeds and installs on a development server for Live Reload. |
| [`src-tauri/src/hmr/live/`](src-tauri/src/hmr/live/) | [Live Lua debugger](docs/live-debugging.md), source instrumentation, recovery journal, companion protocol and session watchdog. |
| [`src-tauri/src/plugins/`](src-tauri/src/plugins/) | Package checks, encrypted registry, folder grants, scoped snapshots and isolated Lua workers. |
| [`src/core/workspace/`](src/core/workspace/) | Coordinates native sessions with the editor, review dialog, commands, diagnostics and tool panels. |
| [`packages/plugins/`](packages/plugins/) | Working [Scout plugin API](docs/plugins.md) examples. |
| [`packages/framework-packs/`](packages/framework-packs/) | Framework metadata imported by the desktop UI. |
| [`scripts/`](scripts/) | Version and branding tools, plugin packaging and desktop integration tests. |
| [`.github/workflows/`](.github/workflows/) | Windows checks and desktop release automation. |

Most frontend commands go through [`useBackend.ts`](src/composables/useBackend.ts). When changing a command, update the Rust registration and its TypeScript binding together. The Windows launcher is [`dev.ps1`](dev.ps1).

## Desktop extensions and debugging

[The plugin controller](src/core/workspace/plugins.ts) and [the debugger controller](src/core/workspace/live.ts) bind their own Tauri commands. Plugin inspection parses data and compiles Lua without running it. The main executable routes `--scout-plugin-worker` and `--scout-plugin-inspect` before desktop startup. Workers exchange bounded JSON over pipes. The editor routes approved plugin proposals through the same revision checks, undo history and file refresh as other reviewed edits.

The server companion polls the authenticated local bridge. When a live session is active, the Rust host checks the running resource path and briefly stages a script with statement probes. It restores the source when the probe reports ready. A mutex shared with file history keeps IDE saves and restores from racing a reload. WebView2 polls the native session for pause snapshots. Only the resource, side and line reach plugins with the debugger permission.

## Local models and training

The app owns [local model discovery, installation, and inference](src-tauri/src/slm/). Train, evaluate, and export models in [scout-model-training](https://github.com/BryceCanyonCounty/scout-model-training). The training repository can consume a pinned Scout checkout's [RedLookup snapshot](src-tauri/resources/redlookup-data/) and the verifier executable. The app build and release workflows can run without a training repository checkout, a training Python environment, or model weights.

### Build the verifier

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --features verifier --bin scout-verifier
```

The executable reads one JSON request from standard input. Supply `code` and optionally `file_path`. It writes one JSON response with `syntax_ok`, `unverified_hashes`, `lint_errors`, `lint_warnings`, `sim_ok`, and `reward`. It exits with an error if native verification cannot run against a populated RedLookup index.

Use `SCOUT_VERIFIER_DB` to point at a separate SQLite file for a training run. Set `REDLOOKUP_DATA` to a complete source snapshot to populate an empty index. Use a new index whenever you change data revisions. With no database override, the CLI uses Scout's local RedLookup index.

### Move an existing training workspace

Keep your existing local checkout until you have moved the artifacts you want to retain. The new repository uses `artifacts/` for generated datasets, checkpoints, merged weights, and GGUFs. Keep local experiments in the training checkout and review them before committing.

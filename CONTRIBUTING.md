# Contributing to Scout IDE

Scout is built for people who develop RedM resources. Contributions can be as small as correcting a native lookup example, improving a template, or documenting a behavior that surprised you.

## Find something to work on

- Check [open issues](https://github.com/BryceCanyonCounty/scout-ide/issues) and look for [good first issues](https://github.com/BryceCanyonCounty/scout-ide/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22).
- Open a [bug, feature, or documentation issue](https://github.com/BryceCanyonCounty/scout-ide/issues/new/choose) if the work needs discussion. For a larger change, outline the problem and your proposed approach before investing in implementation.
- For a bug, review **Settings → Updates → Copy support report** and include only what you need. If necessary, paste a short redacted error. Omit raw logs, player IDs, private paths, server configuration and credentials.
- Small corrections can go straight to a pull request. Check the [Code of Conduct](CODE_OF_CONDUCT.md) and use the [security policy](SECURITY.md) for sensitive reports.

## Set up on Windows

Install these once:

- [Git](https://git-scm.com/install/windows) and GitHub access to the repository.
- [Node.js 22](https://nodejs.org/), which matches the Windows CI runner.
- [Stable Rust](https://rustup.rs/) with the x64 MSVC toolchain.
- Visual Studio 2022 Build Tools with **Desktop development with C++** and a Windows SDK, plus the WebView2 Runtime. See the [Tauri Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows).

Fork the repository if GitHub offers that option. If you're collaborating in the shared repository, create a branch there. From your clone:

```powershell
git switch -c docs/clarify-first-resource
npm.cmd ci
.\dev.ps1
```

The app opens in a native Tauri window. If Windows blocks the launcher script or Cargo cannot find MSVC, open **Developer PowerShell for VS 2022** and run `npm.cmd run tauri dev` from the repository root. If the dev server can't start, check whether another Scout dev session is using port `1420`.

Use the [first-resource walkthrough](docs/first-resource.md) as a smoke test. You can edit the docs, build the frontend, use offline native search, and run the Lua simulator without an FXServer instance or AI credentials.

## Find your way around

| If you’re changing… | Start here |
| --- | --- |
| Desktop window, editor, or shortcuts | [`src/App.vue`](src/App.vue), [`src/components/editor/`](src/components/editor/), [`useKeybindings.ts`](src/composables/useKeybindings.ts) |
| Resource Studio templates and tools | [`src/components/studio/`](src/components/studio/), [logic and SQL](src/components/flow/), [NUI](src/components/nui/), [map and zones](src/components/map/) |
| Tauri commands and frontend bindings | [`src-tauri/src/lib.rs`](src-tauri/src/lib.rs) and [`useBackend.ts`](src/composables/useBackend.ts) |
| RedLookup and Lua diagnostics | [`src-tauri/src/redlookup/`](src-tauri/src/redlookup/) and [`src-tauri/src/analyzer/`](src-tauri/src/analyzer/) |
| Lua simulation and Live Reload | [`src-tauri/src/hmr/`](src-tauri/src/hmr/) and [the RedM companion resource](packages/scout-hmr/) |
| Scout agent and bundled framework skills | [`src-tauri/src/harness/`](src-tauri/src/harness/) and [`src/components/agent/`](src/components/agent/) |
| Model identification and test results | [Evaluation guide](docs/evaluation/README.md) and [model identity](src/core/agent/modelIdentity.ts) |

Vue components use `<script setup lang="ts">`. Follow nearby code for component structure and keep frontend bindings in sync with the Rust command whenever you change its arguments or return type.

## Run the checks

From the repository root:

```powershell
npm.cmd run version:check
npm.cmd run build
npm.cmd run audit:tree
npm.cmd run test:release
npm.cmd run test:evaluation
npm.cmd run reference:prepare
cargo test --manifest-path src-tauri/Cargo.toml --locked --features verifier
```

The release checks include relative documentation links and the allowed fields in model identity files. The [Checks workflow](.github/workflows/ci.yml) runs version validation, the frontend build, and Rust tests on Windows. For a desktop UI change, launch the app and test the affected path with a small resource. For Live Reload, record the FXServer build and test against a development server.

## Open a pull request

1. Push your branch and open a pull request against `main`. Link the issue if there is one.
2. Describe what changed and give reviewers the steps and results needed to verify it. Add a screenshot for a visual change or a minimal Lua resource for a reproduction when it helps.
3. Check attachments and diffs for provider keys, `.env` files, server credentials, private resources, and machine-specific paths. Leave generated databases and model weights out of commits.

## Releasing a new version

Maintainers can follow the [Windows release guide](docs/releasing.md) for version bumps, updater signing, and publishing.

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="64" height="64" alt="">
</p>

<h1 align="center">Scout IDE</h1>

<p align="center"><strong>Build, test, and ship RedM resources from one Windows desktop app.</strong></p>

<p align="center">
  <a href="#get-scout">Get Scout</a> ·
  <a href="docs/first-resource.md">Build your first resource</a> ·
  <a href="CONTRIBUTING.md">Contribute</a> ·
  <a href="https://github.com/BryceCanyonCounty/scout-ide/issues/new/choose">Get help on GitHub</a>
</p>

![Illustrated Bryce Canyon trail beneath a coral sun](docs/media/scout-canyon.webp)

## What you can do with Scout

Scout is a RedM workbench from [BCC Scripts](https://github.com/BryceCanyonCounty), part of the [RedLookup](https://redlookup.com) ecosystem. Open a resource with an `fxmanifest.lua` and move between Lua, visual tools, and a linked test server as you work.

| When you want to… | Use Scout to… |
| --- | --- |
| **Find the right native** | Search the bundled RedLookup index offline, inspect signatures and hashes, and jump to local event and export definitions. |
| **Build with visual tools** | Work on a resource's interface, Lua logic, SQL schema, map zones, and in-game prompts in Resource Studio. |
| **Shorten the test loop** | Run Lua in the offline simulator, preview browser-based game UI (NUI), or use Live Reload with the companion resource on a test server. |
| **Work with AI** | Ask Scout about workspace code, attach files or native references, and review edits in a diff. Use the built-in [Scout 1](https://huggingface.co/BCCScripts/scout-1) model, which runs on your PC and installs from **Settings → Models**, or a cloud provider with your own API key. |
| **Package a resource** | Review changes with the Git tools, inspect the package contents, and export a ZIP for distribution. |

## Get Scout

**Windows 10 or 11, x64.** Check [GitHub Releases](https://github.com/BryceCanyonCounty/scout-ide/releases) for a published installer. Use the setup `.exe` for a normal desktop install or the `.msi` for managed deployment.

If an installer is unavailable, run Scout from source. Install [Node.js 22](https://nodejs.org/), [stable Rust](https://rustup.rs/), and the [Windows desktop prerequisites for Tauri](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
git clone https://github.com/BryceCanyonCounty/scout-ide.git
cd scout-ide
npm.cmd ci
.\dev.ps1
```

## Try it with a resource

1. Choose **Open Folder** and select a RedM resource directory. To start fresh, open an empty folder and choose **New Resource**.
2. Press <kbd>Ctrl</kbd>+<kbd>K</kbd> and search for `PLAYER_PED_ID` to see its signature and native hash.
3. Open a Lua file and press <kbd>F5</kbd> to run it in the simulator. Start with the short Lua example in the [first-resource guide](docs/first-resource.md).

The bundled native index and simulator work offline. You can try both without an FXServer instance or a model download.

## Contribute

A reproducible RedM bug report, a clearer guide, or a small improvement to a resource template is a good first contribution. The [contributor guide](CONTRIBUTING.md) walks through setup, the repository layout, and the checks to run before opening a pull request.

[Report a bug](https://github.com/BryceCanyonCounty/scout-ide/issues/new?template=bug_report.yml) ·
[Propose a feature](https://github.com/BryceCanyonCounty/scout-ide/issues/new?template=feature_request.yml) ·
[Join BCC Scripts on Discord](https://discord.gg/bNDpwruqwX) ·
[Report a security issue](SECURITY.md)

## License and credits

Scout's repository includes the [MIT license](LICENSE). The bundled RedLookup data lists its sources and exact upstream revisions in [sources.json](src-tauri/resources/redlookup-data/sources.json).

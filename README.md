<p align="center">
  <img src="src-tauri/icons/128x128.png" width="64" height="64" alt="">
</p>

<h1 align="center">Scout IDE</h1>

<p align="center"><strong>Build, test, and ship RedM resources from one Windows desktop app.</strong></p>

<p align="center">
  <a href="#get-scout">Get Scout</a> ·
  <a href="docs/first-resource.md">Build your first resource</a> ·
  <a href="docs/workbench.md">Workbench guide</a> ·
  <a href="CONTRIBUTING.md">Contribute</a> ·
  <a href="https://github.com/BryceCanyonCounty/scout-ide/issues/new/choose">Get help on GitHub</a>
</p>

![Scout's Guided Studio showing the River Bakery catalog, local buyer tests and generated player menu](docs/media/bakery.webp)

**New to modding?** [Make your first sale](docs/first-resource.md) with a simulated buyer. You can try it without writing Lua, connecting a server or installing an AI model.

## What you can do with Scout

Scout is a RedM workbench from [BCC Scripts](https://github.com/BryceCanyonCounty), part of the [RedLookup](https://redlookup.com) ecosystem. Open a resource with an `fxmanifest.lua` and move between Lua, visual tools, and a linked test server as you work.

| When you want to… | Use Scout to… |
| --- | --- |
| **Find the right native** | Download RedLookup once and search the local index offline, inspect signatures and hashes, and jump to local event and export definitions. |
| **Build with visual tools** | Start with a shop, stable rental, delivery, welcome zone, crafting bench or conversation. Change the same script through its map, catalog, menu, Lua and storage settings. |
| **Shorten the test loop** | Run Lua in the offline simulator, preview browser-based game UI (NUI), or use Live Reload with the companion resource on a test server. |
| **Debug live Lua** | [Attach to FXServer or RedM](docs/live-debugging.md) on a private local server. Set breakpoints, step through a resource and inspect locals, watches and the call stack. |
| **Extend Scout** | [Install or write local Lua plugins](docs/plugins.md) for palette commands, diagnostics, panels, reviewed edits and live pause events. Try Resource Notes under **Tools → Plugins**. |
| **Work with AI** | Ask Scout about workspace code, attach files or native references, and review edits in a diff. Use the built-in [Scout 1](https://huggingface.co/BCCScripts/scout-1) model, which runs on your PC and installs from **Settings → Models**, or a cloud provider with your own API key. |
| **Package a resource** | Review changes with the Git tools, inspect the package contents, and export a ZIP for distribution. |

## Get Scout

Start with the [documentation index](docs/README.md) or read the [0.2.0 beta guide](docs/beta.md) for setup, supported workflows and reporting a problem.

[System requirements](docs/beta.md#before-you-install) · [Known limitations](docs/beta.md#known-limitations) · [Crash reporting](docs/beta.md#if-scout-closes-unexpectedly)

**Windows 10 or 11, x64.** Check [GitHub Releases](https://github.com/BryceCanyonCounty/scout-ide/releases) for a published installer. Use the setup `.exe` for a normal desktop install or the `.msi` for managed deployment.

If an installer is unavailable, run Scout from source. Install [Node.js 22](https://nodejs.org/), [stable Rust](https://rustup.rs/), and the [Windows desktop prerequisites for Tauri](https://v2.tauri.app/start/prerequisites/#windows).

```powershell
git clone https://github.com/BryceCanyonCounty/scout-ide.git
cd scout-ide
npm.cmd ci
.\dev.ps1
```

## Try it with a resource

To open a finished shop, copy the [editable River Bakery example](examples/README.md). To build one from scratch, follow these steps.

1. Choose **Create something**, name your draft `river-bakery` and select **Shop**. Keep **Standalone** and choose **Design in Studio**. You can start without a server folder.
2. Change a product price and look at the player menu. Choose **Try a purchase** to run a simulated order in Scout Desktop. Try **Full bag** and check the result.
3. Follow [Build your first resource](docs/first-resource.md) to save a copy, inspect the Lua and package the script. For an existing resource use **Change a script** and make a practice copy first.

See the [implementation and test record](docs/implementation.md), [local model comparisons](docs/evaluation/README.md), and [usability exercises](docs/usability/README.md).

New Scout 1 downloads use [Studio v5](https://huggingface.co/BCCScripts/scout-1/tree/studio-v5). Existing files stay in place. Stop the local model and choose **Settings → Models → File details → Check installed file** to identify your build and see its test results.

The simulator works offline. For native search, press Ctrl+K and choose **Download reference** once, or select a local reference folder in Settings. Searches then use the local index. Both tools work without AI. See [the workbench guide](docs/workbench.md) for file editing and review, [Studio and Scout](docs/studio.md) for the behavior of generated resources and [live debugging](docs/live-debugging.md) for a private server session.

## Contribute

A reproducible RedM bug report, a clearer guide, or a small improvement to a resource template is a good first contribution. The [contributor guide](CONTRIBUTING.md) walks through setup, the repository layout, and the checks to run before opening a pull request.

[Report a bug](https://github.com/BryceCanyonCounty/scout-ide/issues/new?template=bug_report.yml) ·
[Propose a feature](https://github.com/BryceCanyonCounty/scout-ide/issues/new?template=feature_request.yml) ·
[Join BCC Scripts on Discord](https://discord.gg/bNDpwruqwX) ·
[Report a security issue](SECURITY.md)

## License and credits

Scout IDE is licensed under the [MIT license](LICENSE). Model weights, third-party dependencies and downloaded reference data have their own terms. See [dependency notices](src-tauri/resources/THIRD-PARTY-NOTICES.txt) and [RedLookup source revisions](https://redlookup.com/api/v1/index.json).

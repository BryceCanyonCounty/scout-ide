# Scout plugins

Scout runs local Lua plugins on Windows. A plugin can add commands to **Ctrl+Shift+P**, display a text panel, annotate the editor, prepare changes for review and react to [live debugger pauses](live-debugging.md). Packages use the Scout API described here. They are unsigned, so inspect the source and install only from people you trust.

## Try Resource Notes

1. Open a resource or server folder. Press **Ctrl+Shift+P** and choose **Show Plugins**, or open **Tools → Plugins**.
2. Choose **Try Resource Notes**, or **Install from file** for a `.scout-plugin` package. Check the ID, version, permissions, source and fingerprint. Choose **Install disabled**.
3. Choose **Enable for this folder** and review the requested permissions. You can enable the same plugin separately in another workspace.
4. Open a Lua file with a `-- TODO` comment and check **Problems**. Run **Find resource TODOs** in the palette. Use **Add a Lua file note** to try a reviewed change. You can discard the proposal, select hunks, check Lua or apply it and inspect the saved change in **History**.
5. Hit a live breakpoint and run **Show last live breakpoint**. The plugin keeps the last resource, side and line for the current workspace.

**Folder settings and plugin data** lets you change the example's diagnostic severity or reset the settings and stored values. **Disable** keeps these values. **Uninstall** removes the package, its previous version, permissions and data for every folder.

To update, install a package with the same ID and a higher semantic version. Review its source again. An update saves one prior version for **Roll back**. Both actions invalidate all folder grants and clear settings and storage for that plugin across all folders. Enabling requires a fresh approval. A failed activation or three consecutive worker errors disable the plugin for the affected folder. Check the error in Plugins before re-enabling it.

## Try Market Kit in Studio

[Market Kit](../packages/plugins/market-kit/plugin.json) offers an example credits wallet, an inventory picker, a baking ingredient picker, a market bell action and a checkout test suite. The plugin and the runtime resource are separate. To inspect the plugin locally, run

```powershell
npm.cmd run plugin:check -- packages/plugins/market-kit
npm.cmd run plugin:pack -- packages/plugins/market-kit
```

Install the generated `output/plugins/scout.market-kit-1.0.0.scout-plugin` file and grant it access to your test folder. Open a shop. Look for **Example market credits** under **Player accounts**, **Market goods** in the catalog, and **Market checkout** under **Play tests**. The suite appears only when the current item supports all its cases. **Ring the market bell** adds a client event to custom logic. **How to try Market Kit** opens the plugin's instructions.

To try the wallet in FXServer, copy [the fixture resource](../packages/plugins/market-kit/fixture/scout_market_wallet) into your private test server and start `scout_market_wallet` before the shop. The plugin installer does not install or start server resources. The example stores test credits and items, so keep it separate from player accounts. Disabling the plugin removes its editor additions for that folder. A design with a missing wallet adapter requires an explicit replacement or the same approved plugin build. Recheck scripts you already exported separately.

### Studio API 1

Include `studio.extend` in the permissions and add a `studio` object with `api` set to `1`. Give each addition a unique ID and a plain label. A manifest can declare 1 to 48 additions in total. These are typed choices and actions. The Studio compiler owns the generated Lua, SQL and HTML.

| Contribution | What to declare |
| --- | --- |
| `adapters` | An `id`, `label`, server `resource` name and `contract` set to `1`. Studio adds that dependency and pins the selected adapter to the plugin fingerprint. |
| `fields` | An `id`, `label`, `field` of `item`, `ingredient`, `model` or `role` and 1 to 128 distinct `choices` with a human-readable label and machine value. |
| `actions` | An `id`, `label` and `event` in the form `resource:action`. The developer connects the client event in the graph. |
| `cases` | An `id`, `label` and a `tests` array of distinct [supported case IDs](../src/core/studio/interaction.ts). Every ID resolves to a host-defined scenario. |

A contract 1 account resource exposes the following server calls. Use a stable per-character identifier and make all account decisions on the server. A disconnected or changed character must never receive an earlier order's effects.

| Export | Result |
| --- | --- |
| `ScoutAccount(source)` | Character ID up to 60 characters and optional job. The ID permits letters, digits, underscore, hyphen and colon. |
| `ScoutBalance(source, id)` | Current numeric balance in whole price units |
| `ScoutCount(source, id, item)` | Current quantity |
| `ScoutFits(source, id, item, quantity)` | Boolean capacity check |
| `ScoutChangeBalance(source, id, delta)` | True on a successful signed change |
| `ScoutChangeItem(source, id, item, delta)` | True on a successful signed change |

The generated handler reads the value again to verify each effect. A failed or ambiguous change may require [receipt recovery](studio.md#when-a-payment-fails). The fixture includes a client handler for the example action. Inspect the fixture and run the [market integration tests](live-debugging.md#exercise-a-purchase) before adapting it.

## Create and distribute a plugin

Start with [Resource Notes](../packages/plugins/resource-notes/) or generate a small project from the repository root. The tools use the desktop executable's manifest parser, Lua compiler and worker. Build it as shown below, or set `SCOUT_PLUGIN_EXE` to a compatible installed executable.

```powershell
npm.cmd run build
cargo build --locked --manifest-path src-tauri/Cargo.toml --bin scout-ide --features custom-protocol
npm.cmd run plugin:new -- output/plugins/hello local.hello
npm.cmd run plugin:check -- output/plugins/hello
npm.cmd run plugin:pack -- output/plugins/hello
```

Edit `plugin.json` and `main.lua` in your new directory. `plugin:check` validates the manifest, required handlers and activation with default settings in a fresh worker. Try every command and event in a disposable workspace too. `plugin:pack` checks the manifest and syntax, then writes a UTF-8 JSON package containing `manifest` and `main` to `output/plugins/`. You can provide a destination folder as a second argument.

The package fingerprint is SHA-256 over the host's serialized package. Scout binds approval to that fingerprint and the canonical workspace. The CLI also prints the byte-for-byte file SHA-256 for distribution. Both can help detect changes. Neither establishes the author's identity.

### Example

Use this `plugin.json` for a command that displays the current file and cursor position.

```json
{
  "api": 1,
  "id": "local.cursor",
  "version": "1.0.0",
  "name": "Cursor",
  "description": "Show the current source location.",
  "permissions": ["editor.read", "panel"],
  "commands": [{ "id": "where", "title": "Show source location" }]
}
```

The matching `main.lua` returns a table of callbacks.

```lua
return {
    commands = {
        where = function(ctx)
            local e = ctx.editor
            if not e then
                scout.notify('Open a source file first.')
                return
            end
            scout.panel('Source location', ('%s at %d, %d'):format(e.path, e.line, e.column))
        end
    }
}
```

## API 1

Each callback runs in a fresh Lua VM. Loading `main.lua` creates the module for that invocation. Put side effects in handlers, and use `scout.get` and `scout.set` for persistent state. Top-level variables are recreated on each call.

- Use `api: 1`, a lowercase dotted ID such as `studio.todo-list`, `name`, `description` and a semantic `version`. Unknown properties and repeated permissions, commands or events are rejected.
- `commands` contains up to 24 objects with `id`, `title` and an optional `input` prompt. Implement each as `commands[id](ctx)`. When declared, input arrives as `ctx.input` with a limit of 4,096 bytes.
- `events` is an optional list of `open`, `save` and `debug_pause`. Declare a function in the module for each event you list. `open` follows the active source tab. `save` covers editor saves and reviewed changes to open tabs. A pause sends one event per stop.
- `activate(ctx)` and `deactivate(ctx)` are optional lifecycle handlers. Activation runs on enable, workspace load and configuration refresh. Deactivation is best effort on disable, replacement, workspace switch and normal shutdown. Persist important state as it changes.
- `settings` accepts up to 20 fields like `{"key":"warnings","label":"Flag TODOs","default":true}`. A default sets the type to boolean, finite number or string up to 1,024 bytes. The host supplies validated values in `ctx.settings`.
- Keys and command IDs start with a lowercase ASCII letter, followed by lowercase letters, digits, underscores or hyphens, up to 48 bytes. `constructor` and `prototype` are reserved.
- Every callback gets `ctx.event`, `ctx.settings` and `ctx.truncated`. Commands add `ctx.command`. `scout.api` is `1`. `scout.notify(message)` can display up to four single-line messages of 500 bytes per call.

| Permission | Data or operations |
| --- | --- |
| `editor.read` | `ctx.editor` on eligible open, save and command events. Fields are `path`, `content` including drafts, `selection`, `line` and `column`. Check for a missing editor. |
| `workspace.read` | During a user command, `scout.files()` lists snapshot paths and `scout.read(path)` returns saved text or `nil`. Check `ctx.truncated` for a partial snapshot. |
| `changes.propose` | Only during a user command. Call `scout.propose(path, fullText)` for each file. Requires editor or workspace read access. With only editor access you can propose changes to the active source. Workspace access also permits new source files. |
| `diagnostics` | Requires `editor.read`. Use `scout.diagnostic(line, severity, message)` with a valid one-based line and `error`, `warning` or `info`. Up to 80 issues per call. |
| `panel` | `scout.panel(title, body)` replaces the plugin's plain-text panel. Title up to 100 bytes, body up to 12,000 bytes. |
| `storage` | `scout.get(key)` reads a string or `nil`. `scout.set(key, value)` saves a string, or removes it for `nil`. Up to 64 keys and 32 KiB of values per folder and plugin. |
| `studio.extend` | Adds the declared, validated Studio contributions for the enabled folder. It grants no file or game access on its own. |
| `debug.observe` | Required for `debug_pause(ctx)`. `ctx.debug` contains only `resource`, `side` (`client` or `server`) and `line`. This API cannot inspect locals or control execution. |

Use workspace-relative paths with forward slashes. Source snapshots include UTF-8 Lua, JS, TS, Vue, HTML, CSS and SQL files up to 256 KiB each. Hidden paths, dependencies, build output, symlinks, parent traversal, paths outside the workspace and the temporary live probe are excluded. Workspace commands see at most 160 files and 2 MiB. A command can propose up to 16 files and 1 MiB in total. Scout compares the saved version again on apply and refuses conflicting changes. Inspect proposals before applying or running them.

## Isolation and testing

Each invocation runs in a separate, time-limited process with the Lua table, string, math and UTF-8 libraries and a limited base environment. It has no plugin API for the network, shell, OS, module loader, arbitrary file I/O, model access or direct writes. The host enforces a three-second deadline, about five million Lua instructions and a 16 MiB VM allocation limit. Worker output is bounded. Source files may still contain private information. Grant read access carefully.

Packages are limited to 256 KiB including a 128 KiB entry point. Scout supports 32 installed plugins and 12 enabled per folder. The registry is encrypted for the current Windows account and written atomically. The worker is an application-level sandbox. Other software running as your account can access your files.

After building the Windows app, run `npm.cmd run test:desktop` for the plugin workflow in a temporary profile. See [the live test guide](live-debugging.md#reproduce-the-desktop-test) to include real RedM, FXServer and local model inference.

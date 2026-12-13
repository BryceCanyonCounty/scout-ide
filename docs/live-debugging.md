# Debug a running RedM resource

Live Debug lets you pause a Lua task on FXServer or in the RedM client, inspect values and step through the selected script. For an offline recording you can replay backwards, use **Tools → Debug** and **Record Lua run** instead.

## Set up a local session

Use a **private development server on this PC**. Bind the server to loopback and keep other players out. Both attaching and detaching restart the resource, so state can reset and startup handlers can run again. Use a test copy of any database touched by your resource.

1. Open the server workspace containing `server.cfg` and `resources` in the Windows app. Open the saved Lua file you want to debug. Its resource must have a manifest and be running on this server.
2. Press **Ctrl+Shift+P** and choose **Show Live Debug**, or open **Tools → Live Debug**. Choose **Update Live Reload**. Scout installs or refreshes `resources/[scout]/scout-hmr`, pairs it to this installation and configures the companion in `server.cfg`. Keep the configuration private. If the server is managed outside Scout, restart it after updating.
3. Start the local server and choose **Enable for this server**. For an external server on this PC, run `set scout_live_debug 1` in its console. This is an explicit opt-in for this run. Regular Live Reload works with debugging off.
4. Choose **FXServer** for a server script. For a client script, join the private server through RedM on `127.0.0.1` and choose **RedM client**. A shared script can be exercised once per side. Only one loopback player is supported.
5. Click a line number or press **F9** on an executable statement. Choose **Attach to FXServer** or **Attach to RedM** and confirm the resource restart. Trigger the code path in the game if the statement doesn't run on startup.

Scout opens the paused line. The arrow points to the **next** statement. A local declared there becomes visible after that statement executes. Click a local to watch it across steps, or enter a variable name and select **Pin**. Click a watch to remove it. A watch displays **out of scope** if that name isn't in the current snapshot.

| Control | Action |
| --- | --- |
| F9 | Toggle the current line. Changes sync while attached. Clear all with **Clear breakpoints**. |
| Pause next | Stop at the next yieldable statement in this script. |
| F10 | Step over a call. |
| F11 | Step into a call in the selected script. |
| Shift+F11 | Step out to the caller in the selected script. |
| F5 | Continue from the current pause. |
| Shift+F5 | Detach and restart with the saved source. |

After detaching, choose **Disable debugging** or run `set scout_live_debug 0` in the external server console. Wait for the detach confirmation before shutting down. Keep debugging off on production servers.

## How the live session works

- The IDE verifies that the companion's running resource resolves to the open directory. It checks the saved source against disk, parses it, and compiles a copy containing Lua checkpoints. The authenticated Scout bridge listens on `127.0.0.1:47321`. Only the companion talks to it. The client uses Cfx events.
- The instrumented file briefly replaces the saved file while the companion restarts the resource. Scout records a Windows-encrypted recovery copy first, then restores the original bytes as soon as the probe reports ready. The loaded Lua task continues with the checkpoints. Avoid other writers, sync tools and deployment jobs during this brief window.
- Scout blocks saving, replacing, moving, deleting or undoing the attached file through its editor and review tools. If the buffer changes, detach, save and attach again. A change to that file on disk during loading is preserved. If recovery is needed, **Save original as a separate copy** exports the prior source beside it so you can compare the two.
- Only the task that hit a breakpoint waits. Other game tasks and players' timeouts continue. The IDE ends a pause after about 115 seconds. The probe also releases itself if it loses the companion heartbeat. Private-session checks, missing probes and disconnections can trigger a detach. If a restart is unconfirmed, restart the resource manually after checking the file.
- One saved UTF-8 Lua script can be attached at a time, up to 512 KiB, 5,000 statement checkpoints and 128 breakpoints. Use executable lines. Unsupported syntax, non-yieldable callbacks and scripts that exceed Lua's compiler limits can prevent a stop. The debugger preserves line numbers and supports Cfx backtick hashes.
- A pause can show 24 recent lexical names and 12 stack frames. Long strings and tables have short previews. Common secret-like names are masked, but other values may be sensitive. Use test data and review screenshots before sharing. Watches read the snapshot without evaluating expressions. A [plugin](plugins.md) with `debug.observe` receives only the resource name, side and line.

## Follow one player action

Enable the companion for a private session and load the matching revision of the generated resource. In Studio open **Why didn’t this work?** and choose the relevant request. Each relay includes a script name, revision, request ID, timestamp, stage, side and result code. The view retains up to 1,000 recent events in memory for the current workspace. Switching servers clears the replay. A filter changes what is displayed. **Ask Scout about this activity** uses the selected request, with up to 20 recent events.

For a shop, follow the selection and submission to the server. Verify the validation, journal, charge, grant, receipt, response and client reply. A rejected request can stop early. A request that reached the server without a recorded reply still needs a check of the wallet, bag and server record. Client events are observations from the test player. Check authoritative state on the server before retrying an uncertain payment. Source jumps require a matching revision.

For a placement, stand at the intended point, open the RedM console and enter `scout_mark`. Check the coordinates and timestamp in Scout. Use **Use live position** on the intended map object. This is a manual sample. Verify height and heading on re-entry.

## Exercise a purchase

The Windows checks below use throwaway directories. Point `SCOUT_MARIADB_BIN` to a portable MariaDB installation. The two market commands also need the private FXServer installation described below and a complete local oxmysql or Feather MySQL resource. The server obtains its license from the configured installation. Do not put credentials in the command line or commit them.

```powershell
$env:SCOUT_MARIADB_BIN = 'C:\path\to\mariadb-11.4.14-winx64\bin'
$env:SCOUT_E2E_OXMYSQL = 'C:\path\to\oxmysql'
$env:SCOUT_E2E_SERVER = 'C:\path\to\FreshServer'
npm.cmd run test:database
npm.cmd run test:market-server
npm.cmd run test:market-ui

# Rerun both checks with the separate Feather MySQL driver.
$env:SCOUT_E2E_DB_DRIVER = 'feather-mysql'
$env:SCOUT_E2E_FEATHER_MYSQL = 'C:\path\to\feather-mysql'
npm.cmd run test:market-server
npm.cmd run test:market-ui
Remove-Item Env:SCOUT_E2E_DB_DRIVER
```

- **Database** uses disposable MariaDB for SQL schema and parameter checks.
- **Market server** uses FXServer, the generated handler, the Market Kit test wallet and the selected driver. A test identity exercises duplicate requests, interrupted writes, recovery and restart. The generated database graph is checked with zero, one and two rows, quoted text, per-player updates, read failure and write failure. A separate custom action checks one-time approvals, denied and nested requests, and a failed item grant.
- **Market UI** adds the exported menu in headless Chromium and runs generated client Lua in an isolated FXServer fixture. Player input, game natives, NUI transport and client networking are simulated. Inspect `output/playwright/market-headless/evidence.json` and the screenshots. Compare wallet and inventory changes, request IDs, receipt count, stock and retry behavior.
- **Desktop with `--market`** checks the Windows app and the test server. Adding `--game --model --reconnect` also needs a real RedM client, local inference, an interactive desktop and a supervised exit between sessions. Only that path can check the actual in-game menu, focus, client reconnect and runtime cleanup together.

## Reproduce the desktop test

Use the [Windows contributor setup](../CONTRIBUTING.md), with WebView2, a working licensed RedM installation and Scout 1 already installed through Scout. Close Scout, RedM and any standalone local model process first. The harness needs ports 31179 for the temporary server, 47321 for the bridge and 47322 for inference.

Set `SCOUT_E2E_SERVER` to a local test installation with `cfx/FXServer.exe`, `server-data/server.cfg` containing a direct `sv_licenseKey` line, and these standard folders under `server-data/resources`.

- `[managers]/mapmanager`
- `[managers]/spawnmanager`
- `[gamemodes]/[maps]/redm-map-one`
- `[gamemodes]/basic-gamemode`

From the repository root, build the debug executable with embedded web assets and run the full workflow.

```powershell
npm.cmd run build
cargo build --locked --manifest-path src-tauri/Cargo.toml --bin scout-ide --features custom-protocol
$env:SCOUT_E2E_SERVER = 'C:\path\to\FreshServer'
npm.cmd run test:desktop -- --game --model
# With the MariaDB and oxmysql variables above, run the supervised market workflow.
npm.cmd run test:desktop -- --market --game --model --reconnect
```

The script uses the actual Windows UI, native plugin worker, loopback FXServer, installed game and local inference server. It installs the sample plugin, tests the approval and edit flow, steps on the server, joins RedM, asks Scout 1 for a one-line change and checks the proposed diff before applying it. It reloads the resource, verifies the new client output, steps in the game and checks the plugin's saved pause. An unexpected proposal fails the check. The model can generate a different response on another run.

The script creates a disposable Scout profile, copies the runtime and listed resources, uses the license only for the temporary server startup and removes the temporary workspace on exit. **Exit the test RedM client after the server shuts down.** RedM can retain the local address in its recent servers. Evidence and screenshots are in `output/playwright/desktop/game/`. Review them before sharing.

For a shorter run, omit both flags for plugin-only checks, or use `--server --model` to cover FXServer and local inference without launching RedM. `--game` includes `--server`. For native protocol checks alone, keep the same environment variable and run the following tests serially.

```powershell
cargo test --locked --manifest-path src-tauri/Cargo.toml --features verifier --lib -- --ignored --test-threads=1 live_server_breakpoints local_fxserver_runtime
```

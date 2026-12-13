# Security Policy

## Supported Versions

Security fixes are applied to the latest release on the `main` branch of `BryceCanyonCounty/scout-ide`.

## Security Design Principles
- **API keys are encrypted by Windows.** A cloud provider key (Anthropic, OpenAI, OpenRouter, Gemini or a custom endpoint) is saved in Windows Credential Manager, which encrypts it with DPAPI so only your Windows account on this computer can read it. If Credential Manager is full, the key is sealed the same way in a file under `%LOCALAPPDATA%\scout-ide\keys`. A key is never written in plain text to settings, logs, `localStorage` or git, and after you save it the key does not go back into the app's window. **Remove Key** in Settings → Models deletes it.
- **Logs stay on your computer.** Scout writes a log to `%LOCALAPPDATA%\scout-ide\logs` (at most five files of 2 MB) so you have something to attach to a bug report. It holds start and stop times, errors (from the app and its window), and a crash record if the app closes unexpectedly. It never holds API keys, prompts, chat text or file contents: long quoted text in an error is left out, and anything shaped like a key is hidden before a line is written. Nothing in it is sent anywhere.
- **Local first.** The RedLookup database, the Lua simulator, the RedM checker and the optional built-in model all run on your machine. The app goes online only to fetch updates, the built-in model, newer RedLookup data, map tiles, and a cloud model you chose to set up.
- **Scout stays inside your folder.** Every path the model asks to read or write is resolved against the folder you opened. Paths that leave it (including through `..`, absolute paths, links and junctions) are refused, and so are writes into `.git`.
- **Every edit can be undone.** Before Scout or Replace in Files changes a file, an exact copy of the original bytes is kept, so the change can be reviewed and put back in one click.
- **Live debugging is opt-in.** Use a private local server, keep the companion token in `server.cfg` private and leave `scout_live_debug` off on production servers. The [debugger](docs/live-debugging.md) briefly stages instrumented Lua during a resource restart and keeps a Windows-encrypted recovery journal. Visible variables may contain sensitive values despite name-based masking.
- **Plugin permissions are per workspace.** [Local plugin packages](docs/plugins.md) are unsigned and install disabled. Scout binds approval to the package fingerprint and workspace, runs each callback in a limited Lua worker, and requires review before writing proposed changes. Read permissions can expose source code and drafts to the plugin. Review the author and source before enabling a package.
- **The simulator is a sandbox.** Scripts run in a Lua VM without `io`, `package` or `debug`, with a cut-down `os`, and with limits on time, memory and output. A script that will not stop is cut off.
- **The main window has a strict Content Security Policy.** It runs only the app's own scripts (no `eval`), talks only to the app itself, and loads pictures only from the app, the map tile servers, redlookup.com and GitHub. A page that slipped markup into the window still could not run code or send your data anywhere.
- **The Interface preview is isolated.** Your interface page is served from its own address (`scout-preview`), with its own relaxed rules so inline scripts, styles and CDN links work as they do in the game. It runs in an iframe with `sandbox="allow-scripts"` only, so it cannot reach the app. It can load only the files in its own resource folder, and nothing outside the folder you opened.
- **Releases never ship secrets.** Packaging leaves out `.env` files, `.git`, `.scout` and other private folders, and the audit lists what was left out.
- **Updates are signed.** Installed copies only accept updates signed with the project's key.

## Known Limitations
- Windows encryption protects saved keys from other Windows accounts and other computers. It does not protect them from programs running under your own Windows account, which can ask Windows to decrypt them. Remove a key you no longer use.
- The main window's policy allows inline styles (`style-src 'unsafe-inline'`), because the editor, the map and Vue set styles directly on elements. Scripts are not allowed inline.
- The Interface preview runs your page under relaxed rules, as the game does: it can load scripts from any web address it links to. Only preview pages you trust, as you would only run resources you trust on your server.
- The policy applies to the installed app. `npm run tauri dev` loads the page from the Vite dev server, where Tauri does not apply it.
- A script stuck inside a single built-in Lua call (for example a text pattern that backtracks for minutes) cannot be interrupted. The simulator stops waiting and reports it; the stuck work ends when the app closes.

## Reporting a Vulnerability
Use [GitHub private vulnerability reporting](https://github.com/BryceCanyonCounty/scout-ide/security/advisories/new) when it is available. If GitHub does not offer the reporting form, contact a BCC Scripts maintainer privately through the [official Discord](https://discord.gg/bNDpwruqwX). Keep vulnerability details out of issues and public Discord channels.

Include the Scout version or commit, the affected feature, reproduction steps, and the impact you observed. Redact credentials and private server information.

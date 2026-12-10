# Security Policy

## Supported Versions

Security fixes are applied to the latest release on the `main` branch of `BryceCanyonCounty/scout-ide`.

## Security Design Principles
- **API keys stay in memory only.** Cloud provider keys (Anthropic, OpenAI, OpenRouter, Gemini, custom endpoints) are never written to disk, logs or `localStorage`.
- **Local first.** The RedLookup database, the Lua simulator, the RedM checker and the optional built-in model all run on your machine. The app goes online only to fetch updates, the built-in model, newer RedLookup data, map tiles, and a cloud model you chose to set up.
- **Scout stays inside your folder.** Every path the model asks to read or write is resolved against the folder you opened. Paths that leave it (including through `..`, absolute paths, links and junctions) are refused, and so are writes into `.git`.
- **Every edit can be undone.** Before Scout or Replace in Files changes a file, an exact copy of the original bytes is kept, so the change can be reviewed and put back in one click.
- **The simulator is a sandbox.** Scripts run in a Lua VM without `io`, `package` or `debug`, with a cut-down `os`, and with limits on time, memory and output. A script that will not stop is cut off.
- **The Interface preview is isolated.** It runs in an iframe with `sandbox="allow-scripts"` only, so the previewed page cannot reach the app or your files.
- **Releases never ship secrets.** Packaging leaves out `.env` files, `.git`, `.scout` and other private folders, and the audit lists what was left out.
- **Updates are signed.** Installed copies only accept updates signed with the project's key.

## Known Limitations
- The main window does not yet set a Content Security Policy. Text from your files is always inserted as text, never as markup, but a policy would add a second line of defence. It needs the Interface preview moved to its own origin first.
- A script stuck inside a single built-in Lua call (for example a text pattern that backtracks for minutes) cannot be interrupted. The simulator stops waiting and reports it; the stuck work ends when the app closes.

## Reporting a Vulnerability
Use [GitHub private vulnerability reporting](https://github.com/BryceCanyonCounty/scout-ide/security/advisories/new) when it is available. If GitHub does not offer the reporting form, contact a BCC Scripts maintainer privately through the [official Discord](https://discord.gg/bNDpwruqwX). Keep vulnerability details out of issues and public Discord channels.

Include the Scout version or commit, the affected feature, reproduction steps, and the impact you observed. Redact credentials and private server information.

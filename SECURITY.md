# Security policy

## Reporting a Vulnerability
Use [GitHub private vulnerability reporting](https://github.com/BryceCanyonCounty/scout-ide/security/advisories/new) when it is available. If GitHub does not offer the reporting form, contact a BCC Scripts maintainer privately through the [official Discord](https://discord.gg/bNDpwruqwX). Keep vulnerability details out of issues and public Discord channels.

Include the Scout version or commit, the affected feature, reproduction steps, and the impact you observed. Redact credentials and private server information.

## Supported versions

Report the exact version or commit. Security fixes target the current source on `main`. Older builds and local modifications may require an upgrade.

## Before sharing diagnostics

Use **Settings → Updates → Copy support report** and review the text before posting. If more detail is needed, copy only the relevant error from `%LOCALAPPDATA%\scout-ide\logs`. Scout limits log size and masks common key patterns. Redaction can miss unusual formats, personal paths, server names and data embedded in errors. Keep full logs, chat exports, traces, crash files and player records private.

If a credential was posted publicly, revoke or rotate it with the provider immediately. Remove the exposed content and privately notify the maintainers with the location and time. Omit the original value.

## Where your data goes

| Feature | What to consider |
| --- | --- |
| Local tools | Lua simulation, cached reference searches and installed local inference run on your computer. Review saved conversations and drafts on shared computers. See [workspace history](docs/workbench.md). |
| Downloads | Updates and model installation contact GitHub or Hugging Face. Reference downloads contact RedLookup. Map tiles and remote images contact their hosts. |
| Cloud AI | The selected provider receives prompts and included context. Inspect attachments, code and diagnostics before sending. Use a trusted endpoint. |
| Saved provider keys | Scout uses Windows Credential Manager or a Windows-encrypted fallback under `%LOCALAPPDATA%\scout-ide\keys`. Programs running as your Windows user may access saved credentials. Use **Remove Key** in Settings → Models and revoke unused keys with the provider. |
| Preview and plugins | Previewed pages can execute scripts and contact external hosts. A plugin with read access may see private source and drafts. Review the code and permissions first. |
| Live sessions | A server restart can run resource code and change saved state. Use a private development server with backups and disposable accounts. Keep `server.cfg`, pairing tokens and debug snapshots private. |

## Trust boundaries

- **Local AI.** Scout starts the built-in server on IPv4 loopback with same-origin CORS, the web UI and slot monitoring disabled, and a fresh bearer key per launch. Native chat and inline completion supply the key. Health checks remain public on loopback. Treat software that can inspect Scout or its child process as trusted. External model servers have their own access controls.
- **Project changes.** Review AI and plugin proposals before applying them. Scout checks workspace paths and keeps history for supported edits. Use version control and backups for independent recovery. Undo cannot reverse live server effects.
- **Simulation.** The Lua environment restricts libraries, time, memory and output. A long built-in operation can outlast the timeout. Avoid running untrusted resources on your development machine.
- **Interface preview.** The installed app [restricts script and network sources](src-tauri/tauri.conf.json). The preview uses a separate origin and sandboxed frame with more permissive rules for game UI. Development builds use Vite and have different protections.
- **Extensions.** [Local Lua plugins](docs/plugins.md) are unsigned and start disabled. Scout scopes grants to the workspace and package fingerprint. Review requested access again after changes.
- **Debugging.** [Live Debug](docs/live-debugging.md) temporarily stages instrumented Lua and uses a recovery journal. Leave it disabled on production servers. Name-based masking may miss sensitive values.
- **Distribution.** Inspect the ZIP inventory and actual contents before sharing. A secret embedded in ordinary Lua or configuration files can survive exclusions. Use [official releases](https://github.com/BryceCanyonCounty/scout-ide/releases) and check the Windows signature. The built-in updater verifies a separate project signature.

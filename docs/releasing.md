# Release Scout for Windows

## Before the first signed beta

1. Complete [Microsoft Artifact Signing setup](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) and create a public trust certificate profile. Grant the signing identity the Certificate Profile Signer role on this profile. Configure Entra federated login for `repo:BryceCanyonCounty/scout-ide:environment:windows-beta`. Restrict the GitHub environment to approved release tags and require review.
2. Set environment variables `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `SIGNING_ENDPOINT`, `SIGNING_ACCOUNT`, `SIGNING_PROFILE` and `SIGNING_PUBLISHER`. Use the certificate's publisher name. See [signing integrations](https://learn.microsoft.com/en-us/azure/artifact-signing/how-to-signing-integrations).
3. Back up `TAURI_SIGNING_PRIVATE_KEY` and its optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` securely. Keep the matching public key in `src-tauri/tauri.conf.json`. This signature lets Scout authenticate updates independently of Windows publisher trust. Set a separate `SCOUT_SYMBOLS_KEY` secret with 32 random bytes encoded as base64. Never put secrets in a PR or terminal transcript.
4. Rehearse locally with `npm ci`, `npm run build`, `npm run tauri -- build --no-sign --bundles nsis,msi -- --locked --features custom-protocol` and `./scripts/release/check-package.ps1`. Keep unsigned builds private.

## Release gates

1. Run `npm run version:check` after `npm run version:set 0.2.0`. Review the [notes](releases/0.2.0.md), licenses, reference service permissions, branding, historical data and repository visibility with the owner before public access.
2. After approval and green checks, merge the version change. Only tag the approved main commit. The [release workflow](../.github/workflows/release.yml) reruns CI and builds a draft prerelease for `v0.2.0`. Inspect both installers, both updater signatures, checksums, the editable bakery ZIP and `latest.json`. Save the encrypted symbols artifact privately before it expires in 14 days.
3. On clean Windows 10 and 11 x64 VMs, check the publisher on the installer and installed app, launch, open the bakery and export it. Check offline launch, uninstall and reinstall. Repeat with a previous installation and a backed-up workspace, using the same installer format. Confirm settings and files survive. Exercise the signed update from an older test build before announcing it. Keep the draft private if any gate fails.
4. With separate owner approval for visibility and publication, publish the prerelease in the same repo. Run `npm run release:verify -- --published` without credentials. Copy the verified `latest.json` unchanged to `channels/beta.json` in a separate PR and run `npm run release:verify -- --candidate`. After merge run `npm run release:verify` against the live channel. GitHub's [latest release endpoint](https://docs.github.com/en/rest/releases/releases#get-the-latest-release) skips prereleases. Existing 0.1.0 users should install the beta manually.
5. If an update fails, pause distribution and restore the previous verified manifest or remove the first feed. This stops new offers. Ship a higher fixed version for users already upgraded. Retain backups for manual recovery.

For merge rules and public launch settings, see [GitHub repository settings](repository-settings.md).

## Reading a crash record

When Scout IDE panics it writes the message, the file and line, and a backtrace to `%LOCALAPPDATA%\scout-ide\logs\scout-ide.log`. Installed copies have no symbol file, so each frame is listed as a module and an offset into it, such as `scout-ide.exe+0x1a2b3c`. On a trusted machine with the matching symbols key, run `node scripts/release/symbols.mjs unpack scout-symbols.bin scout_ide.pdb` and then `.\scripts\read-crash.ps1 -Pdb .\scout_ide.pdb -Log .\scout-ide.log`. It prints the function, file and line of each frame of the last crash record in the log, using `dbghelp.dll` from Windows. The first few frames are the crash handler itself; the frame after `core::panicking` is where the panic happened.

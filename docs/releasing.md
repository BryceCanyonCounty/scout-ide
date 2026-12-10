# Release Scout for Windows

The [release workflow](../.github/workflows/release.yml) builds an x64 NSIS setup executable and MSI and uploads them to a draft GitHub release. Tauri updater signing verifies the artifacts used for automatic updates.

## Prepare and publish

1. Run `npm.cmd run version:set 0.2.0` with the intended version. This updates the npm, Cargo, and Tauri versions together. Run `npm.cmd run version:check` and merge the version change to `main`.
2. Tag the version commit as `v0.2.0` and push the tag. The release workflow runs the Windows checks and packages the installers.
3. Review the draft release. Make sure it contains the `.exe`, `.msi`, `latest.json` updater manifest, and `scout-ide-<version>-symbols.zip`. Write release notes that explain what changed for RedM developers.
4. Install a draft artifact on a test machine. Confirm it launches and can open a small RedM resource. Before relying on auto-updates, test an upgrade from the previous installer against the configured update endpoint.
5. Publish the draft when the artifacts and notes are ready.

## Updater configuration

The workflow needs `TAURI_SIGNING_PRIVATE_KEY` and, if the key is password-protected, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` as repository secrets. The matching public key is in [`src-tauri/tauri.conf.json`](../src-tauri/tauri.conf.json). Keep the existing private key backed up because installed copies trust updates signed with that key.

The app reads `releases/latest/download/latest.json` without GitHub authentication. A repository that is private, or a release that remains a draft, cannot serve updates to stock installations through that URL. Verify both the updater manifest and its referenced asset can be downloaded without a GitHub session before announcing automatic updates. To keep the source private while distributing updates, configure an accessible [Tauri updater endpoint](https://v2.tauri.app/plugin/updater/#server-support).

To build local installers, use a Developer PowerShell with the matching signing key available to Tauri:

```powershell
npm.cmd ci
npm.cmd run tauri build -- --bundles nsis,msi -- --features custom-protocol
```

For normal development, run `.\dev.ps1` without a signing key.

For merge rules and public launch settings, see [GitHub repository settings](repository-settings.md).

## Reading a crash record

When Scout IDE panics it writes the message, the file and line, and a backtrace to `%LOCALAPPDATA%\scout-ide\logs\scout-ide.log`. Installed copies have no symbol file, so each frame is listed as a module and an offset into it, such as `scout-ide.exe+0x1a2b3c`. To read the `scout-ide.exe` frames, unzip `scout_ide.pdb` from that version's `scout-ide-<version>-symbols.zip` release asset, and run `.\scripts\read-crash.ps1 -Pdb .\scout_ide.pdb -Log .\scout-ide.log`. It prints the function, file and line of each frame of the last crash record in the log, using `dbghelp.dll` from Windows. The first few frames are the crash handler itself; the frame after `core::panicking` is where the panic happened.

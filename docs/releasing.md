# Release Scout for Windows

## Activate protected builds

The [Windows workflow](../.github/workflows/release.yml) runs checks for each main push. PRs use the same checks without signing. After the repository is public, activate [the main and tag rulesets](repository-settings.md) before accepting pushes. A push made before protection needs a new protected push. Changing visibility or importing a ruleset alone does not trigger a build.

The signing job requires successful checks and GitHub's protected-ref flag. The flag can indicate any applicable rule. Verify the complete ruleset, including PRs, up-to-date checks, no bypass and blocked force pushes. Treat edits to workflows, scripts and dependencies as changes to signing authority.

Azure trusts the following exact GitHub OIDC subject, with issuer `https://token.actions.githubusercontent.com` and audience `api://AzureADTokenExchange`. The ordered custom claim keys are `repo`, `repository_visibility`, `ref`, `workflow_ref` and `event_name`.

```text
repo:BryceCanyonCounty@114133968/scout-ide@1489377641:repository_visibility:public:ref:refs/heads/main:workflow_ref:BryceCanyonCounty/scout-ide/.github/workflows/release.yml@refs/heads/main:event_name:push
```

GitHub enforces branch protection. Azure cannot check that flag in this subject. If protection must be disabled, remove the managed identity's main federated credential first. Recheck federation after repository renames, transfers or workflow moves. On private `main`, a manual dispatch checks the identity format by default. An owner-requested `sign_candidate` run requires a separate, short-lived federation for the same repository and workflow with `repository_visibility:private` and `event_name:workflow_dispatch`. Verify the exact main commit first. Remove that credential immediately after the run. Private candidates run checks again and omit the channel manifest. They expire from Actions after one day.

Use a dedicated managed identity with the [Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) Certificate Profile Signer role scoped to the public trust profile. Repository variables are `AZURE_CLIENT_ID`, `AZURE_TENANT_ID`, `AZURE_SUBSCRIPTION_ID`, `SIGNING_ENDPOINT`, `SIGNING_ACCOUNT`, `SIGNING_PROFILE` and `SIGNING_PUBLISHER`. Keep a secure backup of the matching updater secret `TAURI_SIGNING_PRIVATE_KEY` and optional `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

## From a main build to an update

The compiler wraps each executable's random AES key with RSA-OAEP (SHA-256) before setting the job output. Only the unwrap step receives the matching private key. Keep this pair separate from publisher, updater and symbol recovery keys. To provision or rotate it, wait for active builds to finish, generate a fresh 3072-bit RSA pair and set the repository variable `TRANSFER_PUBLIC_KEY` (SPKI PEM) and Actions secret `TRANSFER_PRIVATE_KEY` (PKCS#8 PEM) together. Use standard input for the secret. Rebuild any pending transfers after rotation. Never pass plaintext decryption keys through job outputs.

Checks and release compilation start together on main. Rust dependencies for the optimized build use a separate cache. The compiler has read-only access and no signing permissions. For a signing run it transfers a sealed executable and separately encrypted crash symbols in a one-day artifact. The signing job requires both jobs to succeed and downloads the specific artifact by ID. If the transfer expires, rerun the whole workflow. A private push alone warms the release cache without requesting a signature.

1. Run `npm run version:check` after `npm run version:set 0.2.0`. Review [notes](releases/0.2.0.md), licenses, reference permissions, branding, history and existing artifacts before public access. Expire or remove private candidates before making the repository public.
2. Each eligible main build archives signed installers, updater signatures, checksums and the update manifest for 14 days. Anyone with repo read access can download these artifacts. Save the separate encrypted symbol archive before expiry. No update is announced at this stage.
3. After approval, AndrewR3K pushes a matching version tag on the reviewed main tip. The tag job waits for that exact main run, checks the signatures and archive again and creates a draft prerelease. It cannot sign. If artifacts have expired, rerun the matching protected main build while GitHub permits it and retry the tag job. Never move a release tag.
4. On clean Windows 10 and 11 x64 VMs check install, publisher, launch, bakery export, offline launch, uninstall, reinstall and upgrade from a previous build. Confirm workspace and settings survive. Test signed updates before announcement.
5. From a clean checkout of that commit, use PowerShell 7.4+, Node 22, GitHub CLI as AndrewR3K and 7-Zip. Run `./scripts/release/approve.ps1 -Tag v0.2.0 -WhatIf` to verify the draft locally. Supply `-SevenZip` with the executable path if needed. **Removing `-WhatIf` publishes the prerelease** and opens a separate channel PR after anonymous verification. If propagation is slow, retry with the same tag. Keep main at the release commit until this step finishes.
6. Review and merge that PR to distribute the update. CI checks the candidate and the public feed after merge. Existing 0.1.0 users should install the beta manually. To pause distribution remove `channels/beta.json` via PR. Release a higher fixed version for upgraded users.

## Signed installer rehearsal

On main, dispatch **Signed installer smoke** with the numeric run ID from a successful signed Windows build of the current app version. Run before its artifacts expire. The two disposable hosted runners use the same signed archive and independently verify publisher and timestamps, install to a path with spaces and an accent, start Scout and WebView2, uninstall and repeat. Each checks a copy of the [River Bakery example](../examples/river-bakery) and a marker in the user profile after removal. Neither job has signing access.

These are Windows Server checks. Also exercise the clean desktop matrix above with the exact release candidate. On each OS and installer type, start from a fresh snapshot. Record OS build, installer digest, install scope, first launch, offline relaunch, saved setting, project digest, upgrade and uninstall outcomes. Check model interruption and rollback in a separate profile. Keep evidence outside the repository. A same-version reinstall does not verify an upgrade.

## Reading a crash record

Save a password-protected backup of the Windows current-user Personal certificate named **Scout IDE crash symbol recovery** including the private key before moving machines. The repository contains only its public encryption key. Each build uses a fresh AES-256-GCM key wrapped with RSA-OAEP-SHA256. Use the matching commit and certificate to recover symbols locally.

```powershell
./scripts/release/restore-symbols.ps1 -Archive scout-symbols.bin -Destination scout_ide.pdb
./scripts/read-crash.ps1 -Pdb ./scout_ide.pdb -Log ./scout-ide.log
```

Panic logs are under `%LOCALAPPDATA%\scout-ide\logs`. Keep plaintext symbols, logs and recovery material out of Git.

# Scout IDE 0.2.1 beta

Use Windows 10 or 11 x64 with WebView2. Get the **0.2.1 beta** from [Scout releases](https://github.com/BryceCanyonCounty/scout-ide/releases). Choose the setup EXE for your Windows account or the MSI for a managed installation. Use the same format for upgrades. Back up existing work first.

## Before you install

| Task | What to plan for |
| --- | --- |
| First shop | A Windows x64 PC, WebView2 and a writable local folder. Start with a window of at least 1024 × 680 logical pixels. You can skip the AI download, game, Git and server setup. |
| Local AI | Reserve at least 4 GB of free disk for Studio v5, plus room for projects and any previous model you keep for rollback. Start with 16 GB of system RAM if you plan to run other tools alongside Scout. This is a planning recommendation. Minimum RAM and CPU performance have not been measured across PCs. |
| In-game tests | Use a separate test server and a compatible RedM client. Leave memory available for the game. Stop the model in Settings if the game slows down. |

The signed installers include Scout. You don't need Node, Rust or Visual Studio to use them. If you're upgrading from 0.1.0, download the beta installer manually. Check the publisher in Windows before continuing. If Windows reports an invalid signature, stop and report the download source.

**Optional local AI** requires the [Microsoft Visual C++ v14 x64 Redistributable](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/). If Settings → Models reports missing runtime files, use **Get Visual C++ from Microsoft**. Run the downloaded installer, verify Microsoft Corporation as the publisher and choose Install or Repair. Restart Windows if prompted. Select **Check again** and start the model. You can keep the existing model download.

## Known limitations

- The beta targets Windows x64. Clean Windows desktop coverage is still being expanded. macOS, Linux and native ARM64 installers are outside this beta.
- The bakery uses a simulated wallet and bag. Passing both buyers says nothing about your server's permissions, database or inventory configuration.
- A first reference download, model installation and update check require network access. Existing local projects can be opened offline. Remote map tiles and images may be missing.
- Scout remembers [Plan, Build or Auto](workbench.md) for each workspace. Build asks you to review edits. Auto can save checked changes immediately. Review changed files and test on a copy. Use **History → File changes** to compare a checkpoint with the current file.
- A signed beta build can precede the update feed. If you see no update, compare your version with the published releases before troubleshooting.

## Your first ten minutes

1. Choose **Create something**, enter `river-bakery`, choose **Shop**, keep **Standalone** and select **Design in Studio**. To start from the finished shop, follow the [River Bakery example instructions](../examples/README.md).
2. Choose **Try a purchase** for Bread. A simulated buyer should go from $5 to $0 with one loaf in their bag. **Try $1 short** should leave them with $4 and no loaf. Change the price, then rerun both tests.
3. **Review and save**, inspect the proposed files and save to a new folder. Reopen it with **Change a script**. To share the runtime files, use **Check for Problems** and **Create Zip** in the release pane. See the [bakery walkthrough](first-resource.md).

![Two simulation results. The first buyer paid five dollars and received bread. The second kept four dollars and received nothing.](media/receipts.webp)

A **sample** shows an example reply. A **local simulation** runs generated Lua with temporary accounts. A **live test** uses a connected game and server and can change saved state. Standalone keeps its own wallet and bag even in game. Start on a private test server with disposable accounts.

## Compatibility and recovery

| Area | What has been exercised |
| --- | --- |
| Standalone | Desktop simulation, design round trip and ZIP export without a server or AI |
| Market Kit | RedM build 1491, local FXServer, test wallet, oxmysql 2.10.1 and MariaDB 11.4.14 |
| Database adapters | Server fixtures with oxmysql 2.9.1 and 2.10.1 and feather-mysql 0.3.2 |
| VORP, RSG, BCC and Feather Shops | Simulated contracts. Verify your own framework, inventory and versions on a private server before deployment. |

- **Reference missing** — Press Ctrl+K and choose **Download reference**. The first load needs redlookup.com or a local data folder in Settings. Searches stay local. Refresh failure preserves the last working index.
- **Local model access** — Start Scout 1 from Scout. Chat and inline suggestions authenticate automatically. Other apps cannot reuse the built-in model as an open API. If access checks fail, stop the model and reinstall the runtime from Settings → Models.
- **AI unavailable** — All steps above work without AI. Allow at least 4 GB of free disk for the optional Studio v5 model. Retry an interrupted download in Settings → Models. Stop the local model before switching versions. Close heavy applications if memory is low. Check the proposed diff and run the Lua checks before applying. The model can misunderstand an edit.
- **Server disconnected** — Check the selected server folder, license, free ports and companion version. Start FXServer, wait for the server connection, then launch RedM. See [live debugging](live-debugging.md). Review the original receipt before making another purchase after a timeout.
- **Something went wrong** — Stop editing, back up the folder and use Undo save or the relevant checkpoint. If the files changed elsewhere, compare the versions before restoring.

## Privacy and help

Local inference and simulation run on your PC. Model installation contacts Hugging Face and GitHub. Update checks contact GitHub. Reference downloads fetch whole datasets, including Cfx example details. Remote images and map tiles contact their hosts. A selected cloud provider receives prompts and included context. Only approve trusted plugins and check their permissions. Previewing external pages and running server resources can contact other services.

In Settings → Updates review **Copy support report**. It contains five lines with the version, platform and service states. Paste it with steps and expected and actual behavior into a [bug report](https://github.com/BryceCanyonCounty/scout-ide/issues/new/choose). Omit project files, personal paths, raw logs, keys and player details. Use [private security reporting](../SECURITY.md#reporting-a-vulnerability) for sensitive issues.

### If Scout closes unexpectedly

1. Record the local time, the last action and whether the problem repeats with the bakery example. Keep your original project backed up. If recovery opens, inspect drafts before saving over files.
2. If Scout won't start, include the installer filename and Windows version instead of the support report. Keep the original log in `%LOCALAPPDATA%\scout-ide\logs` on your PC.
3. Report only the smallest reproducible example. Never attach a crash dump, complete log, chat history or server configuration to an issue or community chat. For sensitive failures, follow the security policy.

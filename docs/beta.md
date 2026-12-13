# Scout IDE 0.2.0 beta

Use Windows 10 or 11 x64 with WebView2. When published, get the **0.2.0 beta** from [Scout releases](https://github.com/BryceCanyonCounty/scout-ide/releases). Choose the setup EXE for your Windows account or the MSI for a managed installation. Use the same format for upgrades. Back up existing work first.

## Your first ten minutes

1. Choose **Create something**, enter `river-bakery`, choose **Shop**, keep **Standalone** and select **Design in Studio**. You can also extract `river-bakery-0.2.0.zip` from the release and open the folder containing `fxmanifest.lua`. Keep its hidden `.scout` folder for editing.
2. Choose **Try a purchase** for Bread. A simulated buyer should go from $5 to $0 with one loaf in their bag. **Try $1 short** should leave them with $4 and no loaf. Change the price, then rerun both tests.
3. **Review and save**, inspect the proposed files and save to a new folder. Reopen it with **Change a script**. To share the runtime files, use **Check for Problems** and **Create Zip** in the release pane. See the [bakery walkthrough](first-resource.md).

A **sample** shows an example reply. A **local simulation** runs generated Lua with temporary accounts. A **live test** uses a connected game and server and can change saved state. Standalone keeps its own wallet and bag even in game. Start on a private test server with disposable accounts.

## Compatibility and recovery

| Area | What has been exercised |
| --- | --- |
| Standalone | Desktop simulation, design round trip and ZIP export without a server or AI |
| Market Kit | RedM build 1491, local FXServer, test wallet, oxmysql 2.10.1 and MariaDB 11.4.14 |
| Database adapters | Server fixtures with oxmysql 2.9.1 and 2.10.1 and feather-mysql 0.3.2 |
| VORP, RSG, BCC and Feather Shops | Simulated contracts. Verify your own framework, inventory and versions on a private server before deployment. |

- **Reference missing** — Press Ctrl+K and choose **Download reference**. The first load needs redlookup.com or a local data folder in Settings. Searches stay local. Refresh failure preserves the last working index.
- **AI unavailable** — All steps above work without AI. Allow at least 4 GB of free disk for the optional Studio v5 model. Retry an interrupted download in Settings → Models. Stop the local model before switching versions. Close heavy applications if memory is low. Check the proposed diff and run the Lua checks before applying. The model can misunderstand an edit.
- **Server disconnected** — Check the selected server folder, license, free ports and companion version. Start FXServer, wait for the server connection, then launch RedM. See [live debugging](live-debugging.md). Review the original receipt before making another purchase after a timeout.
- **Something went wrong** — Stop editing, back up the folder and use Undo save or the relevant checkpoint. If the files changed elsewhere, compare the versions before restoring.

## Privacy and help

Local inference and simulation run on your PC. Model installation contacts Hugging Face and GitHub. Update checks contact GitHub. Reference downloads fetch whole datasets, including Cfx example details. Remote images and map tiles contact their hosts. A selected cloud provider receives prompts and included context. Only approve trusted plugins and check their permissions. Previewing external pages and running server resources can contact other services.

In Settings → Updates review **Copy support report**. It contains five lines with the version, platform and service states. Paste it with steps and expected and actual behavior into a [bug report](https://github.com/BryceCanyonCounty/scout-ide/issues/new/choose). Omit project files, personal paths, raw logs, keys and player details. Use [private security reporting](../SECURITY.md#reporting-a-vulnerability) for sensitive issues.

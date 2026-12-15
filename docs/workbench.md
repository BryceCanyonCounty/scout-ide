# Scout workbench

Open a workspace in the Windows app. Press **Ctrl+Shift+P** to find commands. Try **Compact Layout**, **Code Layout**, **Debug Layout**, **Scout Layout**, or **Swap Side Panels**.

## Work on a Lua resource

The desktop editor starts the local Lua Language Server (LuaLS) when you open a Lua file in a workspace. The main editor, split pane and Studio disk editor use its classifications for functions, parameters, globals, fields and annotated types. After a short typing pause, Scout sends your unsaved buffer to the same local process used for references and rename. Browser sessions and desktop sessions without a compatible server keep the built-in syntax colors.

1. Use **Show Symbols** to search indexed functions, events, SQL and native calls. The index uses source patterns, manifest metadata and a local cache. It skips files over 300,000 bytes. Changes in the workspace refresh the index. If a dirty file also changes on disk, Scout asks which version to keep.
2. Place the cursor on an identifier for **Find Lua References**. Save all files before **Rename Lua Symbol**. Scout looks for Lua Language Server at `SCOUT_LUA_LS`, on `PATH`, then in installed VS Code extensions. Set the environment variable to the absolute executable path outside your workspace and restart Scout to override discovery.
3. Review the changes. Clear a checkbox to omit a hunk. **Check selected Lua** tests the selected result before **Apply** writes files. After a partial rename, check for remaining uses of the old name. A file that changed since the preview needs a fresh review.
4. Click a line number or press **F9**. Use **Show Debug** and **Record Lua run** to capture up to 1,024 line events and their locals in the simulator. Step, go back, or jump to the next breakpoint. To pause the actual resource, open **Show Live Debug** and follow [the live debugging guide](live-debugging.md).
5. **Open or Restart Terminal** starts PowerShell in the workspace as your Windows user. Restarting ends the previous shell. **Show Activity** displays recent workbench activity.

## Test the script you have open

When you press **F5** in a code tab, Scout resolves the resource manifest and loads shared scripts with the client and server in their declared order. Inspect the listed files, unsaved buffers and skipped capabilities. A script that loaded can still fail when an event or callback fires. Use a named action check for the behavior you expect. A paused live session uses F5 to continue.

In a [connected Studio activity](studio.md), F5 runs the selected case on the generated design with simulated services. Run the saved cases on every product and repeat after changes. A successful case applies only to the tested revision, product and situation.

### Follow a menu message

You can repeat this exercise with a copy of the [Orchard fixture](../scripts/fixtures/orchard). It quotes the price of bread and has an intentional typo in the client request. It never transfers money or an item.

1. Open `button.lua` and press **F5**. In **What ran**, choose **client · nui buy**. Add the menu field `item` with the text value `bread`. Choose **Try action**.
2. The client sends `orchard:byu`. Choose **Follow on server** to see the missing receiver. The server file registers `orchard:buy`.
3. Select the buy callback again. Set **Expected result** to **Send to server** and **Expected name** to `orchard:buy`. Check the argument `bread` and set **Times** to 1. Name and save the test. Use sample values. Saved tests are local to this device and script.
4. **Run check** shows the mismatch. Use **Review event fix** to inspect a proposal. The built-in repair requires a single literal sender and matching receiver. It checks the proposed client callback, then dispatches its actual payload in a separate simulated server. Inspect the proposed line before applying it.
5. Rerun the saved test after reopening. Select **Follow on server** and then **Follow on client**. Look for a price of 5 in the returned menu message. Only events after the action began count as its effects. A real server or player interface still needs a separate test.

**Earlier runs** keeps the script name, time and revision with a result. If you switch files or edit a dependency, recheck before relying on that result. Reopen a code tab to restore that resource’s panel choices. Studio temporarily maximizes its own editor.

## Review Scout's work

Scout scopes drafts and evidence to the selected resource. Open the context details to check the active file, manifest order, related events, framework references, visual selection and recent errors. Remove evidence you do not want to attach. Check provider settings before sharing project details. The optional local training example export requires a separate review and does not upload the file.

**Plan** is read-only. **Build** can prepare edits. The focused tool list depends on the request. Scout can discover other tools, or you can expose the full list. Watch for failed tool calls and inspect the proposal even when Scout sounds confident. A simulated file load does not demonstrate that an order succeeded. Open the structured observations for inputs and output.

Try asking “Change bread to $3 everywhere. Leave coffee the same.” For a recognized quote, Scout checks the display and reply, then changes a temporary setting to check the link. For “Exactly $5 gets rejected” look for the $4, $5 and $6 results with the same quote. These guided checks use local operations where the script shape is recognized. They do not measure the language model's general accuracy. See the [evaluation record](evaluation/README.md).

Choose a mode in the message box. **Plan** leaves files unchanged. **Build** opens the proposed changes for review so you can apply or discard them. **Auto** saves the full batch after Lua checks and any applicable F5 expectation pass. Failed checks, unsaved conflicts and stale files stop the write. Scout remembers your selection on this device for each workspace folder, including Auto. Switching scripts or reopening the folder keeps that choice. A new workspace starts in Build. Live actions still need their usual permissions.

Use **See Changes** or **Undo** on a file card. **Undo this turn** restores multiple files in reverse order. Undoing an older edit also reverts later Scout edits to that file. Scout checks the disk copy before restoring it. Deleting a conversation leaves its file changes and rollback checkpoints intact.

Local checks report Lua parsing, diagnostics, native checks and simulator results. Review failures before applying. Simulator success cannot establish that your framework exports, inventory, actual database or server behaved correctly. For game testing, use the companion and verify the expected result in the appropriate client or server log.

For an ordinary Scout proposal, include a current F5 test with an expected result. **Check selected Lua** reassembles the manifest with the selected edits and reruns that expectation. Deselecting a line clears the result. A passing file check can appear alongside a failed action. Use **Discard proposal** unless you understand the remaining warnings. A guided proposal tested as one unit stays together in review.

When the model prepares files, the review summary comes from the actual changes. For a simple Lua value change it can show a filename, line and the old and new values. For larger changes, open the diff. **Model explanation · unverified** contains the model's own account. The summary collapses after review so the final decision is visible. A failed, cancelled or discarded attempt is different from a saved change.

### Check a local model

In **Settings → Models**, open **File details** and choose **Check installed file** while the model is stopped. Scout reads the local bytes and compares the SHA-256 and size with the recorded builds. The timestamp marks a snapshot. Check again after replacing a file. Choosing a trusted local GGUF under **Try another local model** performs the same measurement and selects it just for this session. **Use default model** returns to the installed one. Switching files does not change the provider used for chat.

**Recorded test results** separates generated Lua, manifest questions and file edits. Read the [evaluation notes](evaluation/README.md) for per-task failures and the test conditions. Unrecognized files have no score. A filename or model alias by itself cannot establish which version ran.

### Manage saved chats

Use **Chat history** beside **New chat** in the Scout panel to search, rename, delete or resume a saved conversation. Select the same folder or resource, model destination and project access setting to find its conversations. Scout saves completed messages and file checkpoint references locally. Attachments and unsent drafts are not restored. The browser preview keeps chats only until reload.

In the desktop app, switch to **File changes** in Chat history to search restorable checkpoints by file, folder or source. Pick one to compare it with the current file on disk. **Tools → History** shows checkpoints across the workspace.

Open **History settings** from Chat history to manage the current folder or script across all models and modes. In **Settings → Notes → Past chats**, choose the exact folder or script under **History for**. **Save and recall model chats on this device** controls all three modes. Turning it off hides earlier turns, including legacy history in that folder. **Clear local history → Remove local turns** removes saved database turns for that selection. It leaves open conversations, notes and old project files alone. Keeping a chat is separate from exporting a training example.

**Settings → Notes** stores your facts and preferences in Scout’s local database. It also writes up to 100 project notes to `.scout/memory/MEMORY.md` in the selected folder. Scout updates an existing copy only if it still matches the database contents from before your change. If you edit that file by hand, Scout preserves it and continues saving the notes in the app. To resume automatic updates, move your edited copy to a safe location before the next project note change. Use `SCOUT.md` for instructions to be read on every chat.

## Recover work

- Each document keeps its own undo history and cursor state. A normal close asks you to settle unsaved work. After an interrupted session, **Recover** reopens code and Studio drafts without writing them to the project.
- Scout saves the session after 800 ms of inactivity. A crash can lose recent input. The encrypted session has a 64 MiB limit. Save large files directly.
- **Show History** lists available versions. Undo checks what Scout last wrote and preserves later edits when the contents differ. A partial batch undo reports the files it could not restore.
- The store retains up to 800 operations and 128 MiB of original contents. It expires whole operations. Split a change if its own undo copies exceed the byte limit.
- Studio prepares the files together and checks their originals. Each file replacement is atomic. A write failure triggers an attempt to restore earlier files in reverse order. A power loss can still interrupt a multi-file save.
- Windows account encryption protects snapshots, the cached index and persisted history in app data. If history storage fails, session history may still work until exit. Keep a separate backup or use version control.

## Build and share a Flow

Connect each generated step to one trigger. A **Load from Database** step can feed an `if_rows` branch. Connect the nonempty branch first and the empty branch second. Repeat a single client action 1–20 times. Cycles, disconnected steps, invalid settings and unsupported operations stop generation. Character inventory, money and job checks require Feather, VORP or RSG.

**Templates** can add missing built-in tables while preserving existing definitions. Review the generated schema and apply it to your development database before running the resource. Configure shop prices and items on the server. Test failure cases such as insufficient funds and a full inventory before using a template in a live economy. Framework calls and SQL writes have separate failure modes.

Use **Copy this flow as JSON** and **Import shared template** to exchange generated steps and wires. Version 1 accepts up to 256 steps, 512 wires and a 512 KiB file. Include custom SQL schemas separately. Steps linked to existing Lua source stay in their project. If the original Lua has changed, reopen the project and check the source before patching it.

For a local snippet library, start with [the example pack](../packages/framework-packs/example.json). Choose **Import framework pack**, review the snippet and use **Insert at cursor**. A version warning means the pack's declared targets differ from the detected version. Importing stores data locally. It does not execute the snippet or install an IDE plugin.

## Extend the workbench

Open **Tools → Plugins** or run **Show Plugins**. Choose **Try Resource Notes** to inspect a sample package, install it disabled, then enable it for the current folder. Try **Find resource TODOs** on the command palette. See [the plugin guide](plugins.md) for events, permissions, settings and packaging.

## Run the checks

After the [development setup](../CONTRIBUTING.md), run these from the repository root on Windows.

```powershell
npm.cmd run version:check
npm.cmd run lint
npm.cmd test
npm.cmd run test:evaluation
npm.cmd run build
npm.cmd run test:templates
npm.cmd run test:interactions
npm.cmd run test:ui
cargo test --locked --manifest-path src-tauri/Cargo.toml --features verifier
cargo build --locked --manifest-path src-tauri/Cargo.toml --bin scout-ide --features custom-protocol
npm.cmd run plugin:check -- packages/plugins/resource-notes
npm.cmd run plugin:check -- packages/plugins/market-kit
npm.cmd run test:desktop
```

Build `scout-verifier` through `test:templates` first. The agent panel tests use the real Lua engine against a disposable in-memory file store. `npm.cmd run test:model-ui` adds an isolated local model, the Rust harness and a real review interaction in headless Chromium. It defaults to the installed Scout 1 files. Set `SCOUT_TEST_GGUF` and `SCOUT_TEST_LLAMA_SERVER` to explicit local paths to compare another artifact without replacing the installed copy. The test uses an ephemeral loopback port, one model slot and an 8,192-token context.

The [full desktop check](live-debugging.md#reproduce-the-desktop-test) adds a real RedM client, a separate local FXServer and Scout 1. The browser suite uses Chrome locally and Playwright Chromium in CI. It runs the built frontend with a simulated desktop connection. The template suite invokes generated callbacks with mocks through the Rust verifier. To also exercise a real installed LuaLS and an interactive Windows pseudoconsole, run the following command.

```powershell
cargo test --locked --manifest-path src-tauri/Cargo.toml --features verifier --lib -- --ignored local_luals_references_and_rename local_luals_semantic_tokens real_shell_reads_workspace_and_resizes
```

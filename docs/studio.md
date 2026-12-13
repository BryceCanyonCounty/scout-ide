# Resource Studio

For a disputed last unit, the generated shop pauses that product. Check the wallet, bag, stock and journal for the original request, then reconcile any discrepancy externally. In the private server console append `delivered` to the review command if the player kept the item or `returned` if the transaction was reversed. Confirm the corrected stock and balance before reopening sales.

Start with the [bakery walkthrough](first-resource.md) for a first sale. You can design a script without connecting a server or installing an AI model. Use **Guided** for player-facing choices. **Developer** adds source links, field IDs, versions and observed checks to the same design. Use **Visual**, **Split** and **Code** to change the layout. Scout remembers the level of detail for that resource.

For a custom handler, [follow a menu message](workbench.md#follow-a-menu-message). The [moderated study kit](usability/README.md) includes clean practice copies and an offline observation sheet.

## When you also edit code

Studio compares files it generated with the last saved design when you open the script, save code or return to Scout. If you see **Check files** above the canvas, expand the message to find changed files, missing files, read errors and unsaved edits. Open a listed file to review it, or choose **Check again** after restoring a file in another program. This check reads only known outputs listed in the design. Older designs without saved fingerprints cannot report these differences.

**Run test** in an activity uses the visual design. To run your actual code in the local simulator, open a Lua file in Code and press **F5**. Review the loaded scripts and unsaved buffers. Editing generated code does not automatically update the activity. Review each proposed replacement before saving the design.

## Choose an activity

| Activity | What the player does | Try before sharing |
| --- | --- | --- |
| Shop | Buy one product from the catalog at the counter | Exact money, one dollar short, full bag, sold out, retry |
| Stable rental | Rent one horse for a limited time | Repeat the order, reconnect during the lease, reconnect after expiry |
| Delivery job | Collect a parcel and take it to a second location | Reconnect with a saved parcel, repeat the delivery, check the reward |
| Crafting bench | Spend ingredients and an optional fee for a finished item | Start with too few materials, reject a grant and check the refund |
| Conversation | Pick a question and display the corresponding answer | Check each reply and close the menu |
| Welcome zone | See a message on entry | Cross the boundary, leave and return |

A resource can have one connected activity. Make a new draft to keep a different activity alongside it. A connected menu and a hand-designed page each need control of the resource's UI. Keep them in separate resources. **Files & assembly** exposes the additional file generators, prompts, custom logic and tables.

## Change an existing script

1. Open the script directory or its server. Choose **Change a script**. Check the selected resource, framework and source coverage. A partial scan can miss code. Use **Scan all indexed files** to expand it. The quick scan reads up to 30 Lua and 10 SQL files in an index of up to 4,000 files. A full scan reads the indexed Lua and SQL files with a 20,000-file limit. **Source files and ownership** lists paths, the selected menu, unreadable files and files skipped by the quick scan. A dynamic path, ignored file or an expression Scout cannot follow can still be absent.
2. Choose **Make a practice copy** before experimenting on an import. The copy includes package files and the Studio design when available. Excluded files, the running server, its wallet data, SQL contents and the server configuration stay behind. Use a separate test database and inspect imported scripts for external services before starting them.
3. Select a location or logic step. A field can point to a value in a different file. Editing a shared setting changes every use of it. A computed, ambiguous or unsupported field stays read-only. Follow its source link and edit the code directly when necessary.
4. Choose **Save**. Examine the actual changed lines. Mapped fields can modify existing Lua. Extra generated files use `scout/` and the existing manifest can gain load directives. A new resource gets its own manifest, settings, client, server, optional interface and optional SQL. Keep `.scout/studio.json` in the working copy. It holds design identifiers, saved tests and generator ownership.
5. Reopen and retest. **Undo save** restores the Studio batch if all written files still agree with it. If someone changed a file, review the difference first. File history is bounded. Keep your usual backups.

An editor tab marked **Unsaved** has changes in memory. **Ctrl+S** in that editor saves that file. A **Preview** shows generated output. Save the design through the review to write those files. When files differ on disk, re-open the resource to refresh mapped fields. Scout asks before replacing generated output that has changed outside Studio.

If the design is damaged or uses an unknown version, Scout shows the problem and protects the generated files. Inspect the original `.scout/studio.json` in Code or restore a known copy, then reopen the resource. A failed file read and an empty project have different recovery steps.

For an older menu with several buttons wired to the same charge, review the detected product labels, prices and inventory IDs. Check conflicting prices against your server. Choose **Create practice shop** to copy just the reviewed catalog and optional location into a separate standalone draft. The original handlers, permissions and wallet are left in the source script. Retest the new catalog before connecting it to your server's inventory.

## Connect the parts

- **Map & Zones** supports town search, direct coordinates, an offline grid, layer controls and placement. Z is an estimate unless you measured it. On a paired private server with debugging enabled, use `scout_mark` in the RedM console, then **Use live position**. Check the timestamp and test the ground height. Preview the approach radius. Attach a prompt, character or sign to a location. A zone with no consumer needs an event handler or an activity to affect players.
- **Prompts** connects a location and a control to an action. Choose tap or hold and check for overlapping uses of a key. The connected activity uses native prompts. Extra prompts can also use BCC or Kibook with the corresponding resources installed. Check re-entry, cancellation and cleanup when stopping the resource. Overlap warnings include other prompts, Logic triggers and interactive zones with the same key. Check the height and shape of both areas.
- **Logic** shows the player action and failure paths. **Recorded** means a local event with a matching resource and revision was observed. Check the result code as well. In **Developer**, follow a step to the generated Lua. **Custom graph → Steps & tests** offers a keyboard-accessible list, connection picker, reusable actions, source links and breakpoint controls. Check each branch before saving.
- **Interface** binds product cards by ID. The label, price, quantity, stock and server request use the same selection. Check the narrow and full previews, long labels and translations, Tab, arrows, Enter and Escape. With a supported gamepad, try the directional pad, confirm and cancel. Sample states cover empty lists, loading, success, sold out and failure. Custom widgets support anchors, message fixtures, reusable components and button connections. A recorded sample message does not contact the game.
- **Database** offers a local server journal or a journal with SQL for supported activities. Inspect the install script, driver and indexes on a database copy. Table planning compares definitions you supply. It cannot prove a live migration ran. A rollback preserves payment records under an archive name. Restore the correct backup before removing any data.
- **Assets** lets you search by name, model or hash. A model ID by itself says nothing about how a model will look. Place an asset at a location, inspect its rotation and streaming settings, and review every instance before a batch replacement.

## Accounts and storage

**Standalone** uses a persistent wallet and bag private to this resource, identified by the player's license. Starting credits apply to new wallets. Test identities start fresh for each simulation unless a case explicitly restores saved state. The standalone bag allows up to 1,000 of each item. Inventory IDs and cash units must match the chosen account adapter.

| Choice | Runtime dependency | Verification scope |
| --- | --- | --- |
| Standalone | FXServer resource storage | Simulated purchases, retries and progress |
| VORP | `vorp_core` and `vorp_inventory` | Mock API based on local 3.4 and 4.6 sources |
| BCC + VORP | VORP accounts with BCC utilities | Mock API and generated prompt checks against local BCC utilities 1.4.1 sources |
| RSG | `rsg-core` and `rsg-inventory` | Mock API based on local 3.8.0 and 3.7.0 sources |
| Feather Shops | `feather-core` and Shops with matching offers | Mock quotes and checkout based on core 0.5.2 and Shops 0.6.1 sources |
| Market Kit 1.0.0 | `scout_market_wallet` from the [plugin fixture](../packages/plugins/market-kit/fixture) | FXServer export calls with a test identity |
| oxmysql 2.10.1 | Installed driver and schema | Disposable MariaDB 11.4.14 and FXServer exercise |
| Feather MySQL 0.3.2 | `feather-mysql` and schema | Disposable MariaDB 11.4.14 and FXServer exercise |
| FeatherSQL | `feather-sql` and schema | Mock calls only |

The numbers identify reference versions for the checks. Test your installed revisions and any custom exports before use. The sample wallet is for development. With Feather Shops, set a shop ID and matching offer ID for every item. Feather owns access rules, pricing, stock, payment and receipts. A missing or mismatched offer blocks checkout. Use another supported account for crafting, deliveries and rentals.

### Custom money and item steps

Choose a connected **Shop** for a purchase with a receipt, stock and retry handling. A custom graph that charges or grants something needs a server-owned rule. Generated requests deny the action by default. In **Logic → Custom graph → Steps & tests**, check a successful request, a denial and a failed transfer. Test failed reads and writes where available. The account tests use synthetic balances, stock and approvals. A later failure can leave an earlier transfer in effect. Reconcile those effects before retrying.

For developers, expand **Custom account changes need a server check** and copy the exact event for that trigger. Attach one server-only `AddEventHandler` to it. The generated code supplies the player and the character selected by the framework. Check server state, consume one entitlement and call `decide(true)` once before the handler returns. Missing, late or multiple decisions fail. Keep the event local. Never add `RegisterNetEvent` or `RegisterServerEvent` for it.

```lua
-- Server example for one custom reward. Populate earned only from a trusted
-- server-side completion check. This in-memory example expires on restart.
local earned = {}

AddEventHandler('bakery:scout:authorize:finish_delivery', function(player, characterId, decide)
    local key = tostring(characterId)
    local permit = earned[key]
    if not permit or permit.player ~= player or permit.expires <= os.time() then
        return decide(false)
    end
    earned[key] = nil
    decide(true)
end)
```

Use a durable entitlement store for rewards that must survive reconnects and restarts. Finish asynchronous checks before granting a permit. A player request alone can never establish eligibility. A closed window, dropped reply or network retry does not prove a transfer failed.

### When a payment fails

The generated checkout takes a product ID and a request ID. The server reads the catalog itself. It checks the account, distance, UTC hours, job, stock and eligibility before applying an effect. For a lost reply, reopen and retry the **same** order. A known request returns its saved decision. A new request represents another order.

A confirmed failed grant triggers a refund attempt. An uncertain balance or grant leaves a record to review. Do not manually repeat a payment while checking that record. An interrupted final SQL update can retry the receipt independently of the debit. Check server storage and the SQL row before changing the resource name, driver or storage settings.

On a private test server, a server operator can inspect an unresolved order from the FXServer console. Replace the example resource name and player ID. Reconnect the same character first.

```text
river-bakery_review_order 12
```

Compare the recorded request with the actual wallet, stock, inventory, progress and database. Restore any discrepancy using your framework's normal operator tools. Only after confirming those external records, acknowledge the exact request and verified balance using `<resource>_review_order <player-id> reviewed <request-id> <current-balance>`. The acknowledgement records the review and clears the local hold. It does not issue money or items. Feather purchases follow Feather's own recovery process.

## Understand the evidence

| What Scout shows | What it establishes |
| --- | --- |
| Sample only | A selected visual state without executing Lua |
| Preview | Generated content or a pending change in memory |
| Saved | The reviewed files were written. Check Live Reload separately. |
| Local simulation | Loaded Lua and recorded events in a sandbox with simulated game APIs and accounts |
| Expected result observed | The selected case's assertions matched that design and product |
| Live action replay | Events received through the paired companion. Client messages still need confirmation in server records. |
| Package files checked | The named target and included file bytes were checked for packaging |
| ZIP created | The archive came from the checked file set. Server startup and database setup are separate. |

Save cases you need and run them for all products. Check the wallet, bag and receipt changes, including failed cases. **Ask Scout why** includes current evidence. Select an earlier request under **Why didn’t this work?** to focus the discussion on it. See [live debugging](live-debugging.md) and [workbench checks](workbench.md).

## Enable a tested copy

Open **Ship** from the script. Inspect **What to package**, exclusions, skipped checks and the target digest before creating the local ZIP. An unsaved buffer, changed file or new target requires a fresh check. The archive has its own SHA-256. Git is optional.

Place the checked copy under your private server's `resources` directory, review its dependencies and SQL, and open that copy in Scout. **Preview server.cfg change** shows the exact lines for the next start. Review duplicate starts in included configuration files. **Remove startup lines** removes only the unchanged Scout-managed block. Neither operation starts the game or rolls back account data.

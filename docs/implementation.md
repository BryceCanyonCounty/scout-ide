# Scout implementation and verification

These are local development results. They do not certify a released installer, player accessibility or production readiness. The [first resource guide](first-resource.md) starts with a bakery. [Resource Studio](studio.md) covers the other activities. [The workbench guide](workbench.md) follows a broken menu event from the browser to the server and back.

## From the review to the working product

| Area | In the app | What to verify |
| --- | --- | --- |
| Start and navigation | Create something, change a script, fix a problem, recent work, framework detection and practice copies | Choose a target explicitly when the folder has more than one framework. Switch resources and confirm drafts, context, run labels and panel settings stay with the intended script. |
| Existing resources | Source inventory, full indexed scan, mapped literals, calculated fields locked, source links, changed-file alerts, common edit review and batch undo | In the Orchard copy change just the label. Compare comments and the reward expression after reopening. Undo must refuse to overwrite a later independent edit. |
| F5 | Shared files, per-side manifest order, unsaved buffers, skipped dependencies, named tests, typed inputs, “Use as check”, follow requests and replies | Check which files ran. An event must produce the expected result after dispatch. The simulator separates initialization, actions and the live runtime. |
| Connected Studio activities | One design for shop, rental, delivery, crafting, dialogue or zone, shared IDs and a guided or developer view | Try multiple products at different prices, move a counter, change a binding and recheck. A hand-built page and a connected menu cannot both own the same UI. |
| Money and inventory | Server eligibility, wallet, capacity, stock, receipt journal, deferred SQL update and manual review for uncertain effects | Interrupt a receipt, lose a reply, restart and retry the old request. Reconcile uncertain external effects before starting another order. |
| Map, controls and assets | Map places, approach preview, snap, location links, layers, zones, input mode, overlapping key warnings, live position, favorites, placement and cleanup | Check Z in game. A model ID alone has no thumbnail guarantee. Unbound zone handlers need code. |
| Logic and data | Observed steps, source jumps, custom graph, typed pins, list editing, branch checks, reusable functions, SQL plan and rollback | Check failed branches and each stage of the transaction. Database planning uses definitions supplied to Scout. Inspect the actual target before applying a migration. |
| Menu | Catalog bindings, pending and recovery states, keyboard and controller navigation, narrow previews, translations, reusable components and fixtures | Check the actual reply and wallet separately from a sample. Verify focus return and cleanup on a real client before rollout. |
| Scout | Scoped evidence, Plan and Build, focused tools and discovery, review, checks of selected changes, typed price and event repairs, local history controls and reviewed example export | Read the recorded calls. Compare actual inputs, results, source and proposal revisions. A claim in a reply cannot mark an action as verified. |
| Debugging and extensions | [Live debugger](live-debugging.md), private companion, trace viewer, breakpoints, watches, step, restore, [versioned local plugins](plugins.md), contributions and sample wallet | Test grants, revocation, plugin worker shutdown and the restored file. Use an isolated server and review plugin code. |
| Packaging | Current resource, included and excluded paths, dependencies, migrations, file-level checks, revision-bound ZIP and reversible startup changes | A new selection or changed content invalidates the earlier result. Check preconditions and undo on a test server. Keep backups. |
| Model training | Separate private training checkout, split by project family, hard negatives, assistant-only loss, pinned GGUFs and matched evaluation | See [per-model evidence](evaluation/README.md). A direct completion, an agent turn, a guided edit and an observed game action are different measurements. |
| Accessibility and study | Keyboard alternatives, compact labels, reduced motion, high-contrast and scale checks, [offline study kit](usability/README.md) | The study has no human scores. Use five new creators and three experienced developers for the first round. The scorecard distinguishes help, timing and uncertainty. |

## Local verification on 12 December 2026

The Windows development build used the production web bundle. Type checking, the frontend build, lint, version consistency and native compilation passed. The following counts refer to different kinds of checks. The optional runs overlap some of the same workflows.

| Check | Result |
| --- | --- |
| Frontend | 329 passed across 41 files, including identification of the published Studio v5 file |
| Model reports | 6 offline checks passed, including a comparison of the bundled scores with all seven file identities |
| Windows Rust | 348 passed, 19 opt-in cases skipped by the default command |
| Additional native checks | Server runtime and breakpoints, time limit, LuaLS, pseudoconsole, plugin worker and the v5 model session passed |
| Headless browser | 43 passed with two workers, including the accessibility checks and the study scorecard |
| Generated code | 78 scripts checked, unsupported targets identified, three negative controls rejected |
| Activity simulator | 1,428 default checks passed and 1,496 passed with the installed prompt libraries |
| Plugin packages | Both sample packages validated, activated and produced byte-identical files on a second build |

The [model report](evaluation/README.md) separates the local inference experiment from the guided edits and the [server checks](live-debugging.md). The full comparison covered 5,586 attempts across seven suites, with repeated tasks and seeds. No external model replacement or release is part of these results.

## How to repeat the local checks

Use PowerShell in the IDE checkout with the repository prerequisites. Build the verifier before browser tests. See [the private server instructions](live-debugging.md) for the optional runtime variables. Each benchmark starts its own model server. Run one GPU workload at a time.

```powershell
npm.cmd run lint
npm.cmd test
npm.cmd run test:evaluation
npm.cmd run build
npm.cmd run test:templates
npm.cmd run test:interactions
npm.cmd run test:ui -- --workers=2
npm run reference:prepare
cargo test --locked --manifest-path src-tauri/Cargo.toml --features verifier --lib
cargo build --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol,verifier --bins
$env:SCOUT_PLUGIN_EXE = (Resolve-Path src-tauri/target/debug/scout-ide.exe).Path
cargo test --locked --manifest-path src-tauri/Cargo.toml --features verifier --lib -- --ignored --test-threads=1 real_plugin_worker_lifecycle budget_default_time_limit_stops_infinite_loop local_luals_references_and_rename real_shell_reads_workspace_and_resizes
```

To reproduce the guided walkthrough images and trace recordings on a disposable workspace, run the following commands after building the UI and verifier. The screenshots use synthetic projects in the browser test store. The optional model panel check uses a separate fixture and requires local weights. Keep trace archives local because they include source and test inputs.

```powershell
$env:SCOUT_SCREENSHOTS = '1'
try {
  npm.cmd run test:ui -- --workers=1 --trace on --output=output/playwright/creator/steps -g "Ship binds|Orchard study|Studio points to changed|save a checked draft|keyboard reaches"
} finally {
  Remove-Item Env:SCOUT_SCREENSHOTS -ErrorAction SilentlyContinue
}
```

### What the checks cover

- **Frontend** uses real components and their production build. Browser tests use an isolated profile. Some exercise a simulated file store and real Lua callbacks through the native verifier. The local model panel test runs the actual Rust model loop and the Lua verifier. Its review writes are in a disposable browser store.
- **Lua** includes 78 generated client and server scripts, unsupported targets and negative controls. The default interaction suite checks 1,428 local runs using simulated players and services. With the installed BCC and Kibook scripts the suite runs 1,496 checks, including tap, hold and cleanup paths. Set `SCOUT_BCC_PROMPTS` and `SCOUT_KIBOOK_PROMPTS` to the respective Lua files for those checks. The branch and event assertions reject a syntactically valid quote that lowers a price to make the balance check pass.
- **Windows** covers native file, package, plugin, harness and simulator behavior. The notes tests run in temporary workspaces. They check for manual edits, another database, missing roots and project isolation. Additional local tests exercised LuaLS, a pseudoconsole, a real plugin worker, an infinite-loop time limit and isolated FXServer runtime and breakpoint checks.
- **Database** uses a new local MariaDB data directory, checks parameter order, duplicate IDs, ownership, failed updates and recovery, then tests foreign keys, indexes, an additive migration and an archive rollback.
- **Server and menu** start a loopback FXServer, generated shop, Market Kit wallet, oxmysql or Feather MySQL and MariaDB. One test uses server events. Another drives the generated player menu with headless Chromium. Both use a synthetic player. Game natives and the player connection are simulated in the menu test.
- **Usability** covers keyboard flows at browser scale equivalents of 100%, 125% and 150%, a high-contrast practice path, and automated accessibility rules in light and dark themes. These do not replace physical Windows display checks or assistive technology users.

## Compatibility and live coverage

These versions identify local source or runtime evidence. Do not assume other versions have the same event signatures, database behavior or effects.

| Integration | Version examined | Evidence and limit |
| --- | --- | --- |
| Standalone | Generated with this checkout | Lua behavior checks with simulated storage and game calls |
| VORP | Core 3.4, inventory 4.6 | Source and mock adapter checks. Verify live characters, cash and inventory on the target server. |
| BCC | bcc-utils 1.4.1 | Installed prompt library with simulated game inputs, VORP account test doubles |
| Kibook | redm-uiprompt, SHA-256 starting `58897e59aefb` | Installed prompt library with simulated game inputs |
| RSG | Core 3.8.0, inventory 3.7.0 | Source and mock adapter checks |
| Feather | Core 0.5.2, shops 0.6.1 | Delegated checkout. Validate the installed shop and inventory behavior on the target. |
| Feather MySQL | 0.3.2 and MariaDB 11.4.14 | Actual SQL calls on a disposable FXServer, interrupted reads and writes, retry and restart |
| FeatherSQL | No live version established | Mock calls only |
| Market Kit | 1.0.0 | Real local plugin worker and generated wallet exports on a disposable FXServer |
| oxmysql and MariaDB | 2.10.1 and 11.4.14 | Real driver and SQL server with interrupted final write, retry and restart |

For custom Logic steps, server-side approval is required before a grant or charge. The [author guide](studio.md#custom-money-and-item-steps) describes how to connect a local handler. A real FXServer dispatched the approval event against a synthetic character. The test accepted exactly two permitted grants. It rejected missing, repeated, nested, denied and failed requests. A separate check changed a simulated balance before a database interruption. It confirmed that the failed step prevented later grants and that the earlier debit remained observable.

The isolated checkout began with $50 and two available orders. After the missing reply the test found $45, one loaf and one pending receipt. Replaying the request synchronized the receipt and left the effects unchanged. After restart, a separate purchase left $40, two loaves and two receipts. A replay and a sold-out attempt preserved those totals. This exercises known interruption points. External framework calls and SQL writes do not form a single atomic transaction. A crash with ambiguous effects still requires review.

The 0.2.0 beta test used a real RedM client on a private FXServer with Market Kit, oxmysql and MariaDB. The automated menu selected Bread twice and produced one $5 charge, one loaf and one sale. After receipt recovery, a resource restart, a server-confirmed disconnect and a fresh client launch, replaying the same purchase preserved the balance, inventory, stock and SQL record. Stopping the open shop released focus. This covered one account with automated inputs. Repeat with two real players and physical controls before claiming multiplayer or controller coverage. Human study targets also remain unmeasured. Keep local evidence outside source control and inspect it for private paths and identifiers before sharing.

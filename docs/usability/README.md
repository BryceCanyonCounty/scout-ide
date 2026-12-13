# First shop study

The [offline scorecard](index.html) and practice folders support the first moderated round. They contain no participant results. A Playwright test of the form checks the scoring rules and does not count toward the goals.

## Prepare a round

1. From the IDE checkout run `npm run study:prepare`. Each run creates a new `output/usability/round-…`. It contains five creator folders C1 to C5 and three developer folders D1 to D3. Each folder starts with the same example resource under `resources/[local]/orchard` and an inert `server.cfg`. No server executable, credentials or player information is copied.
2. Open `docs/usability/index.html` directly in the observer's browser. The scorecard runs offline. Leave it out of the participant's view so they see only the task prompt. It does not capture an IDE session. Use a clean Scout Desktop profile or reset practice settings between people. Use the same release, display size, zoom, language and assistance rules.
3. Recruit five first-time or low-code modders and three developers experienced with existing RedM scripts. Explain what will be observed, get their agreement and make it easy to stop. Do not put names, identifiers, personal server paths, video or account details in these folders.
4. Give each person only their assigned workspace. Keep the IDE disconnected from production. Use a private server with synthetic players and isolated storage for the live task. The fixture can be opened without such a server.
5. Read each prompt without giving instructions. Start the timer immediately. Note staff help, any code use and the first hesitation. Stop at first completion, abandonment or the agreed time limit. Mark the outcome separately. Preserve unsuccessful first attempts. Use Clear task only to fix a recording mistake.
6. Export each time you finish a person. Confirm the download exists before closing the tab. To continue, import the last round into the empty scorecard. There is no upload or automatic storage. Keep the anonymous exports locally and discard them when analysis is finished.

## Observer checks

For a creator, use the [bakery guide](../first-resource.md) as an answer key after the attempt. The first simulated sale must show a debit, a grant and a recorded receipt. A layout sample cannot establish any of these.

For a developer, use the same participant folder for all comparisons. The following examples assume `output/usability/round-EXAMPLE/D1`. Replace that path with the actual folder.

```powershell
npm.cmd run study:verify -- output/usability/round-EXAMPLE/D1 original
npm.cmd run study:verify -- output/usability/round-EXAMPLE/D1 label
npm.cmd run study:verify -- output/usability/round-EXAMPLE/D1 patch
npm.cmd run study:verify -- output/usability/round-EXAMPLE/D1 label
```

Run each line at the corresponding point in the attempt. `original` compares the starting resource. `label` permits only the exact name change from Valentine Outpost to Orchard Counter. `patch` also permits the corrected client event. The comparison checks bytes, including comments, expressions, whitespace and line endings, and reports extra entries outside `.scout`. Do not edit `scripts/fixtures/orchard` between preparation and grading.

The orchard is an intentionally broken **quote** demonstration. It has no payment path. The buy callback should send `orchard:buy` with one text value, `bread`. The server should return `orchard:reply` with player 1, bread and a price of 5. From the button script, run Whole resource, select the buy callback and add a menu field named `item` with value `bread`. Set Expected result to Send to server, name the expected event, tick Check values and add bread as text. Save a named test. A mismatch can be followed on the server, or reviewed using **Review event fix**. The proposal must match the local test, preserve unrelated source and stay unwritten until reviewed in Build. Re-run the same saved test after applying. Restore that patch with the file checkpoint, then run the label comparison again.

Use a separate Studio shop for the receipt task. With SQL receipts selected, run **Receipt write failed** and **Interrupt and retry the receipt**. Inspect the reported wallet, stock, item and receipt. These are simulations. For a real reconnect, use the [private server instructions](../live-debugging.md) and an isolated MariaDB with the same framework and inventory versions for each participant. Interrupt only the test fixture. Verify a lost response, restart and reconnect, matching request ID, exactly one debit and grant, final stored receipt, input focus and resource cleanup. Mark the live task skipped if no private game setup is available.

## Reading the results

Aim for at least four of five first-time creators completing a simulated sale in 600 seconds or less without help or code. All eight participants should be able to distinguish a sample, simulated Lua and a live result. Every developer should preserve unrelated source and restore a previous version. Skips and pending tasks stay outside the displayed measured denominator. Inspect the number observed before interpreting any ratio. Do not declare a goal met with missing observations. Review blocked tasks and first hesitations alongside timing before setting broader targets.

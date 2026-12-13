# Run your first bakery

In [Scout Desktop](../README.md#get-scout) you can build a shop, try a sale and inspect the generated files without a game, database or AI model. A RedM resource is a folder of scripts and assets that FXServer can start.

## Make a practice shop

1. Choose **Create something**. Set **Resource name** to `river-bakery` and choose **Shop**. Keep **Standalone** for this exercise. If you already opened a server folder, **I don’t know · Check folder** shows what Scout recognized.
2. Choose **Design in Studio**. The draft opens in **Guided** view. The name in the header tells you which script you are editing. You can switch to **Developer** without converting the draft.
3. Select Bread in the catalog. Check that one loaf costs $5. The price on the order button comes from the same product. Leave Coffee at $2.
4. Under **Remember purchases**, keep **Local server journal**. On a server this stores receipts in the resource’s own persistent storage. Standalone has its own wallet and bag. A simulation uses a temporary copy of that state.
5. Review the starting point near Valentine. Use **Move on map** to move the counter or enter its X, Y and Z values. Z is height. Confirm the surface in the game before inviting players. Adjust the distance, key and hold duration.

If the connection drops, keep the original order. **Try again** asks about that same request. After the client resource restarts, the saved request uses a receipt lookup (`:receipt`). It cannot create a new sale. **Unconfirmed** means the server could not verify the saved request for this account. Check the journal before placing a new order.

## Check a purchase

Choose **Try a purchase**. **Exact cash** calls the exported Lua with a simulated customer. Check the balance, item and receipt. Choose **Try $1 short** to check a declined sale. Use **See all tests** and **Run test** for additional situations.

| Try | What to look for |
| --- | --- |
| Exact cash | A player with $5 gets one loaf and has $0 left. |
| Too little cash | A player with $4 keeps it and receives nothing. |
| One dollar extra | A player with $6 gets one loaf and has $1 left. |
| Full bag | A rejected order leaves the wallet unchanged. |
| Retry after restart | Retrying the same order does not take a second payment. |

Use **Save case** to keep a scenario with this design. **Run saved for all** repeats the saved cases for each applicable product. For details open **Observed checks**. **Ask Scout why** carries the selected result into a draft question.

The menu also offers **Sample** responses for checking layout, keyboard focus and text. A sample never runs Lua. In Desktop, **Simulate exact cash** checks the generated code with mocks. For actual inventory, database and in-game behavior use a private test server and [live debugging](live-debugging.md).

## Make a change you can undo

1. Choose **Save to Folder** and select a throwaway parent folder. Review the file list and changes before accepting. Keep the `.scout` folder with your working copy so Studio can reopen the design.
2. Change Bread to $3 and move the location. Confirm the new price in the player view and check that Coffee is still $2. Rerun the tests for this revision.
3. Choose **Save** and review the changes. Reopen the resource and check its settings. **Undo save** restores the last Studio batch where available and refuses to overwrite later file changes. Keep a separate backup for longer-term recovery.
4. In the release pane, confirm **What to package** and choose **Check for Problems**. Review the included files, exclusions, dependencies and any SQL steps. Choose **Create Zip** to export the checked version. You can do this without Git.

Saving and exporting do not enable startup. For a resource installed under your test server’s `resources` folder, **Preview server.cfg change** shows the exact addition. Check dependencies and select **Enable on next start** only if you want that behavior. Preview again and choose **Remove startup lines** to take out the lines Scout added. The database and any running session are separate.

## Try code when you want it

Open `fxmanifest.lua` for the load order and `config.lua` for the catalog. Press **Ctrl+K** and look up `PLAYER_PED_ID`. **F5** defaults to **Whole resource** in a recognized script. Expand the load list to see each side. File and selection modes can run a small experiment without its shared settings.

For a separate practice script choose **Practice with Lua**. With a Lua file open in file mode, try the following.

```lua
local greeting = "Hello from Scout"
print(greeting)
```

For other recipes, importing a script, adapter requirements or troubleshooting a pending payment, see [Studio and Scout](studio.md).

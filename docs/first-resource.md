# Build your first RedM resource

This walkthrough uses a throwaway workspace to try Scout's editor, offline RedLookup search, and Lua simulator. Start with an installed copy or [run Scout from source](../README.md#get-scout).

## Create the resource

1. Create an empty folder and open it in Scout with **Open Folder**.
2. Choose **New Resource**. Name it `scout-hello`, select **Standalone**, and choose **Prompt and Map Blip**.
3. Open the generated `fxmanifest.lua` to see how RedM identifies the resource. Open `client/main.lua` to inspect the generated code.
4. Press <kbd>Ctrl</kbd>+<kbd>K</kbd>, search for `PLAYER_PED_ID`, and open the result to inspect its signature and hash.

## Run a small Lua script

Create `hello.lua` alongside `fxmanifest.lua` and open it in the editor. Leave the manifest as generated so this example stays a simulator-only script.

```lua
local greeting = "Hello from Scout"
print(greeting)
```

Press <kbd>F5</kbd> or choose **Run in Simulator** with `hello.lua` active. Check the simulator output for `Hello from Scout`. You can change the greeting and repeat the run immediately.

The simulator provides mock implementations for selected RedM and framework APIs. Verify actual game behavior with RedM and a test FXServer instance.

## Extend the resource

- Open **Resource Studio** to explore the resource's logic, interface, map, and prompts. The **Visual** and **Code** views let you work with the same resource.
- To preview an interface, create another throwaway resource with **Menu or HUD** and open its interface in Resource Studio.
- To test changes in-game, use **Set Up Live Reload** with a test FXServer and the [Scout companion resource](../packages/scout-hmr/). Follow the setup instructions in Scout before turning on Live Reload on Save.

If this walkthrough behaves differently for you, tell us which step and what you saw through the [documentation form](https://github.com/BryceCanyonCounty/scout-ide/issues/new?template=documentation.yml).

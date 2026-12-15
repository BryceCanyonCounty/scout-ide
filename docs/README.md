# Scout IDE guides

Scout helps you build and test RedM resources on Windows. You can start with a simulated shop without an AI model, game client or server.

## Create a resource

1. [Install Scout and check compatibility](beta.md). If a release is unavailable, [build from source](../README.md#get-scout).
2. [Build a bakery](first-resource.md). Change a price, test a sale, save your design and export the runtime files.
3. [Explore Studio](studio.md). Choose a template, connect a framework and check the generated behavior.

## Work on existing code

- [Workbench](workbench.md) follows a broken menu request from the editor to a private test server.
- [Live debugging](live-debugging.md) covers breakpoints, restarts and recovery. Use disposable accounts and data.
- [Plugins](plugins.md) explains permissions, package inspection and the Lua API.
- [Model comparisons](evaluation/README.md) explain how to identify an installed model and interpret the results.

## Get help and contribute

Read the [security policy](../SECURITY.md) before sharing diagnostics. [Report a bug](https://github.com/BryceCanyonCounty/scout-ide/issues/new/choose) with a minimal example and redacted steps.

| Task | Guide |
| --- | --- |
| Set up a development checkout | [Contributing](../CONTRIBUTING.md) and [architecture](../ARCHITECTURE.md) |
| Understand what has been tested | [Implementation and verification](implementation.md) |
| Run a moderated first-shop study | [Offline study kit](usability/README.md) |
| Review changes for this beta | [0.2.1 release notes](releases/0.2.1.md) |
| Maintain the project | [Repository settings](repository-settings.md) and [Windows releases](releasing.md) |

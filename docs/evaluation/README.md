# Scout 1 and Studio evaluation

**Keep review enabled.** [Scout 1 Studio v5](https://huggingface.co/BCCScripts/scout-1/tree/df259e49e60d2917e2be1dfcb0c376dbdf00a5e1) is the published build for new Scout 1 downloads. Existing installations keep their files. **Installed** in these frozen reports means the [previous release](https://huggingface.co/BCCScripts/scout-1/tree/64a657a51eb310c4480f5c6b8dde23f2d5ce2a1a) used during evaluation. Both releases use `scout-1-q4_k_m.gguf`.

With the model stopped, choose **Settings → Models → File details → Check installed file**. Scout matches the byte count and the full SHA-256. **Try another local model** selects a separate GGUF for the session and leaves the installation alone.

| Release | Bytes | SHA-256 |
| --- | ---: | --- |
| Studio v5 | 3,293,300,896 | `8d24f5fbe08e47b6e1c7a01c62646bffdc594c0d8292bdd711443ab6a4b8453b` |
| Previous Scout 1 ("Installed") | 3,293,300,864 | `406535e7cdeeeff850ff8f74ae19cf561e38817c5d65ea6788d9dd0a162ef177` |

## What the results mean

An attempt is one task at one seed. The two seeds reuse each project. For example, eight Build attempts cover four edits across two synthetic resources. The following are results of the frozen runs. The [current comparison](current/model-results.md) has the complete table for all seven files, timings, repeated calls, failures and task-level outcomes.

| Build | Direct Lua | Focused Lua | Focused Plan | Focused Build | All-tools Lua | All-tools Build | Field, focused | Workshop, focused |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Base | 2/36 | 0/36 | 4/4 | 0/8 | 0/36 | 0/8 | 0/24 | 0/22 |
| Installed Scout 1 | 2/36 | 2/36 | 3/4 | 0/8 | 0/36 | 0/8 | 0/24 | 0/22 |
| Studio v4 | 14/36 | 16/36 | 4/4 | 8/8 | 17/36 | 4/8 | 12/24 | 12/22 |
| Studio v5 | 22/36 | 21/36 | 4/4 | 8/8 | 20/36 | 4/8 | 11/24 | 16/22 |

- **Direct** supplies the code task to the model without tools. **Focused** exposes the relevant tools first and permits discovery. **All** supplies the broader tool set. The native harness runs without the IDE's guided price or comparison repairs.
- **Lua** requires syntax, native and lint checks, sandbox execution and specific expected effects after the action. Loading a file successfully cannot satisfy a callback assertion. The frozen server cases also check the event target and payload.
- **Plan** requires a successful manifest read and a text match for the load order. This is a limited heuristic. **Build** grades the resulting staged files, the intended charge, three balances, preserved settings, the printed label, request dispatch and allowed file set. A boundary fix must also request the three staged simulations.
- **Field and Workshop** use different frozen projects and harness versions. Compare models within each column. They were designed to probe transfer and regression. Neither is a random sample of modding requests.
- **Recovery** means the attempt passed after a tool error. It may include an irrelevant error. Time to the first successful tool can also include an irrelevant operation. The GPU reading covers the device, including unrelated allocations. Parallel background work and nondeterminism affect latency.

For the eight focused Build attempts, median elapsed time was 4.01 seconds for the installed model, 2.66 seconds for v4 and 2.57 seconds for v5. The same runs recorded 17, zero and four failed tool steps respectively. Both candidates completed all eight edits. v4 did so with fewer tool failures. The small timing difference between v4 and v5 is insufficient to establish that one is faster. These times cover the harness attempts, excluding model startup and user review.

## Where v5 still fails

With focused tools the candidate solved all eight Build attempts, recovered on four attempts after a failed call and proposed no files outside the allowed set. With all tools it passed only four Build attempts. The other four involved the exact-balance rule. The [paired report](paired.md) lists gains and losses independently. A favorable total can hide a regression, such as the lower Field score than v4.

Examples from failed code generations include returning only the first word of a two-word diary entry, calculating the wrong timber price, omitting fields in a reply and using a function the sandbox could not call. Inspect the missing function before assuming the cause. Some gaps are in Scout's runtime.

**A correct patch can have an incorrect explanation.** On the nursery price edit at seed 777 the v5 proposal preserved `start = 6`. Its separate explanation said 8. The narrow automated claim check did not catch this. The UI derives the primary summary from the final proposed bytes. It marks generated explanations unverified and keeps action evidence, approval and save outcomes separate. A zero claim count cannot establish truthfulness. Model responses should not drive deployment decisions.

## Independent checks

- [Proposal replay](replay.md) verifies the actual input and reply at each boundary against the digest of the final staged script. It also substitutes two new prices in shared settings and checks that the printed menu and server still agree. A hardcoded price with the field name hidden in a comment is a failing control.
- [Workshop replay](recheck-workshop.md), [Field replay](recheck-field.md) and [current Lua replay](recheck-current.md) use the same stored generations with an updated simulator. The frozen engine could not handle `SetNuiFocusKeepInput`. The new one tracks focus and keyboard input per client sandbox. The v5 focused Workshop result changes from 16/22 to 18/22 on the two sign tests. The model did not change. The scorecard in Settings retains the original comparison.
- The headless panel check runs a local model and Rust harness, stages an edit from `local tax = 2` to `local tax = 3`, checks for zero checkpoints before approval, verifies the displayed summary, approves one file in the test store and executes `/taxrate` through the Lua verifier. The installed file, v4 and v5 all returned `Tax: $3` in this test. It is a small integration check. It does not estimate general accuracy.
- The [implementation record](../implementation.md) covers typed operations, the visual editors, SQL, FXServer and their limits. Programmatic checks have no human study scores or post-change in-game reconnect evidence.

## Data and build provenance

The legacy split grouped projects, known forks and related sources. Of 683 candidate evaluations, 9 had identical answers, 11 had answers embedded in training text and 54 had high overlap. Quarantine left 609 evaluations from 204 families and zero shared family IDs. The installed build's original corpus is unknown. These counts cannot establish what it saw.

The five local candidate exports use the Qwen3.5-4B snapshot in [training.json](training.json). Training used BF16 adapters under WSL on an RTX 4090. v1 continued an existing adapter. v2 started a new one. v3 and v4 continued v2 separately. v5 continued v4 with 2,952 examples, 1,372 tool responses and one epoch. Its learning rate was 0.000014 over 1,461 steps. Training took about 28 minutes with 13.0 GB peak allocated GPU memory. The jobs supervised assistant tokens. The tool traces came from scripted teaching turns with real Rust tool responses in disposable projects. They do not represent organic user requests. No participant logs were collected.

The local exports use llama.cpp b13051 and Q4_K_M with Q6_K embedding and output and Q8_0 overrides. [Reference hashes](reference.json) identify the measured base and installed files. [Training hashes](training.json) include the exported candidate weights and available data, adapter, template and trainer records. Raw datasets, model files, completions and private traces stay in the separate training checkout.

## Compare the runs

All seven models used the same loopback server, 8,192-token context and one model slot for each suite. The main comparison uses seeds 115 and 777. Subsequent harness changes used the same verifier and task definitions. The first run is an archived engineering baseline and may differ from the originally installed app. The main cases were used during development.

| Run | Scope |
| --- | --- |
| [First comparison](model-results.md) | Initial archived harness and fixed code, manifest and edit tasks |
| [Revised](revised/model-results.md) | Updated harness behavior |
| [Intent routing](final/model-results.md) | Improved initial tool selection |
| [File lookup](grounded/model-results.md) | Nearby names after a failed lookup and evidence checks |
| [Current](current/model-results.md) | File-based proposal summaries and separate model explanations |
| [Field](field-results.md) | Twelve projects frozen before v4 |
| [Workshop](workshop-results.md) | Eleven projects at seeds 203 and 1097. The `crossing` family was excluded before inference because its identifier overlapped earlier material. |

Use [paired.json](paired.json) for the grade digests, per-tool counts, unsolved cases and matched comparisons. The seven reports represent 5,586 attempts including repeat seeds, direct runs and successive harnesses. Do not add their pass counts into a single accuracy rate.

## Reproduce

Follow [the matching training instructions](https://github.com/BryceCanyonCounty/scout-model-training/blob/140f1f1b634e2d2283b839be47a0f35e3c415468/STUDIO.md) in the separate `scout-model-training` checkout for private preparation, training, controls and benchmark commands. Use fresh run directories. The following IDE commands work without private evaluation traces except for the last command, which requires the sibling artifacts and matching summaries.

```powershell
npm.cmd run test:evaluation
npm.cmd run build
npm.cmd run test:templates
npm.cmd run test:model-ui
npm.cmd run report:evaluation
```

The model panel check needs the local server binary and GGUF. Set `SCOUT_TEST_GGUF` to a trusted alternative file to try another artifact. Keep a copy of the original verifier when rebuilding. The paired report rejects mismatched model hashes, tasks, seeds, run pins and per-task summaries. Regenerating it changes the scorecard bundled by the next IDE build.

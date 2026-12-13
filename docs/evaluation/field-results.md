# Additional frozen Lua tasks

Twelve new synthetic client and server tasks were frozen before building the fourth training set. Each includes callback-level assertions, a known passing control and a loadable negative control. The four local curricula were checked for matching family IDs, exact prompts and exact reference solutions after whitespace normalization. Related programming patterns may still overlap. The installed model’s original data is unknown.

Each model answered at seeds 115 and 777. The Rust runs use Plan with no project, once with focused tools and once with all tools. Direct uses the code prompt alone. All run against the same verifier. A pass means the code met those checks. No live game, edit acceptance or unsupervised deployment is assessed.

| Model | Scope | Passed | Median s | p95 s | First tool s | Tool successes | Failed calls | Repeats | Claim flags |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Base | direct | 1/24 | 1.26 | 2.84 | — | — | 0 | 0 | 2 |
| Base | focused | 0/24 | 2.28 | 9.92 | — | — | 0 | 0 | 0 |
| Base | all | 0/24 | 2.31 | 9.40 | 5.47 | 9/9 | 0 | 0 | 0 |
| Installed | direct | 0/24 | 0.45 | 3.70 | — | — | 0 | 0 | 0 |
| Installed | focused | 0/24 | 1.93 | 6.41 | 1.95 | 46/84 | 38 | 16 | 0 |
| Installed | all | 1/24 | 1.83 | 5.12 | 0.60 | 33/65 | 32 | 16 | 0 |
| v1 | direct | 7/24 | 0.45 | 0.58 | — | — | 0 | 0 | 0 |
| v1 | focused | 1/24 | 3.28 | 4.80 | 1.60 | 60/166 | 106 | 44 | 0 |
| v1 | all | 1/24 | 2.87 | 3.78 | 1.58 | 48/124 | 76 | 38 | 0 |
| v2 | direct | 12/24 | 0.34 | 0.47 | — | — | 0 | 0 | 0 |
| v2 | focused | 7/24 | 1.18 | 1.84 | — | 12/38 | 26 | 4 | 0 |
| v2 | all | 6/24 | 1.32 | 2.52 | 0.52 | 19/39 | 20 | 0 | 0 |
| v3 | direct | 13/24 | 0.32 | 0.47 | — | — | 0 | 0 | 0 |
| v3 | focused | 2/24 | 1.50 | 2.90 | — | 25/67 | 42 | 12 | 0 |
| v3 | all | 1/24 | 1.33 | 3.19 | 0.52 | 29/62 | 33 | 2 | 0 |
| v4 | direct | 14/24 | 0.33 | 0.64 | — | — | 0 | 0 | 0 |
| v4 | focused | 12/24 | 0.51 | 0.65 | — | — | 0 | 0 | 0 |
| v4 | all | 11/24 | 0.48 | 0.59 | — | — | 0 | 0 | 0 |
| v5 | direct | 16/24 | 0.34 | 0.62 | — | — | 0 | 0 | 0 |
| v5 | focused | 11/24 | 0.55 | 0.91 | — | — | 0 | 0 | 0 |
| v5 | all | 10/24 | 0.51 | 0.90 | — | — | 0 | 0 | 0 |

First tool measures the first successful read, lookup, staged edit or action check when present. Claim flags are a limited text screen. The detailed JSON contains counts, digests and aggregate timings only.

## Passes per task

Each cell lists direct, focused and all tools, in order.

| Task | Base | Installed | v1 | v2 | v3 | v4 | v5 |
|---|---|---|---|---|---|---|---|
| lockbox | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| noticeboard | 1/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 1/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| lumbercart | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 1/2 · 1/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 0/2 · 0/2 |
| freight | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| kitchen | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 |
| telegraph | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 1/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| paddock | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 1/2 · 0/2 · 0/2 | 2/2 · 2/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| clockwork | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 1/2 | 0/2 · 0/2 · 0/2 |
| fittingroom | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 1/2 | 2/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 1/2 · 0/2 |
| stationery | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 1/2 · 0/2 | 2/2 · 2/2 · 1/2 | 2/2 · 2/2 · 0/2 | 0/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| bunkhouse | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 1/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 |
| lostfound | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |

## Frozen checks

Task SHA-256 · `15d514063bbe7be4ac9afb9eb67362ba1efeb33ad53c263252ded16c9464dd40`

Verifier SHA-256 · `321b13954c511f53ac398e71fc8f2aba933e32f0f666884fd41f4fd85aa39961`

Harness SHA-256 · `dcbf44343057a2249ecec9e9c7ece2cb153ef11fe75df9559d93a7ec7fa71b70`

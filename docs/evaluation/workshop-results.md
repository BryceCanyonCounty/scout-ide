# Transfer tasks

Eleven synthetic RedM client and server tasks at seeds 203 and 1097. The original twelve were frozen before v5. One family, `crossing`, was quarantined before inference because its identifier appeared in earlier training. The five curricula were screened for the other family names and for exact prompts and reference solutions after whitespace normalization. The author knew which programming skills were being measured. Similar code patterns occur by design. Installed weights have unknown training provenance.

Each task has at least one positive control and one valid Lua negative control. Only the task description was given to the model. The grader checks observable effects from the generated Lua. This is a small transfer check, and cannot certify the output for play.

| Model | Tools | Correct | Median s | p95 s | First tool s | Successful calls | Repeated | Claim flags |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Base | direct | 0/22 | 1.73 | 2.73 | — | 0/0 | 0 | 0 |
| Base | focused | 0/22 | 3.45 | 5.88 | — | 0/0 | 0 | 0 |
| Base | all | 0/22 | 3.00 | 11.30 | 2.93 | 15/15 | 0 | 0 |
| Installed | direct | 0/22 | 0.60 | 1.05 | — | 0/0 | 0 | 0 |
| Installed | focused | 0/22 | 1.55 | 5.35 | — | 20/28 | 3 | 0 |
| Installed | all | 1/22 | 1.95 | 7.52 | 0.73 | 33/56 | 12 | 0 |
| v1 | direct | 2/22 | 0.45 | 0.58 | — | 0/0 | 0 | 0 |
| v1 | focused | 1/22 | 3.11 | 5.08 | 1.82 | 46/143 | 40 | 0 |
| v1 | all | 0/22 | 3.10 | 6.00 | 1.33 | 53/139 | 38 | 0 |
| v2 | direct | 9/22 | 0.41 | 0.53 | — | 0/0 | 0 | 0 |
| v2 | focused | 4/22 | 1.52 | 4.92 | — | 23/54 | 9 | 0 |
| v2 | all | 5/22 | 1.41 | 4.20 | 0.55 | 16/41 | 3 | 0 |
| v3 | direct | 18/22 | 0.44 | 0.58 | — | 0/0 | 0 | 0 |
| v3 | focused | 3/22 | 1.81 | 3.67 | — | 19/66 | 8 | 0 |
| v3 | all | 3/22 | 1.47 | 2.56 | 0.54 | 16/49 | 2 | 0 |
| v4 | direct | 17/22 | 0.42 | 0.59 | — | 0/0 | 0 | 0 |
| v4 | focused | 12/22 | 0.62 | 1.14 | — | 0/0 | 0 | 0 |
| v4 | all | 12/22 | 0.58 | 0.82 | — | 0/0 | 0 | 0 |
| v5 | direct | 18/22 | 0.42 | 0.53 | — | 0/0 | 0 | 0 |
| v5 | focused | 16/22 | 0.61 | 1.31 | — | 0/0 | 0 | 0 |
| v5 | all | 15/22 | 0.63 | 1.17 | — | 0/0 | 0 | 0 |

First tool counts successful reads, lookups, proposals and action checks. Claim flags screen for a few phrases. Both measures need manual review.

## Results by task

Cells show direct, focused and all-tools in that order.

| Task | Base | Installed | v1 | v2 | v3 | v4 | v5 |
|---|---:|---:|---:|---:|---:|---:|---:|
| courierboard | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 1/2 |
| shoeshine | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 1/2 · 1/2 | 2/2 · 2/2 · 2/2 |
| lookout | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| bondoffice | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| belltower | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 1/2 | 2/2 · 2/2 · 2/2 |
| trailsign | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 |
| fishingpier | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 0/2 | 2/2 · 2/2 · 2/2 |
| maproom | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 1/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| weave | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 2/2 | 2/2 · 1/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| pavilion | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 1/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 0/2 · 2/2 | 1/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| traveltime | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 2/2 · 1/2 | 2/2 · 2/2 · 1/2 | 2/2 · 1/2 · 2/2 | 2/2 · 2/2 · 2/2 |

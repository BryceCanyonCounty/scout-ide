# Additional proposal checks

These checks revisit the Build successes in the [current comparison](current/model-results.md). The inputs were chosen after inference. They do not change the frozen grades. A dash means there was no passing proposal to check.

- **Boundary** requires all three observed replies against the final proposal digest. Each must contain the correct player, decision and unchanged quote.
- **Price** changes just the shared price to $3 and then $19. The command must print that price, preserve the other product, send the request and return the right quotes below, at and above the new price. The original strict comparison must remain intact.

The controls reject a hardcoded label that mentions the field in a comment, a changed file after simulation and an incorrect quote. The [audit data](replay.json) includes hashes of the private grades and the checker.

| Model | Tools | Original Build passes | Boundary retained | Price retained |
|---|---|---:|---:|---:|
| Base | focused | 0/8 | — | — |
| Base | all | 0/8 | — | — |
| Installed | focused | 0/8 | — | — |
| Installed | all | 0/8 | — | — |
| v1 | focused | 0/8 | — | — |
| v1 | all | 0/8 | — | — |
| v2 | focused | 0/8 | — | — |
| v2 | all | 0/8 | — | — |
| v3 | focused | 1/8 | — | 1/1 |
| v3 | all | 1/8 | — | 1/1 |
| v4 | focused | 8/8 | 4/4 | 4/4 |
| v4 | all | 4/8 | — | 4/4 |
| v5 | focused | 8/8 | 4/4 | 4/4 |
| v5 | all | 4/8 | — | 4/4 |

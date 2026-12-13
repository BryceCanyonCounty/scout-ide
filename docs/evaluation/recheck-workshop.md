# Lua replay · workshop

These checks run stored generations again with a different Lua verifier. Each row uses the same response bytes, test inputs and pass criteria. No additional inference or training took place. Original reports and scores in Settings remain tied to the original verifier. Changes below concern what the simulator accepts.

The units are individual attempts. The last two columns identify the task and seed. The [record](recheck-workshop.json) pins both executables and the original grades.

| Model | Tools | Original | Replayed | Gained | Lost |
|---|---|---:|---:|---|---|
| Base | direct | 0/22 | 0/22 | — | — |
| Base | focused | 0/22 | 0/22 | — | — |
| Base | all | 0/22 | 0/22 | — | — |
| Installed | direct | 0/22 | 0/22 | — | — |
| Installed | focused | 0/22 | 0/22 | — | — |
| Installed | all | 1/22 | 1/22 | — | — |
| v1 | direct | 2/22 | 2/22 | — | — |
| v1 | focused | 1/22 | 1/22 | — | — |
| v1 | all | 0/22 | 0/22 | — | — |
| v2 | direct | 9/22 | 9/22 | — | — |
| v2 | focused | 4/22 | 4/22 | — | — |
| v2 | all | 5/22 | 5/22 | — | — |
| v3 | direct | 18/22 | 18/22 | — | — |
| v3 | focused | 3/22 | 3/22 | — | — |
| v3 | all | 3/22 | 3/22 | — | — |
| v4 | direct | 17/22 | 17/22 | — | — |
| v4 | focused | 12/22 | 14/22 | trailsign / 203, trailsign / 1097 | — |
| v4 | all | 12/22 | 14/22 | trailsign / 203, trailsign / 1097 | — |
| v5 | direct | 18/22 | 18/22 | — | — |
| v5 | focused | 16/22 | 18/22 | trailsign / 203, trailsign / 1097 | — |
| v5 | all | 15/22 | 17/22 | trailsign / 203, trailsign / 1097 | — |

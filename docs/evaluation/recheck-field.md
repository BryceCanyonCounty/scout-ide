# Lua replay · field

These checks run stored generations again with a different Lua verifier. Each row uses the same response bytes, test inputs and pass criteria. No additional inference or training took place. Original reports and scores in Settings remain tied to the original verifier. Changes below concern what the simulator accepts.

The units are individual attempts. The last two columns identify the task and seed. The [record](recheck-field.json) pins both executables and the original grades.

| Model | Tools | Original | Replayed | Gained | Lost |
|---|---|---:|---:|---|---|
| Base | direct | 1/24 | 1/24 | — | — |
| Base | focused | 0/24 | 0/24 | — | — |
| Base | all | 0/24 | 0/24 | — | — |
| Installed | direct | 0/24 | 0/24 | — | — |
| Installed | focused | 0/24 | 0/24 | — | — |
| Installed | all | 1/24 | 1/24 | — | — |
| v1 | direct | 7/24 | 7/24 | — | — |
| v1 | focused | 1/24 | 1/24 | — | — |
| v1 | all | 1/24 | 1/24 | — | — |
| v2 | direct | 12/24 | 12/24 | — | — |
| v2 | focused | 7/24 | 7/24 | — | — |
| v2 | all | 6/24 | 6/24 | — | — |
| v3 | direct | 13/24 | 13/24 | — | — |
| v3 | focused | 2/24 | 2/24 | — | — |
| v3 | all | 1/24 | 1/24 | — | — |
| v4 | direct | 14/24 | 14/24 | — | — |
| v4 | focused | 12/24 | 12/24 | — | — |
| v4 | all | 11/24 | 11/24 | — | — |
| v5 | direct | 16/24 | 16/24 | — | — |
| v5 | focused | 11/24 | 11/24 | — | — |
| v5 | all | 10/24 | 10/24 | — | — |

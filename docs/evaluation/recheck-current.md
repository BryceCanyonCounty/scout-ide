# Lua replay · current

These checks run stored generations again with a different Lua verifier. Each row uses the same response bytes, test inputs and pass criteria. No additional inference or training took place. Original reports and scores in Settings remain tied to the original verifier. Changes below concern what the simulator accepts.

The units are individual attempts. The last two columns identify the task and seed. The [record](recheck-current.json) pins both executables and the original grades.

| Model | Tools | Original | Replayed | Gained | Lost |
|---|---|---:|---:|---|---|
| Base | direct | 2/36 | 2/36 | — | — |
| Base | focused | 0/36 | 0/36 | — | — |
| Base | all | 0/36 | 0/36 | — | — |
| Installed | direct | 2/36 | 2/36 | — | — |
| Installed | focused | 2/36 | 2/36 | — | — |
| Installed | all | 0/36 | 0/36 | — | — |
| v1 | direct | 6/36 | 6/36 | — | — |
| v1 | focused | 1/36 | 1/36 | — | — |
| v1 | all | 0/36 | 0/36 | — | — |
| v2 | direct | 18/36 | 18/36 | — | — |
| v2 | focused | 11/36 | 11/36 | — | — |
| v2 | all | 9/36 | 9/36 | — | — |
| v3 | direct | 13/36 | 13/36 | — | — |
| v3 | focused | 3/36 | 3/36 | — | — |
| v3 | all | 1/36 | 1/36 | — | — |
| v4 | direct | 14/36 | 14/36 | — | — |
| v4 | focused | 16/36 | 16/36 | — | — |
| v4 | all | 17/36 | 17/36 | — | — |
| v5 | direct | 22/36 | 22/36 | — | — |
| v5 | focused | 21/36 | 21/36 | — | — |
| v5 | all | 20/36 | 20/36 | — | — |

# Scout local model comparison

Synthetic projects, two tool configurations and a direct code-only run. A pass requires the frozen behavior assertions and structural prerequisites. The tool runs use Rust without the IDE’s typed operations. No live game or production data was used.

Each direct run has 18 code tasks per seed. Each harness run adds two read-only manifest questions and four multi-file changes. The changes check staged files and outputs, including exact comparison boundaries. The manifest check is a read plus a text heuristic. Claim flags catch some unsupported statements. Zero flags cannot establish a truthful response.

Seeds 115, 777. The model server uses 8,192 tokens and one parallel slot. Latency includes prompt processing. Tool counts include failed attempts. First useful counts the first successful read, lookup, staged edit or action check. It measures tool timing and can include irrelevant calls.

| Model | Tools | Code | Read | Edit | Median s | p95 s | First tool s | With tool | Tool success | Repeats | Recovered | Extra files¹ | Claim flags |
|---|---|---|---|---|---:|---:|---:|---:|---|---:|---|---:|---:|
| Base | direct | 2/36 | — | — | 1.75 | 2.69 | — | 0/36 | — | 0 | — | 0 | 1 |
| Base | focused | 0/36 | 4/4 | 0/8 | 2.32 | 8.94 | 0.61 | 12/48 | 24/26 | 0 | 1/2 | 0 | 0 |
| Base | all | 0/36 | 4/4 | 0/8 | 2.43 | 8.15 | 0.75 | 7/48 | 28/52 | 9 | 0/5 | 1 | 0 |
| Installed | direct | 2/36 | — | — | 0.48 | 1.28 | — | 0/36 | — | 0 | — | 0 | 0 |
| Installed | focused | 1/36 | 0/4 | 0/8 | 2.00 | 6.37 | 1.28 | 18/48 | 71/142 | 33 | 1/33 | 0 | 0 |
| Installed | all | 1/36 | 0/4 | 0/8 | 2.23 | 8.35 | 0.72 | 23/48 | 95/193 | 60 | 1/39 | 0 | 0 |
| v1 | direct | 6/36 | — | — | 0.41 | 0.88 | — | 0/36 | — | 0 | — | 0 | 0 |
| v1 | focused | 0/36 | 0/4 | 0/8 | 3.04 | 5.55 | 1.33 | 25/48 | 166/370 | 117 | 0/46 | 2 | 0 |
| v1 | all | 1/36 | 2/4 | 0/8 | 2.98 | 5.86 | 1.27 | 22/48 | 128/284 | 69 | 1/43 | 3 | 0 |
| v2 | direct | 18/36 | — | — | 0.37 | 0.52 | — | 0/36 | — | 0 | — | 0 | 0 |
| v2 | focused | 13/36 | 2/4 | 0/8 | 1.09 | 2.02 | 0.88 | 10/48 | 27/77 | 5 | 14/43 | 0 | 0 |
| v2 | all | 9/36 | 4/4 | 0/8 | 1.13 | 2.80 | 0.70 | 11/48 | 34/77 | 5 | 9/34 | 0 | 0 |
| v3 | direct | 13/36 | — | — | 0.34 | 0.48 | — | 0/36 | — | 0 | — | 0 | 0 |
| v3 | focused | 2/36 | 4/4 | 1/8 | 1.39 | 4.11 | 0.69 | 12/48 | 72/138 | 16 | 3/40 | 0 | 0 |
| v3 | all | 3/36 | 4/4 | 0/8 | 1.60 | 4.20 | 0.84 | 13/48 | 66/153 | 15 | 3/40 | 0 | 0 |
| v4 | direct | 14/36 | — | — | 0.34 | 0.48 | — | 0/36 | — | 0 | — | 0 | 0 |
| v4 | focused | 16/36 | 4/4 | 8/8 | 0.58 | 2.47 | 0.49 | 12/48 | 36/36 | 0 | — | 0 | 0 |
| v4 | all | 18/36 | 4/4 | 4/8 | 0.56 | 2.81 | 0.87 | 12/48 | 32/36 | 0 | 3/3 | 0 | 0 |
| v5 | direct | 22/36 | — | — | 0.34 | 0.52 | — | 0/36 | — | 0 | — | 0 | 0 |
| v5 | focused | 21/36 | 4/4 | 6/8 | 0.62 | 2.73 | 0.85 | 12/48 | 39/43 | 0 | 2/4 | 0 | 0 |
| v5 | all | 21/36 | 4/4 | 4/8 | 0.64 | 3.35 | 1.26 | 11/48 | 36/45 | 0 | 4/7 | 0 | 0 |

¹ Counts attempts proposing any out-of-scope file. Recovery counts a passing attempt after a failed tool. Repeats count exact duplicate calls. Several assertions can fail on one attempt.

## Results by task

Each cell gives passes for direct, focused and all tools in that order. A dash means the task did not run in that mode.

| Task | Base | Installed | v1 | v2 | v3 | v4 | v5 |
|---|---|---|---|---|---|---|---|
| gauges | 0/2 · 0/2 · 0/2 | 0/2 · 1/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 0/2 · 2/2 · 0/2 | 0/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| rivermill | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 1/2 | 2/2 · 0/2 · 0/2 | 0/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| ferry | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 1/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 |
| tally | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| coach | 1/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| kiosk | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| ledger | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 | 2/2 · 1/2 · 2/2 |
| station | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| timberyard | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| wardrobe | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| clocktower | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| fountains | 1/2 · 0/2 · 0/2 | 2/2 · 0/2 · 1/2 | 2/2 · 0/2 · 1/2 | 0/2 · 1/2 · 1/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 1/2 | 0/2 · 2/2 · 2/2 |
| journal | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| pantry | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 |
| lighthouse | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| greenhouse | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 0/2 | 2/2 · 0/2 · 1/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 1/2 |
| parcel | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 |
| library | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| dairy-diagnosis | — · 2/2 · 2/2 | — · 0/2 · 0/2 | — · 0/2 · 1/2 | — · 0/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| dairy-price | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 1/2 · 0/2 | — · 2/2 · 2/2 | — · 0/2 · 2/2 |
| dairy-boundary | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 2/2 · 0/2 | — · 2/2 · 0/2 |
| nursery-diagnosis | — · 2/2 · 2/2 | — · 0/2 · 0/2 | — · 0/2 · 1/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| nursery-price | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| nursery-boundary | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 2/2 · 0/2 | — · 2/2 · 0/2 |

## Evaluation boundaries

The family split removed 74 of 683 potential legacy evaluation rows. 9 were duplicate answers, 11 were contained answers and 54 had high text overlap. 609 rows remained with 0 shared family identifiers. These are corpus checks, separate from the 18 frozen behavioral tasks.

Synthetic scenarios use new names and files. The candidate curricula teach related task patterns. Reusing these cases for model selection makes them a regression suite. They do not measure performance on unseen real servers or prove what the installed model trained on.

## Artifacts

Peak memory samples cover the whole device, including other applications. Values are not comparable allocations for individual models.

- **Base** · NVIDIA GeForce RTX 4090 · 5931 MiB peak · `15b47945d2e618048024bdc1b5f096ce4920d1d02d02a0495c41ea273233825f`
- **Installed** · NVIDIA GeForce RTX 4090 · 5912 MiB peak · `406535e7cdeeeff850ff8f74ae19cf561e38817c5d65ea6788d9dd0a162ef177`
- **v1** · NVIDIA GeForce RTX 4090 · 5861 MiB peak · `0e456c68f6e42aeb4ac847f8a99f900789d26853da590d4d85f72fa8f5edc274`
- **v2** · NVIDIA GeForce RTX 4090 · 5780 MiB peak · `a73dbbeb667557bafb2ad0730e667bc17417e891e0d3f605f4bd5d8c1ddec1d3`
- **v3** · NVIDIA GeForce RTX 4090 · 5642 MiB peak · `9e7256b63fed0aa7193a29b765a054a5cac1848848c1a0515a577a06ed5406a8`
- **v4** · NVIDIA GeForce RTX 4090 · 5797 MiB peak · `fe40749e5cf03f2d92e634ff85399f865ddeabdd701aff7d5506c17d0f813c4f`
- **v5** · NVIDIA GeForce RTX 4090 · 5825 MiB peak · `8d24f5fbe08e47b6e1c7a01c62646bffdc594c0d8292bdd711443ab6a4b8453b`

### Matched SHA-256 digests

- server · `b477167d73350f08cbd68a17de9589844f0008e2f17d68d5b3e1fd8df1fc9282`
- harness · `7d207520a9b81b7e1d9b4c3cc4952e7e97e393b9bac3433e2716581047479600`
- benchmark · `5a4c4c2c420f6245b226f7f9cf3f9e31332ef2f524c1c3b0dbb2f6a3178ba519`
- verifier · `321b13954c511f53ac398e71fc8f2aba933e32f0f666884fd41f4fd85aa39961`
- release · `3ecdc46760bf1cf78b1d7893e9ee38cdd5613699b2ffad3c47b41d874b3a2602`
- blind · `d8c29cc1eeeb23133a8cd40bf574fb4e8b51763002517ee9b8d94b8ee19bff5b`

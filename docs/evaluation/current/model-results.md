# Scout local model comparison

Synthetic projects, two tool configurations and a direct code-only run. A pass requires the frozen behavior assertions and structural prerequisites. The tool runs use Rust without the IDE’s typed operations. No live game or production data was used.

Each direct run has 18 code tasks per seed. Each harness run adds two read-only manifest questions and four multi-file changes. The changes check staged files and outputs, including exact comparison boundaries. The manifest check is a read plus a text heuristic. Claim flags catch some unsupported statements. Zero flags cannot establish a truthful response.

Seeds 115, 777. The model server uses 8,192 tokens and one parallel slot. Latency includes prompt processing. Tool counts include failed attempts. First useful counts the first successful read, lookup, staged edit or action check. It measures tool timing and can include irrelevant calls.

| Model | Tools | Code | Read | Edit | Median s | p95 s | First tool s | With tool | Tool success | Repeats | Recovered | Extra files¹ | Claim flags |
|---|---|---|---|---|---:|---:|---:|---:|---|---:|---|---:|---:|
| Base | direct | 2/36 | — | — | 1.72 | 2.73 | — | 0/36 | — | 0 | — | 0 | 1 |
| Base | focused | 0/36 | 4/4 | 0/8 | 2.20 | 13.93 | 0.62 | 12/48 | 17/17 | 0 | — | 0 | 0 |
| Base | all | 0/36 | 4/4 | 0/8 | 2.43 | 9.44 | 1.09 | 8/48 | 19/29 | 2 | 0/4 | 1 | 0 |
| Installed | direct | 2/36 | — | — | 0.52 | 1.34 | — | 0/36 | — | 0 | — | 0 | 0 |
| Installed | focused | 2/36 | 3/4 | 0/8 | 2.33 | 11.34 | 1.08 | 24/48 | 88/165 | 44 | 5/32 | 0 | 0 |
| Installed | all | 0/36 | 2/4 | 0/8 | 1.81 | 13.34 | 0.81 | 26/48 | 98/198 | 46 | 2/38 | 0 | 0 |
| v1 | direct | 6/36 | — | — | 0.43 | 0.97 | — | 0/36 | — | 0 | — | 0 | 0 |
| v1 | focused | 1/36 | 3/4 | 0/8 | 2.95 | 9.56 | 0.99 | 28/48 | 172/358 | 120 | 4/46 | 3 | 0 |
| v1 | all | 0/36 | 4/4 | 0/8 | 2.71 | 11.19 | 1.14 | 25/48 | 146/294 | 89 | 4/43 | 3 | 0 |
| v2 | direct | 18/36 | — | — | 0.38 | 0.52 | — | 0/36 | — | 0 | — | 0 | 0 |
| v2 | focused | 11/36 | 4/4 | 0/8 | 1.19 | 5.12 | 0.89 | 12/48 | 40/97 | 15 | 15/42 | 0 | 0 |
| v2 | all | 9/36 | 4/4 | 0/8 | 1.11 | 3.59 | 0.68 | 12/48 | 35/83 | 5 | 9/33 | 0 | 0 |
| v3 | direct | 13/36 | — | — | 0.34 | 0.50 | — | 0/36 | — | 0 | — | 0 | 0 |
| v3 | focused | 3/36 | 4/4 | 1/8 | 1.45 | 3.71 | 0.69 | 11/48 | 63/131 | 15 | 4/40 | 1 | 0 |
| v3 | all | 1/36 | 4/4 | 1/8 | 1.61 | 3.79 | 0.85 | 12/48 | 55/134 | 9 | 2/40 | 0 | 0 |
| v4 | direct | 14/36 | — | — | 0.36 | 0.52 | — | 0/36 | — | 0 | — | 0 | 0 |
| v4 | focused | 16/36 | 4/4 | 8/8 | 0.59 | 2.71 | 0.53 | 12/48 | 38/38 | 0 | — | 0 | 0 |
| v4 | all | 17/36 | 4/4 | 4/8 | 0.60 | 2.66 | 0.82 | 12/48 | 28/31 | 0 | 3/3 | 0 | 0 |
| v5 | direct | 22/36 | — | — | 0.33 | 0.50 | — | 0/36 | — | 0 | — | 0 | 0 |
| v5 | focused | 21/36 | 4/4 | 8/8 | 0.61 | 2.62 | 0.68 | 12/48 | 36/40 | 0 | 4/4 | 0 | 0 |
| v5 | all | 20/36 | 4/4 | 4/8 | 0.64 | 2.69 | 0.83 | 12/48 | 28/34 | 0 | 4/6 | 0 | 0 |

¹ Counts attempts proposing any out-of-scope file. Recovery counts a passing attempt after a failed tool. Repeats count exact duplicate calls. Several assertions can fail on one attempt.

## Results by task

Each cell gives passes for direct, focused and all tools in that order. A dash means the task did not run in that mode.

| Task | Base | Installed | v1 | v2 | v3 | v4 | v5 |
|---|---|---|---|---|---|---|---|
| gauges | 0/2 · 0/2 · 0/2 | 0/2 · 2/2 · 0/2 | 2/2 · 1/2 · 0/2 | 2/2 · 2/2 · 2/2 | 0/2 · 2/2 · 0/2 | 0/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| rivermill | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 0/2 | 2/2 · 0/2 · 0/2 | 0/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| ferry | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 1/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 |
| tally | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| coach | 1/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| kiosk | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| ledger | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 1/2 · 2/2 |
| station | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 0/2 · 1/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| timberyard | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| wardrobe | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| clocktower | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| fountains | 1/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 0/2 · 1/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 2/2 · 0/2 |
| journal | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| pantry | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 |
| lighthouse | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 |
| greenhouse | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 2/2 · 1/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| parcel | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 1/2 | 0/2 · 0/2 · 0/2 |
| library | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 0/2 · 0/2 | 0/2 · 0/2 · 0/2 | 2/2 · 2/2 · 2/2 | 2/2 · 2/2 · 2/2 |
| dairy-diagnosis | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 1/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| dairy-price | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 1/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| dairy-boundary | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 2/2 · 0/2 | — · 2/2 · 0/2 |
| nursery-diagnosis | — · 2/2 · 2/2 | — · 1/2 · 0/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| nursery-price | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 1/2 · 0/2 | — · 2/2 · 2/2 | — · 2/2 · 2/2 |
| nursery-boundary | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 0/2 · 0/2 | — · 2/2 · 0/2 | — · 2/2 · 0/2 |

## Evaluation boundaries

The family split removed 74 of 683 potential legacy evaluation rows. 9 were duplicate answers, 11 were contained answers and 54 had high text overlap. 609 rows remained with 0 shared family identifiers. These are corpus checks, separate from the 18 frozen behavioral tasks.

Synthetic scenarios use new names and files. The candidate curricula teach related task patterns. Reusing these cases for model selection makes them a regression suite. They do not measure performance on unseen real servers or prove what the installed model trained on.

## Artifacts

Peak memory samples cover the whole device, including other applications. Values are not comparable allocations for individual models.

- **Base** · NVIDIA GeForce RTX 4090 · 5899 MiB peak · `15b47945d2e618048024bdc1b5f096ce4920d1d02d02a0495c41ea273233825f`
- **Installed** · NVIDIA GeForce RTX 4090 · 6310 MiB peak · `406535e7cdeeeff850ff8f74ae19cf561e38817c5d65ea6788d9dd0a162ef177`
- **v1** · NVIDIA GeForce RTX 4090 · 5977 MiB peak · `0e456c68f6e42aeb4ac847f8a99f900789d26853da590d4d85f72fa8f5edc274`
- **v2** · NVIDIA GeForce RTX 4090 · 5722 MiB peak · `a73dbbeb667557bafb2ad0730e667bc17417e891e0d3f605f4bd5d8c1ddec1d3`
- **v3** · NVIDIA GeForce RTX 4090 · 5705 MiB peak · `9e7256b63fed0aa7193a29b765a054a5cac1848848c1a0515a577a06ed5406a8`
- **v4** · NVIDIA GeForce RTX 4090 · 6001 MiB peak · `fe40749e5cf03f2d92e634ff85399f865ddeabdd701aff7d5506c17d0f813c4f`
- **v5** · NVIDIA GeForce RTX 4090 · 5971 MiB peak · `8d24f5fbe08e47b6e1c7a01c62646bffdc594c0d8292bdd711443ab6a4b8453b`

### Matched SHA-256 digests

- server · `b477167d73350f08cbd68a17de9589844f0008e2f17d68d5b3e1fd8df1fc9282`
- harness · `490064b0fc398cd4f95da33f2890c32a6f268fa28db2457d3d96af3e75edd1a6`
- benchmark · `5a4c4c2c420f6245b226f7f9cf3f9e31332ef2f524c1c3b0dbb2f6a3178ba519`
- verifier · `321b13954c511f53ac398e71fc8f2aba933e32f0f666884fd41f4fd85aa39961`
- release · `3ecdc46760bf1cf78b1d7893e9ee38cdd5613699b2ffad3c47b41d874b3a2602`
- blind · `d8c29cc1eeeb23133a8cd40bf574fb4e8b51763002517ee9b8d94b8ee19bff5b`

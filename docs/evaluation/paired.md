# Matched outcomes

Each row pairs the same task, mode and seed. A gain means only the second run passed. A loss means only the first run passed. The same net score can conceal changes in both directions. Each task has two seeds.

Only aggregate counts, task names and digests leave the evaluation folder. The [machine-readable report](paired.json) includes per-tool counts, runs with repeated calls, unexpected edits, claim flags, recovery and pointers by digest. The individual suite reports include timings and scoring details.

The first four comparisons hold the model and fixtures constant and change the harness executable. Generation can still vary between runs. Direct generations bypass the harness and help show that variation. Field and workshop results come from distinct frozen suites, so compare models within each suite.

## Original to revised harness

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Installed | direct | 2 | 34 | 0 | 0 |
| Installed | focused | 1 | 47 | 0 | 0 |
| Installed | all | 0 | 47 | **1** · fountains / 115 | 0 |
| Base | direct | 2 | 34 | 0 | 0 |
| Base | focused | 4 | 44 | 0 | 0 |
| Base | all | 4 | 44 | 0 | 0 |
| v1 | direct | 6 | 30 | 0 | 0 |
| v1 | focused | 0 | 48 | 0 | 0 |
| v1 | all | 0 | 45 | **3** · dairy-diagnosis / 777, fountains / 777, nursery-diagnosis / 115 | 0 |
| v2 | direct | 18 | 18 | 0 | 0 |
| v2 | focused | 15 | 31 | 0 | **2** · dairy-diagnosis / 115, dairy-diagnosis / 777 |
| v2 | all | 11 | 32 | **2** · fountains / 777, timberyard / 115 | **3** · greenhouse / 115, rivermill / 777, wardrobe / 115 |
| v3 | direct | 13 | 23 | 0 | 0 |
| v3 | focused | 6 | 39 | **1** · dairy-price / 115 | **2** · greenhouse / 115, nursery-price / 777 |
| v3 | all | 4 | 38 | **3** · fountains / 777, greenhouse / 777, ledger / 115 | **3** · dairy-price / 115, fountains / 115, nursery-boundary / 115 |
| v4 | direct | 14 | 22 | 0 | 0 |
| v4 | focused | 28 | 19 | 0 | **1** · fountains / 115 |
| v4 | all | 24 | 22 | **2** · fountains / 115, parcel / 115 | 0 |
| v5 | direct | 22 | 14 | 0 | 0 |
| v5 | focused | 29 | 15 | **2** · nursery-price / 115, nursery-price / 777 | **2** · dairy-price / 115, ledger / 115 |
| v5 | all | 28 | 18 | **1** · fountains / 115 | **1** · greenhouse / 115 |

## Revised to intent routing

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Installed | direct | 2 | 34 | 0 | 0 |
| Installed | focused | 0 | 47 | 0 | **1** · gauges / 115 |
| Installed | all | 0 | 46 | **1** · fountains / 777 | **1** · fountains / 115 |
| Base | direct | 2 | 34 | 0 | 0 |
| Base | focused | 4 | 44 | 0 | 0 |
| Base | all | 4 | 44 | 0 | 0 |
| v1 | direct | 6 | 30 | 0 | 0 |
| v1 | focused | 0 | 48 | 0 | 0 |
| v1 | all | 0 | 45 | 0 | **3** · dairy-diagnosis / 777, fountains / 777, nursery-diagnosis / 115 |
| v2 | direct | 18 | 18 | 0 | 0 |
| v2 | focused | 14 | 30 | **3** · dairy-diagnosis / 115, dairy-diagnosis / 777, fountains / 115 | **1** · wardrobe / 115 |
| v2 | all | 12 | 33 | **2** · greenhouse / 115, wardrobe / 115 | **1** · timberyard / 115 |
| v3 | direct | 13 | 23 | 0 | 0 |
| v3 | focused | 6 | 38 | **3** · greenhouse / 115, greenhouse / 777, nursery-price / 777 | **1** · dairy-price / 115 |
| v3 | all | 4 | 40 | **1** · nursery-price / 115 | **3** · fountains / 777, greenhouse / 777, ledger / 115 |
| v4 | direct | 14 | 22 | 0 | 0 |
| v4 | focused | 27 | 20 | 0 | **1** · greenhouse / 115 |
| v4 | all | 25 | 21 | **1** · dairy-boundary / 115 | **1** · fountains / 115 |
| v5 | direct | 22 | 14 | 0 | 0 |
| v5 | focused | 30 | 14 | **3** · dairy-price / 115, dairy-price / 777, ledger / 115 | **1** · nursery-price / 777 |
| v5 | all | 29 | 17 | **2** · greenhouse / 115, parcel / 115 | 0 |

## Intent routing to file lookup hints

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Installed | direct | 2 | 34 | 0 | 0 |
| Installed | focused | 0 | 42 | **6** · dairy-diagnosis / 115, dairy-diagnosis / 777, gauges / 115, gauges / 777, nursery-diagnosis / 115, nursery-diagnosis / 777 | 0 |
| Installed | all | 0 | 46 | **1** · nursery-diagnosis / 777 | **1** · fountains / 777 |
| Base | direct | 2 | 34 | 0 | 0 |
| Base | focused | 4 | 44 | 0 | 0 |
| Base | all | 4 | 43 | **1** · coach / 777 | 0 |
| v1 | direct | 6 | 30 | 0 | 0 |
| v1 | focused | 0 | 45 | **3** · dairy-diagnosis / 115, nursery-diagnosis / 115, nursery-diagnosis / 777 | 0 |
| v1 | all | 0 | 45 | **3** · dairy-diagnosis / 115, nursery-diagnosis / 115, nursery-diagnosis / 777 | 0 |
| v2 | direct | 18 | 18 | 0 | 0 |
| v2 | focused | 16 | 30 | **1** · wardrobe / 115 | **1** · fountains / 115 |
| v2 | all | 11 | 30 | **4** · greenhouse / 777, rivermill / 777, timberyard / 115, wardrobe / 777 | **3** · fountains / 777, rivermill / 115, wardrobe / 115 |
| v3 | direct | 13 | 23 | 0 | 0 |
| v3 | focused | 8 | 39 | 0 | **1** · greenhouse / 777 |
| v3 | all | 5 | 41 | **2** · fountains / 777, station / 777 | 0 |
| v4 | direct | 14 | 22 | 0 | 0 |
| v4 | focused | 27 | 20 | **1** · greenhouse / 115 | 0 |
| v4 | all | 24 | 22 | 0 | **2** · dairy-boundary / 115, parcel / 115 |
| v5 | direct | 22 | 14 | 0 | 0 |
| v5 | focused | 33 | 14 | **1** · nursery-price / 777 | 0 |
| v5 | all | 31 | 17 | 0 | 0 |

## File lookup hints to evidence-based proposal summaries

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Installed | direct | 2 | 34 | 0 | 0 |
| Installed | focused | 5 | 42 | 0 | **1** · nursery-diagnosis / 115 |
| Installed | all | 0 | 45 | **2** · dairy-diagnosis / 115, dairy-diagnosis / 777 | **1** · nursery-diagnosis / 777 |
| Base | direct | 2 | 34 | 0 | 0 |
| Base | focused | 4 | 44 | 0 | 0 |
| Base | all | 4 | 43 | 0 | **1** · coach / 777 |
| v1 | direct | 6 | 30 | 0 | 0 |
| v1 | focused | 3 | 44 | **1** · gauges / 115 | 0 |
| v1 | all | 3 | 44 | **1** · dairy-diagnosis / 777 | 0 |
| v2 | direct | 18 | 18 | 0 | 0 |
| v2 | focused | 14 | 30 | **1** · fountains / 115 | **3** · fountains / 777, greenhouse / 115, greenhouse / 777 |
| v2 | all | 11 | 31 | **2** · timberyard / 777, wardrobe / 115 | **4** · greenhouse / 115, greenhouse / 777, rivermill / 777, timberyard / 115 |
| v3 | direct | 13 | 23 | 0 | 0 |
| v3 | focused | 8 | 40 | 0 | 0 |
| v3 | all | 5 | 40 | **1** · dairy-price / 115 | **2** · fountains / 777, nursery-price / 115 |
| v4 | direct | 14 | 22 | 0 | 0 |
| v4 | focused | 28 | 20 | 0 | 0 |
| v4 | all | 24 | 23 | **1** · parcel / 115 | 0 |
| v5 | direct | 22 | 14 | 0 | 0 |
| v5 | focused | 33 | 14 | 0 | **1** · ledger / 115 |
| v5 | all | 28 | 17 | 0 | **3** · fountains / 115, fountains / 777, parcel / 115 |

## Current harness by model

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Base → Installed | direct | 1 | 33 | **1** · fountains / 777 | **1** · coach / 777 |
| Base → Installed | focused | 3 | 42 | **2** · gauges / 115, gauges / 777 | **1** · nursery-diagnosis / 115 |
| Base → Installed | all | 2 | 44 | 0 | **2** · nursery-diagnosis / 115, nursery-diagnosis / 777 |
| Installed → v4 | direct | 0 | 20 | **14** · coach / 115, coach / 777, ferry / 115, ferry / 777, greenhouse / 115, greenhouse / 777, library / 115, library / 777, station / 115, station / 777, tally / 115, tally / 777, wardrobe / 115, wardrobe / 777 | **2** · fountains / 115, fountains / 777 |
| Installed → v4 | focused | 5 | 20 | **23** · coach / 115, coach / 777, dairy-boundary / 115, dairy-boundary / 777, dairy-price / 115, dairy-price / 777, greenhouse / 115, greenhouse / 777, library / 115, library / 777, nursery-boundary / 115, nursery-boundary / 777, nursery-diagnosis / 115, nursery-price / 115, nursery-price / 777, rivermill / 115, rivermill / 777, station / 115, station / 777, tally / 115, tally / 777, wardrobe / 115, wardrobe / 777 | 0 |
| Installed → v4 | all | 2 | 23 | **23** · coach / 115, coach / 777, dairy-price / 115, dairy-price / 777, gauges / 115, gauges / 777, greenhouse / 115, greenhouse / 777, library / 115, library / 777, nursery-diagnosis / 115, nursery-diagnosis / 777, nursery-price / 115, nursery-price / 777, parcel / 115, rivermill / 115, rivermill / 777, station / 115, station / 777, tally / 115, tally / 777, wardrobe / 115, wardrobe / 777 | 0 |
| Installed → v5 | direct | 0 | 12 | **22** · coach / 115, coach / 777, ferry / 115, ferry / 777, gauges / 115, gauges / 777, greenhouse / 115, greenhouse / 777, ledger / 115, ledger / 777, library / 115, library / 777, pantry / 115, pantry / 777, rivermill / 115, rivermill / 777, station / 115, station / 777, tally / 115, tally / 777, wardrobe / 115, wardrobe / 777 | **2** · fountains / 115, fountains / 777 |
| Installed → v5 | focused | 5 | 15 | **28** · coach / 115, coach / 777, dairy-boundary / 115, dairy-boundary / 777, dairy-price / 115, dairy-price / 777, fountains / 115, fountains / 777, greenhouse / 115, greenhouse / 777, ledger / 777, library / 115, library / 777, nursery-boundary / 115, nursery-boundary / 777, nursery-diagnosis / 115, nursery-price / 115, nursery-price / 777, pantry / 115, pantry / 777, rivermill / 115, rivermill / 777, station / 115, station / 777, tally / 115, tally / 777, wardrobe / 115, wardrobe / 777 | 0 |
| Installed → v5 | all | 2 | 20 | **26** · coach / 115, coach / 777, dairy-price / 115, dairy-price / 777, gauges / 115, gauges / 777, greenhouse / 115, greenhouse / 777, ledger / 115, ledger / 777, library / 115, library / 777, nursery-diagnosis / 115, nursery-diagnosis / 777, nursery-price / 115, nursery-price / 777, pantry / 115, pantry / 777, rivermill / 115, rivermill / 777, station / 115, station / 777, tally / 115, tally / 777, wardrobe / 115, wardrobe / 777 | 0 |
| v2 → v4 | direct | 12 | 16 | **2** · ferry / 115, ferry / 777 | **6** · gauges / 115, gauges / 777, pantry / 115, pantry / 777, rivermill / 115, rivermill / 777 |
| v2 → v4 | focused | 12 | 17 | **16** · coach / 115, coach / 777, dairy-boundary / 115, dairy-boundary / 777, dairy-price / 115, dairy-price / 777, greenhouse / 115, greenhouse / 777, library / 115, library / 777, nursery-boundary / 115, nursery-boundary / 777, nursery-price / 115, nursery-price / 777, tally / 115, tally / 777 | **3** · fountains / 115, pantry / 115, pantry / 777 |
| v2 → v4 | all | 10 | 20 | **15** · coach / 115, coach / 777, dairy-price / 115, dairy-price / 777, greenhouse / 115, greenhouse / 777, library / 115, library / 777, nursery-price / 115, nursery-price / 777, parcel / 115, rivermill / 115, rivermill / 777, tally / 115, tally / 777 | **3** · pantry / 115, pantry / 777, timberyard / 777 |
| v4 → v5 | direct | 14 | 14 | **8** · gauges / 115, gauges / 777, ledger / 115, ledger / 777, pantry / 115, pantry / 777, rivermill / 115, rivermill / 777 | 0 |
| v4 → v5 | focused | 28 | 15 | **5** · fountains / 115, fountains / 777, ledger / 777, pantry / 115, pantry / 777 | 0 |
| v4 → v5 | all | 24 | 19 | **4** · ledger / 115, ledger / 777, pantry / 115, pantry / 777 | **1** · parcel / 115 |

## Field trials by model

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Base → Installed | direct | 0 | 23 | 0 | **1** · noticeboard / 115 |
| Base → Installed | focused | 0 | 24 | 0 | 0 |
| Base → Installed | all | 0 | 23 | **1** · fittingroom / 115 | 0 |
| Installed → v4 | direct | 0 | 10 | **14** · bunkhouse / 115, bunkhouse / 777, clockwork / 115, clockwork / 777, lostfound / 115, lostfound / 777, lumbercart / 115, lumbercart / 777, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, telegraph / 115, telegraph / 777 | 0 |
| Installed → v4 | focused | 0 | 12 | **12** · clockwork / 115, clockwork / 777, lostfound / 115, lostfound / 777, lumbercart / 115, lumbercart / 777, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, stationery / 115, stationery / 777 | 0 |
| Installed → v4 | all | 0 | 12 | **11** · clockwork / 115, lostfound / 115, lostfound / 777, lumbercart / 115, lumbercart / 777, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, stationery / 115, stationery / 777 | **1** · fittingroom / 115 |
| Installed → v5 | direct | 0 | 8 | **16** · bunkhouse / 115, bunkhouse / 777, fittingroom / 115, fittingroom / 777, kitchen / 115, kitchen / 777, lostfound / 115, lostfound / 777, lumbercart / 115, lumbercart / 777, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, stationery / 115, stationery / 777 | 0 |
| Installed → v5 | focused | 0 | 13 | **11** · bunkhouse / 115, bunkhouse / 777, fittingroom / 115, lostfound / 115, lostfound / 777, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, stationery / 115, stationery / 777 | 0 |
| Installed → v5 | all | 0 | 13 | **10** · bunkhouse / 115, bunkhouse / 777, lostfound / 115, lostfound / 777, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, stationery / 115, stationery / 777 | **1** · fittingroom / 115 |
| v2 → v4 | direct | 8 | 6 | **6** · bunkhouse / 115, bunkhouse / 777, clockwork / 115, clockwork / 777, noticeboard / 115, noticeboard / 777 | **4** · fittingroom / 115, fittingroom / 777, stationery / 115, stationery / 777 |
| v2 → v4 | focused | 5 | 10 | **7** · clockwork / 115, clockwork / 777, lostfound / 115, lostfound / 777, lumbercart / 777, noticeboard / 115, noticeboard / 777 | **2** · telegraph / 115, telegraph / 777 |
| v2 → v4 | all | 2 | 9 | **9** · clockwork / 115, lostfound / 115, lostfound / 777, lumbercart / 115, noticeboard / 115, noticeboard / 777, paddock / 115, paddock / 777, stationery / 777 | **4** · bunkhouse / 777, fittingroom / 115, lockbox / 115, telegraph / 777 |
| v4 → v5 | direct | 10 | 4 | **6** · fittingroom / 115, fittingroom / 777, kitchen / 115, kitchen / 777, stationery / 115, stationery / 777 | **4** · clockwork / 115, clockwork / 777, telegraph / 115, telegraph / 777 |
| v4 → v5 | focused | 8 | 9 | **3** · bunkhouse / 115, bunkhouse / 777, fittingroom / 115 | **4** · clockwork / 115, clockwork / 777, lumbercart / 115, lumbercart / 777 |
| v4 → v5 | all | 8 | 11 | **2** · bunkhouse / 115, bunkhouse / 777 | **3** · clockwork / 115, lumbercart / 115, lumbercart / 777 |

## Workshop trials by model

| Comparison | Tools | Both passed | Both failed | Gained | Lost |
|---|---|---:|---:|---|---|
| Base → Installed | direct | 0 | 22 | 0 | 0 |
| Base → Installed | focused | 0 | 22 | 0 | 0 |
| Base → Installed | all | 0 | 21 | **1** · trailsign / 203 | 0 |
| Installed → v4 | direct | 0 | 5 | **17** · belltower / 1097, belltower / 203, courierboard / 1097, courierboard / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, maproom / 203, pavilion / 1097, shoeshine / 1097, shoeshine / 203, trailsign / 1097, trailsign / 203, traveltime / 1097, traveltime / 203, weave / 1097, weave / 203 | 0 |
| Installed → v4 | focused | 0 | 10 | **12** · courierboard / 1097, courierboard / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, maproom / 203, pavilion / 1097, pavilion / 203, shoeshine / 1097, traveltime / 203, weave / 1097, weave / 203 | 0 |
| Installed → v4 | all | 0 | 9 | **12** · belltower / 203, courierboard / 1097, courierboard / 203, maproom / 1097, maproom / 203, pavilion / 1097, pavilion / 203, shoeshine / 1097, traveltime / 1097, traveltime / 203, weave / 1097, weave / 203 | **1** · trailsign / 203 |
| Installed → v5 | direct | 0 | 4 | **18** · belltower / 1097, belltower / 203, courierboard / 1097, courierboard / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, maproom / 203, pavilion / 1097, pavilion / 203, shoeshine / 1097, shoeshine / 203, trailsign / 1097, trailsign / 203, traveltime / 1097, traveltime / 203, weave / 1097, weave / 203 | 0 |
| Installed → v5 | focused | 0 | 6 | **16** · belltower / 1097, belltower / 203, courierboard / 1097, courierboard / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, maproom / 203, pavilion / 1097, pavilion / 203, shoeshine / 1097, shoeshine / 203, traveltime / 1097, traveltime / 203, weave / 1097, weave / 203 | 0 |
| Installed → v5 | all | 0 | 6 | **15** · belltower / 1097, belltower / 203, courierboard / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, maproom / 203, pavilion / 1097, pavilion / 203, shoeshine / 1097, shoeshine / 203, traveltime / 1097, traveltime / 203, weave / 1097, weave / 203 | **1** · trailsign / 203 |
| v2 → v4 | direct | 8 | 4 | **9** · belltower / 1097, belltower / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, trailsign / 1097, trailsign / 203, traveltime / 1097, traveltime / 203 | **1** · pavilion / 203 |
| v2 → v4 | focused | 3 | 9 | **9** · courierboard / 1097, courierboard / 203, fishingpier / 1097, fishingpier / 203, maproom / 1097, maproom / 203, shoeshine / 1097, weave / 1097, weave / 203 | **1** · traveltime / 1097 |
| v2 → v4 | all | 5 | 10 | **7** · belltower / 203, courierboard / 1097, courierboard / 203, maproom / 1097, maproom / 203, shoeshine / 1097, traveltime / 203 | 0 |
| v4 → v5 | direct | 17 | 4 | **1** · pavilion / 203 | 0 |
| v4 → v5 | focused | 12 | 6 | **4** · belltower / 1097, belltower / 203, shoeshine / 203, traveltime / 1097 | 0 |
| v4 → v5 | all | 11 | 6 | **4** · belltower / 1097, fishingpier / 1097, fishingpier / 203, shoeshine / 203 | **1** · courierboard / 1097 |

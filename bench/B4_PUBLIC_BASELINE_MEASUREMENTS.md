# Pack B4 production-Web building benchmark — baseline only

Fixed native building fixtures; synthetic public architectural examples, not a measured existing building.

- Browser: 158.0.8127.0
- Platform/CPU: Linux-6.18.64-x86_64-with-glibc2.41; AMD EPYC 9V74 80-Core Processor
- Viewport: {'width': 1600, 'height': 950, 'dpr': 1}
- Renderer: SwiftShader (actual renderer in each repeat)
- Build source: `b4462b36d2b31c200ce231a0b7f6724149932c01`
- WASM: `3184fecb38d7926f09c8d200ae6f15ce5093b2068d5a03026872448fbfa031ac`

Fresh browser processes, OS page cache not cleared. Successive perspective-render start intervals include scheduling and software rendering; render-call durations measure CPU submission, not GPU completion. Browser process-tree RSS double-counts shared pages; PSS apportions them. This is not Windows/Tauri or hardware-GPU evidence.

Startup = fresh Chromium process launch to first workbench draw. Load/reopen wall = real file picker to fitted view and complete native draw; loadToFullDraw and drawAfterRead isolate actual draw timing. Edit wall = physical selected target Move command to revised native read and complete draw. Save wall = user Save command through completed browser download. Memory is one process-tree snapshot after full load, not peak allocation.

Gate: nearest-rank p95 across independent repeats; for orbit, each repeat contributes its own frame-interval p95. Limits declared in `b4_budgets.json` before measurement; failures are retained, not averaged away.

This is the measured pre-extraction baseline only. No candidate performance or improvement is inferred.

## 100 native entities

Fixture SHA-256: `4bba6506edcec3906d671fda262e0d2b226764ddfc885d867fbb8ee3df73877e`; 3 runs.

| Measurement | p50 | p95 | Limit | Result |
|---|---:|---:|---:|---|
| startupMs | 3518.310 | 3678.289 | 5000.000 | PASS |
| browserLaunchMs | 29.068 | 32.597 | — | observed |
| navigationToDrawMs | 3454.791 | 3620.315 | — | observed |
| loadWallMs | 2343.086 | 2402.015 | 3000.000 | PASS |
| loadToFullDrawMs | 817.700 | 849.400 | — | observed |
| loadDrawAfterReadMs | 178.600 | 191.700 | — | observed |
| loadStageRpcMs | 345.600 | 427.700 | — | observed |
| loadReadRpcMs | 150.600 | 174.900 | — | observed |
| loadReadBytes | 284143.000 | 284143.000 | — | observed |
| orbitFrameP95Ms | 237.300 | 261.500 | 33.333 | MISS |
| orbitRenderSubmitP95Ms | 3.800 | 5.000 | — | observed |
| editWallMs | 257.856 | 291.300 | 500.000 | PASS |
| editExecuteRpcMs | 67.400 | 69.400 | — | observed |
| editReadRpcMs | 36.700 | 51.700 | — | observed |
| editReadBytes | 19288.000 | 19288.000 | — | observed |
| editDrawAfterReadMs | 4.100 | 32.100 | — | observed |
| saveWallMs | 259.927 | 325.871 | 2000.000 | PASS |
| saveBytes | 2306208.000 | 2306208.000 | — | observed |
| reopenWallMs | 5003.208 | 5127.288 | 3000.000 | MISS |
| reopenToFullDrawMs | 3223.300 | 3458.600 | — | observed |
| reopenDrawAfterReadMs | 155.700 | 190.300 | — | observed |
| reopenStartupMs | 1034.996 | 1037.578 | — | observed |
| reopenStageRpcMs | 2803.000 | 3112.300 | — | observed |
| reopenReadRpcMs | 136.400 | 164.100 | — | observed |
| reopenReadBytes | 284143.000 | 284143.000 | — | observed |
| jsHeapUsedMiB | 26.737 | 30.573 | — | observed |
| chromiumTreeRssMiB | 871.195 | 872.457 | — | observed |
| chromiumTreePssMiB | 698.530 | 698.814 | 1024.000 | PASS |

Actual render DPR during orbit: [1].
Pooled perspective render intervals: 542 samples, p50 129.800 ms, p95 242.800 ms. CPU render submissions: 545 samples, p95 3.700 ms.
Resident reuse across single-body edit: [{'objects': 100, 'geometry': 100, 'deltaRows': 1}, {'objects': 100, 'geometry': 100, 'deltaRows': 1}, {'objects': 100, 'geometry': 100, 'deltaRows': 1}]. Actual saves and cold reopens were verified.

## 500 native entities

Fixture SHA-256: `e9b110282d291b2c3afe288f8bc6d243a875d594c27e4f2fc8df3d159a9ab4c1`; 3 runs.

| Measurement | p50 | p95 | Limit | Result |
|---|---:|---:|---:|---|
| startupMs | 1012.154 | 3292.759 | 5000.000 | PASS |
| browserLaunchMs | 31.057 | 35.288 | — | observed |
| navigationToDrawMs | 950.593 | 3227.513 | — | observed |
| loadWallMs | 5268.210 | 6044.618 | 10000.000 | PASS |
| loadToFullDrawMs | 4004.100 | 4522.400 | — | observed |
| loadDrawAfterReadMs | 283.700 | 314.600 | — | observed |
| loadStageRpcMs | 2934.500 | 3219.200 | — | observed |
| loadReadRpcMs | 341.900 | 393.900 | — | observed |
| loadReadBytes | 1411543.000 | 1411543.000 | — | observed |
| orbitFrameP95Ms | 563.300 | 623.500 | 50.000 | MISS |
| orbitRenderSubmitP95Ms | 13.100 | 14.400 | — | observed |
| editWallMs | 571.737 | 788.699 | 1000.000 | PASS |
| editExecuteRpcMs | 95.300 | 98.400 | — | observed |
| editReadRpcMs | 176.300 | 191.200 | — | observed |
| editReadBytes | 19289.000 | 19289.000 | — | observed |
| editDrawAfterReadMs | 13.900 | 151.100 | — | observed |
| saveWallMs | 1726.240 | 1838.899 | 5000.000 | PASS |
| saveBytes | 11490998.000 | 11490998.000 | — | observed |
| reopenWallMs | 4433.377 | 5448.078 | 10000.000 | PASS |
| reopenToFullDrawMs | 1993.100 | 4210.300 | — | observed |
| reopenDrawAfterReadMs | 285.100 | 348.700 | — | observed |
| reopenStartupMs | 1023.438 | 3744.259 | — | observed |
| reopenStageRpcMs | 809.100 | 3235.400 | — | observed |
| reopenReadRpcMs | 364.900 | 393.600 | — | observed |
| reopenReadBytes | 1411543.000 | 1411543.000 | — | observed |
| jsHeapUsedMiB | 45.623 | 47.175 | — | observed |
| chromiumTreeRssMiB | 932.207 | 943.055 | — | observed |
| chromiumTreePssMiB | 759.363 | 769.024 | 1536.000 | PASS |

Actual render DPR during orbit: [1].
Pooled perspective render intervals: 539 samples, p50 293.100 ms, p95 585.200 ms. CPU render submissions: 542 samples, p95 13.600 ms.
Resident reuse across single-body edit: [{'objects': 500, 'geometry': 500, 'deltaRows': 1}, {'objects': 500, 'geometry': 500, 'deltaRows': 1}, {'objects': 500, 'geometry': 500, 'deltaRows': 1}]. Actual saves and cold reopens were verified.

**Reference budget: NOT MET**. The ROADMAP milestone is not certified by Linux software-only measurements.

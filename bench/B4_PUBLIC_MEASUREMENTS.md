# Pack B4 production-Web building benchmark

Fixed native building fixtures; synthetic public architectural examples, not a measured existing building.

- Browser: 158.0.8127.0
- Platform/CPU: Linux-6.18.64-x86_64-with-glibc2.41; AMD EPYC 9V74 80-Core Processor
- Viewport: {'width': 1600, 'height': 950, 'dpr': 1}
- Renderer: SwiftShader (actual renderer in each repeat)
- Build source: `2325ef9a5fdc166d05cc08952d59c66975c667d3`
- WASM: `3184fecb38d7926f09c8d200ae6f15ce5093b2068d5a03026872448fbfa031ac`

Fresh browser processes, OS page cache not cleared. Successive perspective-render start intervals include scheduling and software rendering; render-call durations measure CPU submission, not GPU completion. Browser process-tree RSS double-counts shared pages; PSS apportions them. This is not Windows/Tauri or hardware-GPU evidence.

Startup = fresh Chromium process launch to first workbench draw. Load/reopen wall = real file picker to fitted view and complete native draw; loadToFullDraw and drawAfterRead isolate actual draw timing. Edit wall = physical selected target Move command to revised native read and complete draw. Save wall = user Save command through completed browser download. Memory is one process-tree snapshot after full load, not peak allocation.

Gate: nearest-rank p95 across independent repeats; for orbit, each repeat contributes its own frame-interval p95. Limits declared in `b4_budgets.json` before measurement; failures are retained, not averaged away.

## 100 native entities

Fixture SHA-256: `4bba6506edcec3906d671fda262e0d2b226764ddfc885d867fbb8ee3df73877e`; 3 runs.

| Measurement | p50 | p95 | Limit | Result |
|---|---:|---:|---:|---|
| startupMs | 889.870 | 3582.718 | 5000.000 | PASS |
| browserLaunchMs | 34.334 | 35.464 | — | observed |
| navigationToDrawMs | 817.945 | 3514.274 | — | observed |
| loadWallMs | 4352.568 | 5125.170 | 3000.000 | MISS |
| loadToFullDrawMs | 3331.300 | 3812.900 | — | observed |
| loadDrawAfterReadMs | 151.600 | 169.600 | — | observed |
| loadStageRpcMs | 2888.700 | 3376.700 | — | observed |
| loadReadRpcMs | 181.300 | 184.300 | — | observed |
| loadReadBytes | 284143.000 | 284143.000 | — | observed |
| orbitFrameP95Ms | 247.600 | 273.000 | 33.333 | MISS |
| orbitRenderSubmitP95Ms | 3.400 | 5.300 | — | observed |
| editWallMs | 301.578 | 637.529 | 500.000 | MISS |
| editExecuteRpcMs | 71.300 | 397.500 | — | observed |
| editReadRpcMs | 47.000 | 51.400 | — | observed |
| editReadBytes | 19288.000 | 19288.000 | — | observed |
| editDrawAfterReadMs | 10.300 | 10.500 | — | observed |
| saveWallMs | 424.889 | 519.693 | 2000.000 | PASS |
| saveBytes | 2306208.000 | 2306208.000 | — | observed |
| reopenWallMs | 4783.443 | 5602.749 | 3000.000 | MISS |
| reopenToFullDrawMs | 3443.500 | 3731.800 | — | observed |
| reopenDrawAfterReadMs | 240.600 | 440.800 | — | observed |
| reopenStartupMs | 887.571 | 1076.295 | — | observed |
| reopenStageRpcMs | 2966.200 | 3227.600 | — | observed |
| reopenReadRpcMs | 167.600 | 234.900 | — | observed |
| reopenReadBytes | 284143.000 | 284143.000 | — | observed |
| jsHeapUsedMiB | 31.034 | 31.056 | — | observed |
| chromiumTreeRssMiB | 875.094 | 882.234 | — | observed |
| chromiumTreePssMiB | 701.009 | 708.353 | 1024.000 | PASS |

Actual render DPR during orbit: [1].
Pooled perspective render intervals: 537 samples, p50 136.100 ms, p95 242.500 ms. CPU render submissions: 540 samples, p95 4.300 ms.
Resident reuse across single-body edit: [{'objects': 100, 'geometry': 100, 'deltaRows': 1}, {'objects': 100, 'geometry': 100, 'deltaRows': 1}, {'objects': 100, 'geometry': 100, 'deltaRows': 1}]. Actual saves and cold reopens were verified.

## 500 native entities

Fixture SHA-256: `e9b110282d291b2c3afe288f8bc6d243a875d594c27e4f2fc8df3d159a9ab4c1`; 3 runs.

| Measurement | p50 | p95 | Limit | Result |
|---|---:|---:|---:|---|
| startupMs | 841.537 | 1042.420 | 5000.000 | PASS |
| browserLaunchMs | 34.019 | 36.113 | — | observed |
| navigationToDrawMs | 763.052 | 959.728 | — | observed |
| loadWallMs | 5614.742 | 5817.333 | 10000.000 | PASS |
| loadToFullDrawMs | 4064.200 | 4295.600 | — | observed |
| loadDrawAfterReadMs | 235.400 | 262.000 | — | observed |
| loadStageRpcMs | 3001.800 | 3163.200 | — | observed |
| loadReadRpcMs | 382.400 | 496.300 | — | observed |
| loadReadBytes | 1411543.000 | 1411543.000 | — | observed |
| orbitFrameP95Ms | 573.300 | 648.000 | 50.000 | MISS |
| orbitRenderSubmitP95Ms | 15.100 | 16.100 | — | observed |
| editWallMs | 761.613 | 788.531 | 1000.000 | PASS |
| editExecuteRpcMs | 76.300 | 84.200 | — | observed |
| editReadRpcMs | 178.700 | 190.300 | — | observed |
| editReadBytes | 19289.000 | 19289.000 | — | observed |
| editDrawAfterReadMs | 167.100 | 187.900 | — | observed |
| saveWallMs | 1580.548 | 1590.984 | 5000.000 | PASS |
| saveBytes | 11490998.000 | 11490998.000 | — | observed |
| reopenWallMs | 3940.962 | 5836.848 | 10000.000 | PASS |
| reopenToFullDrawMs | 2169.800 | 4028.700 | — | observed |
| reopenDrawAfterReadMs | 301.400 | 374.500 | — | observed |
| reopenStartupMs | 3173.708 | 3319.515 | — | observed |
| reopenStageRpcMs | 907.200 | 2931.400 | — | observed |
| reopenReadRpcMs | 381.900 | 388.000 | — | observed |
| reopenReadBytes | 1411543.000 | 1411543.000 | — | observed |
| jsHeapUsedMiB | 46.529 | 47.083 | — | observed |
| chromiumTreeRssMiB | 938.215 | 938.902 | — | observed |
| chromiumTreePssMiB | 763.908 | 763.970 | 1536.000 | PASS |

Actual render DPR during orbit: [1].
Pooled perspective render intervals: 539 samples, p50 303.000 ms, p95 597.900 ms. CPU render submissions: 542 samples, p95 15.100 ms.
Resident reuse across single-body edit: [{'objects': 500, 'geometry': 500, 'deltaRows': 1}, {'objects': 500, 'geometry': 500, 'deltaRows': 1}, {'objects': 500, 'geometry': 500, 'deltaRows': 1}]. Actual saves and cold reopens were verified.

## Before/after measurement

The extraction changes module boundaries, not the rendering algorithm. Three sequential repeats are descriptive, not a causal estimate. The identical kernel WASM and separate native RPC/draw timings make the measured variation visible.

### 100 entities

| Gate metric | Before p95 | After p95 | Change |
|---|---:|---:|---:|
| startupMs | 3678.289 | 3582.718 | -2.6% |
| loadWallMs | 2402.015 | 5125.170 | +113.4% |
| orbitFrameP95Ms | 261.500 | 273.000 | +4.4% |
| editWallMs | 291.300 | 637.529 | +118.9% |
| saveWallMs | 325.871 | 519.693 | +59.5% |
| reopenWallMs | 5127.288 | 5602.749 | +9.3% |
| chromiumTreePssMiB | 698.814 | 708.353 | +1.4% |

### 500 entities

| Gate metric | Before p95 | After p95 | Change |
|---|---:|---:|---:|
| startupMs | 3292.759 | 1042.420 | -68.3% |
| loadWallMs | 6044.618 | 5817.333 | -3.8% |
| orbitFrameP95Ms | 623.500 | 648.000 | +3.9% |
| editWallMs | 788.699 | 788.531 | -0.0% |
| saveWallMs | 1838.899 | 1590.984 | -13.5% |
| reopenWallMs | 5448.078 | 5836.848 | +7.1% |
| chromiumTreePssMiB | 769.024 | 763.970 | -0.7% |

**Reference budget: NOT MET**. The ROADMAP milestone is not certified by Linux software-only measurements.

# Pack12: Windows GPU evidence plan, not a Windows test result

No actual Windows hardware device was available for this measurement. The measured development environment is Linux. Do
not change #5 or #14 based on a Linux browser or on a hosted Windows CI job.

## Keep the already-authored architecture fixtures

Use `bench/fixed_architecture_viewport.py` / `fixed_architecture_viewport_observer.js`
and the actual `fixed_architecture_bench` 200 / 1500 / 10000 native checkpoint
fixtures; retain manifest fixture identity, strict compact roundtrip SHA, actual
body draw callback counts, actual file picker and command bar Save. Three fresh
browser processes per count (no reused user browser profile) and three additional
fresh processes to cold reopen; warm OS filesystem cache disclosed. Keep the
existing Linux budget file unchanged: a Linux PSS cap cannot become a Windows
private-working-set cap by relabeling it. Do not remove scene lighting or object
features just for this test. Keep 1600x950 DPR1 and 180 actual RMB orbit input
steps consistent with prior runs.

## Evidence and measurement

1. Launch headful installed official Chromium or Edge, fresh private Playwright
   profile, no --use-angle=swiftshader or --disable-gpu in hardware run. Add
   software control separately with --use-angle=swiftshader and
   --enable-unsafe-swiftshader. Record executable digest, browser version,
   production dist wasm and worker digests, git head and worktree changes.
2. Read actual WebGL unmasked vendor and renderer plus browser CDP
   SystemInfo.getInfo device and feature status, Windows Win32_VideoController
   driver/version, CPU and OS version. SwiftShader, WARP, Microsoft Basic
   Render or an unverifiable adapter cannot certify GPU. If laptop GPU selected
   automatically differs from nominal 5070 Ti, report actual adapter; no
   changing the owner's global GPU preference.
3. Actual perspective renderer starts and CPU submission retain existing
   measurements. Separate GPU elapsed diagnostic pass (test observer):
   asynchronous EXT_disjoint_timer_query_webgl2 TIME_ELAPSED_EXT around the
   exact original render call, bounded 64 outstanding, never synchronously
   wait on GPU, discard invalid disjoint samples, never equate to real
   screen-presentation time. Report missing extension and sample coverage.
   Do not time baseline cadence with diagnostic wrapper active. A screen
   presentation SLA requires ETW PresentMon/WPR for browser/WebView2 swapchain.
4. Sample browser's CDP SystemInfo.getProcessInfo tree PIDs, then PowerShell
   Win32_PerfRawData_PerfProc_Process IDProcess, WorkingSetPrivate, PrivateBytes,
   WorkingSet at settled open and during orbit/load/save. Report per-process and
   totals, missing/exited PIDs, sample cadence, peak observed (not exact true
   peak). Windows private WS is resident private pages; PrivateBytes private
   commit; WorkingSet counts shared pages repeatedly. Excludes dedicated VRAM,
   OS compositor and other processes; record GPU process separately, no fake
   PSS comparison. Sample outside timed main browser where possible.
5. Keep application startup (browser launch -> first actual perspective paint),
   navigation-to-first draw, native stage/read RPC, total load to full real
   body draw, Save download completed, fresh process reopen and save receipts.
   Preserve source revision, exactly matching canonical native checkpoint SHA.
6. Installed Windows Tauri/WebView2 is a distinct gate from Chromium hardware
   browsing. Use authorized isolated MSI/NSIS test profile and existing
   .github/scripts/windows-tauri-smoke.mjs and windows-tauri-smoke-ui.ps1,
   run actual native window and reopen. Use real ETW GPU/present cadence if
   needed; no browser substitute. If remote debug unavailable, do not patch
   production just to claim instrumentation.

## Targeted code audit / ownership

- App.tsx and Viewport3D.tsx untouched, architectureBudget guard required.
- Current 10k observed Linux misses in previous Pack4: load 53s, reopen 42s
  (budget 30s); stage_open and read ~16.06s + ~11.75s, reopen ~12.75s +
  ~8.63s, reply 27.3M UTF-16 code units. The native worker sends a single
  JSON string. api/kernelSessionV2.ts accept() already parses it to validate
  correlation; app/kernelSessionProjectHostV2.ts request() parses a second
  time. Instrument timings without adding third parse. Both protocol paths
  owned by other work; coordinate before changing and retain full revision,
  IDs, exact structured receipt and cancellation behavior. Never optimize by
  returning subset of 10k geometry.
- viewport/kernelReadDisplay.ts exact sync deep cache comparison and batch
  invalidation: existing unchanged resident reuse is correct; a change to
  identity or version keys must preserve native body geometry, material,
  placement, clipping, Ctrl+Shift subtopology and picker indices. Avoid a
  speculative replacement before measured phase bottleneck.
- viewport/nativeDocumentDisplayV2.ts keeps occurrences; no changes to A1
  SelAll / selection commands. Any batching must preserve every root ID,
  hidden and locked state, grouped/instance identity and native projection.
- viewport/exactCadBodyBatch.ts and viewportFrameLoop.ts independent modules
  are possible acceleration targets; measure actual GPU/CPU split first,
  compare coverage and pixel/selection controls at fixed camera including
  small source and full fixture, do not hide native objects or fake draw
  count. Current orbit work already defers full LOD while moving, and existing
  quality adaptation/sky toggle does not itself certify faster behavior.

## One-command runner

`windows_desktop_benchmark.ps1` is now one standalone orchestration
script, sharing the existing fixed viewport JS observer and native Windows
installed smoke UI helper declarations in the pinned repo. It embeds the
Node 22+ CDP client, alternate nonblocking GPU timer pass and structured
report code; it does not use a server, headless Chrome, mocked model, or
production source injection beyond read-only observation of renderer callbacks.

Run in a **fresh dedicated Windows test account**, with actual executable and
native fixture helper built/pinned from same revision. DebugIsolated uses the
existing debug smoke app-data and loopback CDP gate. InstalledRelease requires
the dedicated account flag and actual release WebView2 support for loopback
additional-browser-arguments. If that release does not expose the endpoint,
report failure; do not swap debug or Linux results into release acceptance.

Example:
```powershell
# Native helper creates the actual selected 200/1500/10000 tiers in the fresh evidence folder.
powershell.exe -NoProfile -STA -File .\windows_desktop_benchmark.ps1 `
  -RepoRoot D:\bench\exact-head -Exe 'C:\Program Files\TOMO3D\TOMO3D.exe' `
  -NativeHelper D:\bench\fixed_architecture_bench.exe `
  -Evidence D:\bench\windows-hardware-run01 -Mode InstalledRelease -DedicatedWindowsTestAccount
```

To reuse an existing fixed native manifest instead, pass `-FixtureDir D:\bench\fixed-fixtures`; those source bytes are read-only. Without it the pinned native helper generates the actual selected tiers and preserves its generation receipt in the fresh evidence folder.

It checks that each CDP listener is loopback and owned by the actual new
TOMO3D process tree. Actual WebView2 unmasked renderer + matching CDP GPU vendor
ID must support the hardware-evidence status. A software/unknown adapter is
reported separately, not relabeled. For release, don't operate from your normal
personal Windows project profile. The generated test profiles and evidence must
be handled as ephemeral; no original project path is accessed.

**Known scope boundaries:** launch-to-initial observable canvas is an upper
bound (includes CDP connection and actual window resize), not instrumented
initial first renderer draw because initial navigation precedes CDP attachment.
The separate browser reload observer returns a real first-draw receipt.
Frame cadence is actual renderer start-to-start from trusted WebView2 RMB
events, not compositor presentation; separate asynchronous GPU elapsed
queries do not replace ETW. The Win32 memory sampler's nominal 500 ms
sleep and CIM overhead are disclosed, samples incomplete if processes exit.
Save timing includes a 500 ms exclusive-readable stable file observation
interval, not evidence copying or strict native replay. Each save and cold
resave independently reproduces original compact native checkpoint SHA.

**Validated now, on Linux only:** PowerShell 7.4.13 AST syntax parser and
script `-SelfTest` (14 pure assertions), embedded Node syntax, actual
200-body native helper archive replay (3,080,532 B exact compact SHA
bf54cfa89eebafbcf612f8aeae06d738c93ad2a73620db9a0dc5787ea046c385),
and deliberately wrong expected SHA rejected. The latter used a schema-only
local test envelope and is not an actual Windows Save. The actual Windows
machine was offline, so none of the installed app/driver/frame/memory
operations above are claimed executed. Windows 5.1 runtime compatibility
and release hardware evidence remain to be validated on the dedicated device.

The runner writes raw `windows-tauri-benchmark.json`, derived `windows-tauri-benchmark-summary.json` and `windows-tauri-benchmark.md`. JSON and Markdown derive only from the preserved raw receipt, include its SHA-256, mark partial/missing measurements UNVERIFIED, and exclude runs without matching native compact source hashes. Summary P50/P95/P99 includes startup/load/save/reopen and observed private memory, active renderer and driver identity. Neither report certifies SLA automatically.

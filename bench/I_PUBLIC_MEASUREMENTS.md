# Wave I — public exact-kernel measurements and I5 structural regression

Actual optimized release from the I5 source based on 0889e868824e595065eb8d779d65c5b1d397f7d7.
Reproduce the workload samples with `bash bench/i5_run.sh /new/results` and the original/new byte regression with `bench/i5_parity_workflow.md`.

**3,022 Rust tests passed / 0 failed / 0 ignored** across 60 suites.
Old native / old actual Node WASM / new native / new actual Node WASM: **11,576,668 bytes exactly identical**, SHA-256 `68f825bc675f0fae75f63185ff13ed7c21cc70ec57bdbe957a865f3790f5b857`.
161 admitted body records (public raw STEP and native checkpoint bodies, including distinct occurrences of equivalent models); 161 AP214 and 161 AP242 records plus cold readback, 3 source read refusals preserved. No geometry or failure normalization.
All 261 catalog nodes preserved, 111 real default evaluator receipt bytes stable (11,941,970 bytes, SHA-256 `e11b7200d299f8900fa69af07658732af1382ecd01d05491c61db95bd2bc366a`) after normalization of generated display mesh UUIDv4 only; 22 actual CLI behavior cases / 88 old-old-new-new invocations.

The existing native default `curve.mesh_short_path` panic is reproduced and documented, not counted as a successful geometry result. Existing `curve.boolean_2d` closed-loop cyclic starting vertex varies between old processes; its oriented exact eight-point cycle is separately verified. Individual positive Linux x86_64 snapshots assert old default receipt bytes/fingerprints; all platforms execute the actual pin/type/shape/diagnostic contracts and existing geometry tests. There is no new claim of full legacy evaluator WASM numeric parity.

## Structural split (source bytes; no deleted algorithm or geometry claim)

| Module | Old unit bytes | New root bytes | Largest new file bytes |
|---|---:|---:|---:|
| catalog | 250,537 | 3,480 | 29,063 |
| rhino_v9 | 237,982 | 29,556 | 32,782 |
| step_io | 171,562 | 4,501 | 37,920 |
| charted_step | 62,685 | 20,318 | 29,064 |

All listed production/test modules are below 45,000 bytes. STEP helpers, parser/data, representation, support curves/surfaces, explicit chart topology, edge pass, reader and writer are actual Rust modules; only historical test fragments use test-only includes to keep their original test scope. Public API, entity order, exact trims, IDs, original refusal conditions and signed-zero behavior were not redesigned.

## Optimized native workload measurements

**1,500 fresh CLI child invocations in 30 rotated rounds**, 17 fixed workloads. Separate input preparation and external reread excluded from the timings. Native binary 24,234,328 bytes, SHA-256 `12e17265eb387a46c6a38735040ef8d7b676704e834a78ba04a8166cfb52e4cc`. Detached actual WASM proof 15,062,543 bytes (not the packaged desktop product).

| Workload | p50 ms (workflow sum) | p95 ms | Peak child RSS MiB |
|---|---:|---:|---:|
| I1-star | 18.907 | 51.607 | 16.96 |
| I1-fillet | 13.488 | 21.066 | 16.96 |
| I1-chamfer | 13.250 | 19.095 | 16.96 |
| I1-nonbox | 20.036 | 29.293 | 16.96 |
| I1-nonbox-round | 17.258 | 36.349 | 16.96 |
| I2-periodic | 277.285 | 343.727 | 16.96 |
| I2-refinement-0.2 | 45.536 | 82.691 | 16.96 |
| I2-refinement-0.1 | 44.713 | 73.378 | 16.96 |
| I3-mixed | 3136.135 | 3340.326 | 16.96 |
| I4-ellipse | 11.829 | 25.406 | 16.96 |
| I4-sphere | 9.197 | 20.516 | 16.96 |
| I4-cone | 2.842 | 4.672 | 16.96 |
| I4-round-void | 9.759 | 27.256 | 16.96 |
| I4-direction | 11.631 | 22.441 | 16.96 |
| I4-tilted-roof | 5.548 | 7.824 | 16.96 |
| I4-weighted-roof | 12.526 | 18.599 | 16.96 |
| I4-background | 22.129 | 42.447 | 16.96 |

Startup only, 30 separate fresh processes per case (not included above; natural OS cache, no cache-reset/boot-time claim):

| Startup | p50 ms | p95 ms | Peak RSS MiB |
|---|---:|---:|---:|
| startup_cli_help | 1.826 | 2.634 | 15.35 |
| startup_mcp_initialize_list | 2.012 | 5.436 | 15.35 |

The JSON contains all 30 per-workflow and per-process wall/RSS observations, exact artifact digests, source digests, stable stdout/stderr witnesses, and the full raw measurement log SHA-256. Peak RSS is the maximum measured child process (not combined concurrent or system memory).

## Independent readback of the measured artifacts

- I1: 10 actual STEP outputs independently reread from the measured release, supported closed families and material probes.
- I2: two periodic STEP solids; independent imported-pole integration passes, default OCC area misses strict 1e-6 (reported separately), and extraordinary refinement is positional approximation only.
- I3: both actual emitted mixed IFC files, IfcOpenShell 0.8.3 EXPRESS zero errors; configured native read with reorient-shells + FreeCAD yields ten closed products. Default unsewn/approximate scalar outputs remain disclosed; general analytic/freeform IFC not admitted.
- I4: seven current release source STEP files independently reread; seven current measured DXF zero ezdxf 1.4.5 errors/fixes and five SVG; 48 independently checked hatch endpoints. Default OCC section area misses for round void, tilted roof and weighted roof; exact source support and parsed real DXF analytic/high-order integral checks pass. These default numerical gaps are not called scalar passes.

No new unsupported general geometry, mesh fallback, protected DWG capability, or arbitrary nonrepresentable hatch/curve intersection is claimed. I1 general rolling-ball corners, I2 extraordinary exact closed SubD, I3 generalized freeform/analytic IFC and I4 arbitrary curved/irrational intersection remain expressly bounded by their per-wave reports.

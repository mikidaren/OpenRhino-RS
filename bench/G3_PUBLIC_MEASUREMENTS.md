# G3 reproducible public benchmark protocol

Scope: Account B Rust measurement only. This is a protocol and evidence
aggregator, not a claim that all CAD formats or all operations are complete.
Use only checked-in public/synthetic carriers and documented generators.
No private drawing, unverified/protected DWG payload, or synthetic result
relabeled as somebody's actual project. Do not modify root/CAD/WASM files
outside the authorized release scope merely to make a benchmark green.

## A. Freeze and identify exact build inputs

1. Record actual source head or isolated candidate identifier, file digest
   manifest, root Cargo.toml/Cargo.lock hashes, compiler version and target,
   build command/log, release profile, OS/CPU/RAM, and executable SHA-256.
   If the lockfile is not authorized for the candidate, do not pretend a
   locally regenerated lock is the merged checkout.
2. Build a native release CLI with the approved frozen workspace. Use
   cargo build --locked --release -p tomo-cli only on a lock-consistent
   approved checkout. Preserve the exact binary and build log.
3. For the packaged product WASM size, obtain the actual browser module
   produced by the authorized Account A build and its source/build receipt.
   A WASM parity proof module is a separate artifact, never the packaged
   product module. Do not change the forbidden WASM crate to obtain sizes.

## B. Native 12-case corpus and startup

From a clean controlled workspace, generate existing F1 public fixtures:

    TOMO_E3_FIXTURE_OUT="$fixtures" cargo test --locked -p tomo-cli \
      --test e3_public_fixtures e3_public_fixture_generator -- --nocapture

Run the actual optimized executable on an otherwise idle measurement host,
with fresh report destination and explicit independent CAD reader:

    python3 bench/run_e3.py --tomo3d "$release_cli" \
      --fixtures "$fixtures" --out "$corpus" --repeats 30 --retain-artifacts \
      --freecad-python /usr/bin/python3 --freecad-lib /usr/lib/freecad-python3/lib

    python3 bench/g3_cold_start.py --tomo3d "$release_cli" \
      --profile release --build-log "$release_log" \
      --mcp-fixture bench/fixtures/cylinder.mcp.ndjson \
      --out "$startup" --repeats 30

Each timing is a real separately launched process including startup and
command/protocol handling. OS file caches are not purged. Help and MCP
initialize/tools/list-only probes measure startup paths, separately from
the 12-case modeling/exchange workload. They are not a system-boot or
cache-cleared test. Do not use privileged cache-drop controls. Alternate
the two startup probes; preserve individual samples, p50 and p95
(nearest rank; 30 samples gives rank 29), and exit/semantic receipts.
On wait4-capable hosts, report actual child-process peak RSS in bytes and
observed peak across passing steps; unknown remains null. RSS is not
aggregate parent memory, GPU usage, or a Windows working-set estimate.
No FreeCAD or fixture-generation time mixed into native CLI latency.

For regression recognition, F3 frozen debug candidate's one-repeat F1 run
is actually 12/12 with 415 semantic assertions, but NOT a G3 release
performance observation. Old F1 optimized three-repeat timings are
historical observations, not a statistically robust 30-repeat comparator.

## C. Artifact bytes and exact exchange/closure

| Profile | Mandatory actual evidence | Explicit boundary |
|---|---|---|
| STEP AP214/AP242 | Actual emitted schemas/files, no facets/tessellation; native topology/geometry and relevant independent FreeCAD valid closed solid + analytic volume/sections/material probes | Existing certified geometry families, not arbitrary crossing |
| SKP | Real native VFF output then cold exact CLI import; 8/12/6 source maps and actual world bounds, centroid, area, volume, native topology | One admitted planar geometry profile; not arbitrary curves or document/appearance losslessness |
| 3DM | Actual native fixture bytes matched to command payload, durable cold checkpoint and native graph evidence | Import/session persistence only in F1 corpus; native re-export unmeasured |
| SVG/DXF | Actual native output files parsed independently; exact endpoints, visibility groups/layers/linetype, units, expected ownership | Profile-specific line/conic outputs; not generic drawing conversion or solid topology |
| DWG | F3 actual clear logical role receipts, byte accounting, native record identity/geometry and exclusions | No whole-file raw DWG or protected page decoding |

Preserve artifact SHA-256 and length; report min/max length and distinct
content hashes across repeats. Native writer-generated GUIDs may vary,
so file hash variation is distinct from semantic roundtrip accuracy.
Retain per-repeat artifacts and provide --retained-artifacts "$corpus/artifacts" to the G3 aggregator; missing files, byte differences, or mismatched SHA-256 refuse aggregation when supplied. Without this evidence the actual artifact status is unmeasured and descriptive release eligibility is false. Native3DM/SVG/DXF import/export distinctions remain explicit. No fake bytes derived from a success flag. Track verified source and
generated input hashes using the existing runner.

Report independent FreeCAD closure observations separately. Internal
water-tight/topology figures are counts of actual first-run lint body
observations, including a cold-read solid as a separate observation,
not counts of distinct CAD models and not a claim all open sheets are
solids. Report aggregate lint status separately: the public suite includes
an intentional minimum-thickness threshold negative, not a topology failure.

F2 supplemental actual case generation and independent readback:

    TOMO_F2_FIXTURE_OUT="$f2_artifacts" cargo test --locked -p tomo-cli \
      --test f2_crossing_acceptance -- --nocapture

For five actual common-base prism positive case directories, run
bench/f2_actual_readback.py solid <case> with result.checkpoint.json,
takeoff.json, result-214.step, result-242.step, --roof-id roof, --tool-id prism,
and actual FreeCAD module path. For four HLR directories, run
bench/f2_actual_readback.py hlr <roof|roof-diagonal|roof-four|sphere>
with source.checkpoint.json, packet.json, actual.svg, actual.dxf,
--curved-id roof (or sphere), --plane-id plane, --trace-id trace and
--trace-edge read from trace-edge.txt. Save each readback as
<case>.accept.json. No positive credit for typed refusal: non-coaxial
cylinder/roof full closed U/I/D remains outside the common-base proof.
Optional conic witnesses need their own actual test/receipt, not silently
counted as these four cases. The F2 generator itself is not timed workload.

## D. Native/WASM size and evidence receipt

Use actual files, not source line counts or output JSON lengths.

    python3 bench/g3_measurements.py \
      --report "$corpus/report.json" --native-binary "$release_cli" \
      --manifest bench/e3_cases.json --profile release --build-log "$release_log" \
      --source-root "$frozen_root" --source-digests "$source_hashes" \
      --fixtures "$fixtures" --retained-artifacts "$corpus/artifacts" \
      --product-wasm "$actual_packaged_wasm" --product-wasm-receipt "$wasm_build_receipt" \
      --product-wasm-build-log "$wasm_build_log" --proof-wasm "$proof_wasm" \
      --native-parity "$native_receipt" --wasm-parity "$wasm_receipt" \
      --f2-artifacts "$f2_artifacts" --f2-accepts "$f2_accepts" \
      --out "$measurement_receipt"

Only provide optional inputs if actually available. For product WASM the
receipt JSON must identify artifact_role (packaged_product_browser_wasm), source_head and actual artifact_sha256 and
build_log_sha256; provide actual log too. Account A supplies this actual
packaged module, not a synthetic proof module. Aggregator refuses
binary/manifest mismatches, incomplete passed-case samples, substituted
tracked fixtures, mismatched independent artifact hashes, non-WASM files
presented as modules, or parity receipt inequality. Missing product WASM
size is explicit, never backfilled by a proof module. Raw and deterministic
gzip-9 sizes are lengths of actual executable/module bytes, not download
or runtime memory. Report exact parity output length and digest separately,
never mislabel as executable size.

MCP schema, request, response and tool calls are measured protocol evidence.
No model Token count inferred from UTF-8 bytes. Only an explicitly identified
local tokenizer and digest permit a measured token budget; model-specific
tokenizer evidence still is not vendor billing.

## E. Comparator discipline

A Sculta (or other software) result is comparable only if exact public fixture,
version, hardware/OS, execution profile, identical operation and precision/
closure checks, latency definition, and repetitions are all available.
Match feature scope and include failure/refusal cases. Do not compare
imported mesh to exact native B-Rep, source lines to binary size, or an
OS-warm fresh process to cache-cleared startup. If equivalent public measured
data is unavailable, report TOMO measurements standalone and label the
comparison not established. Local F3 evidence supports no winner, speed ratio,
or claim of superiority over Sculta.

## G. G1 level-family optional correctness panel

Once the independent gate has accepted real G1 CLI outputs, provide
`--g1-artifacts <carrier-root> --g1-receipt <lane6-product-receipt.json>`.
The reader requires that receipt's actual CLI SHA to match the benchmark
binary, all six cylinder/cone × U/D/I result/source archives and dual-schema
STEP hashes, single-solid native takeoff volumes, positive independent
material probe counts and verified cold Undo/Redo STEP byte regeneration.
Oracle-only controls are rejected. No performance timing is inferred from
these geometry receipts, and without a supplied product receipt G1 is not
measured by this panel. No broader non-level intersection claim.

# J5 structural and behavior gate

Original → facade bytes: validate 141,761 → 31,485; panel_arch 133,588 → 3,182; io_3dm_v2 129,250 → 40,670; evaluator/mod 126,141 → 19,404; measure 121,018 → 23,077. All 45 changed original/new Rust files are below 45,000 bytes, maximum 40,670. Cross-module visibility and relative fixture paths were the only necessary boundary changes. Actual independent inverse source audit preserved original production bodies and test bodies (including evaluator 41 and panel 25). No geometry algorithm or tolerance changes. Full exact source comparison after fresh main clone: all 775 crate file bytes match the previously tested candidate.

The before/after behavioral carrier compiled once per baseline/candidate and target; each real process emitted its unmodified previously certified workflow payload (J2 517,348 B; J3 26,279,100 B; J4 41,691,755 B; I5 11,576,668 B; total 80,064,871 B per stream). Four distinct actual Native/Node WASM streams (old/native,old/WASM,new/native,new/WASM) matched exactly per mode. I5 catalog carrier explicitly normalizes only empty generated UUIDv4 display IDs. Four actual native evaluator collector runs covered all 113 default node branches with 11,943,424 bytes equal after documented generated display UUIDv4 normalization; five preset definitions compared with unordered JSON object keys only, preserving exact numeric lexemes and array order. No claim of raw random UUID equality or of a separate WASM private node test.

Independent current candidate checks: Rhino3dm 9.2 actual four writer files and ezdxf 1.4.5 actual source four DXF audits; SKP exact raw/profile parity, not independent SketchUp geometry decoding. FreeCAD 1.0 actual 36 J3 STEP valid closed solids/7,570 probes and 8 representative J4 STEP closed solids/22 probes. Independent receipt and raw proof are reproducible using j5_independent.py and j5_portable/differential.sh.

Final fresh main ba281c3ba722aeedd9ccea235a3c28f5720c15db: 3,083 Rust tests passed, zero failed/ignored, 61 suites. The cloud Linux full workspace check attempted the desktop dependency but the system GLib 2.0 pkg-config library is absent; this is an environment limitation, not a kernel test failure. The Rust-only workspace check and exact Windows Tauri gate are separate. The public measured workload report explicitly preserves the initial ray regression and the corrected cardinal path results, and the initial controller RSS floor versus fresh lightweight controller remeasurement. No root Cargo.lock change is published.

## Reproduction (fresh output directories)

Use the pinned repository Rust toolchain, Node, wasm-bindgen 0.2.130, Python independent readers and FreeCAD 1.0. The public J2 and I5 fixtures are generated using their existing documented gates; no private drawing is required. Keep separate baseline and candidate checkouts, with the same local offline dependency cache. The exact frozen I5 corpus is described by its prior manifest and is produced with bench/i5_corpus.py (see bench/i5_parity_workflow.md); the J2 raw input is produced by bench/j2_portable/gate.md.

```sh
export CARGO_TARGET_DIR=/tmp/tomo-j5-target
bash bench/j5_portable/differential.sh /path/to/j4-baseline /path/to/j5-candidate \
  /tmp/j5-differential /tmp/j2-results/input.json /tmp/i5-corpus.json
python3 -B bench/j5_independent.py /tmp/j5-differential /path/to/j5-candidate \
  /path/to/optimized/tomo3d /tmp/j5-independent
```

For timing, use the actual release CLI and release Blueprint test executable from Cargo's build logs; see bench/j4_city_measure.md for the 30-process city and supplemental query workflow. The J1–J3 timing runner takes the actual verified J2 source and J3 checkpoint/wire directories (from their gate.md), plus the pinned OpenSKP source fixture. Run these measurements without concurrent builds, then generate the two public report files:

```sh
python3 -B bench/j5_j1j3_cold.py --tomo3d /path/to/release/tomo3d \
  --blueprint-test /path/to/actual/release/blueprint-test \
  --cli-build-log /tmp/cli-build.log --blueprint-build-log /tmp/blueprint-build.log \
  --j2-author /tmp/j2-authored --j2-portable /tmp/j2-results \
  --upstream-skp /path/to/pinned/openskp/packages/rust/tests/fixtures/instanced_hidden_vff.skp \
  --j3-official /tmp/j3-cli-results --j3-log /tmp/j3-cli-receipt.json \
  --out /tmp/j5-cold
python3 -B bench/j5_public_report.py --help
```

The manifest hashes in the public JSON bind the actual raw evidence, build logs, previous slower ray receipt, and corrected measurements. Cold latency is elapsed fresh process workload, not unloaded OS cache or application UI launch; reported child RSS is the OS high-water and can retain a lightweight controller floor.

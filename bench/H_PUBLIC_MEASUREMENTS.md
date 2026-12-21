# Wave H public measurements

Measured on optimized native tomo3d; 30 fresh processes per case in rotating order. The OS cache was **not** cleared. Wall times are the sum of timed individual CLI processes, not end-to-end desktop startup. Peak RSS is the largest observed individual child process RSS via Linux wait4. Preparation and independent validation are excluded.

- Rust: **2,878 passed**, 0 failed/ignored, 58 suites (pure Rust workspace; desktop and kernel Wasm excluded from this host test gate).
- Native CLI: 23,374,328 bytes; gzip -9 8,036,574 bytes; SHA-256 c54af2c738b4f1f2f0dceb18cc0b0d007743558955c5a5ac53d446f7f316b1e3.
- 10 workflows × 30 repeats, **1,260 timed CLI processes**, all assertions passed; one artifact hash set per case. Three negative cases executed separately.
- Pure Rust source changes only. Product Wasm bundle size is not measured by this harness.

| Case | p50 ms | p95 ms | Peak RSS MiB | Steps/repeat |
|---|---:|---:|---:|---:|
| ifc-two-products | 37.806 | 76.746 | 20.48 | 7 |
| ifc-doorway-void | 115.837 | 146.458 | 20.48 | 7 |
| section-three-levels | 41.175 | 60.273 | 20.48 | 6 |
| section-curves | 24.147 | 40.032 | 20.48 | 4 |
| subd-two-spans | 35.357 | 56.089 | 20.48 | 4 |
| chamfer-equal | 22.928 | 44.760 | 20.48 | 4 |
| chamfer-miter | 22.504 | 32.990 | 20.48 | 4 |
| shell-thin-three | 19.920 | 29.674 | 20.48 | 4 |
| startup-help | 1.616 | 2.174 | 20.48 | 1 |
| startup-mcp | 1.950 | 3.584 | 20.48 | 1 |

## Independent geometry checks

- H1: two actual IFC4 export/import/re-export fixtures; both independent IfcOpenShell 0.8.3 schema/EXPRESS validation returned zero errors. Slab (2 m³, 19 m²) and doorway wall (6.75 m³, 60.875 m²) independent metrics at 1e-6. The circular roof retained the exact analytic 2π m³ and 6π m²; the external reader’s triangulated measurement fails the 1e-6 criterion, not claimed exact.
- H2: three stationary architectural wall sections, exact 25.5 m² each; 32 hatch strokes per level (96 total), and actual curved roof SPLINE and cylinder CIRCLE. The benchmark verifies real DXF and SVG layer and curve data, not visual proxies. Independent ezdxf 1.4.5 audit returned zero errors for all five DXFs, and an independent XML parser read all five SVGs.
- H3: FreeCAD 1.0 independently reads eight actual STEP AP214/AP242 exports: six closed solids and two open cubic sheets. Equal chamfer 22.96875 m³, separate three-sided miter 22.95833333333333 m³, three-opening shell 0.46879579871892546 m³. Independent material probes pass. Two-span sheet 32 actual cubic poles per file, independent pole integration 79.29584612961833 m² versus OCC default 79.29600696457419 m², not a solid.

## Structural and behavioral regression

- CLI command dispatcher split from 454,774 bytes into 24 Rust modules (maximum 38,854 bytes), retaining all 175 literal dispatch arms plus unknown fallback and 127 existing unit-test bodies. Legacy brep.rs: 2,306 → 827 lines, 86,674 → 29,889 bytes (64.1% fewer lines); active compatibility logic moved, not blindly deleted.
- 36 actual CLI cases, 68 steps and 340 assertions per run comparing two pre-H4 runs and H4. 672 of 688 raw fields identical across all three; 16 varied already between the two old runs, zero new varying fields. Generated UUIDs were compared by identity bijection. Three old presentation meshes have variable enumeration; exact vertex+normal, oriented triangle and edge multisets agree, along with SubD crease map. SKP package byte length varies already in baseline; real reimport checkpoint is byte-identical. The presentation mesh evidence is behavioral regression only, not exact B-Rep evidence.

Frozen pre-H4 historical archive: 29 framed native and actual Node Wasm records, 238,045 bytes each, SHA-256 f66491e6286e4f1883ae41aa83b347ea2d250be637fde33d59afb59e8352f81d; byte-identical to each other and the prior frozen outputs. Cold historical CLI inspect, What and reopened archive also byte-identical.

H3 geometry regression: 59 native and actual Node Wasm records, 556,069 bytes each, SHA-256 03a19022c56d8d26ad180a4afb365e04472b8fda6a1cdd53bfe703c363c8da8f; byte-identical to H3 frozen baseline and to each other. No packaged product Wasm size claimed.

## Boundaries

- No external dependency or packaged product Wasm size measured.
- IFC4 admitted bounded exact solids and openings, not arbitrary IfcAdvancedBrep; independent circular tessellation does not meet 1e-6, analytic exact instead.
- Section certified examples, not arbitrary trimmed curved sections or all mixed HLR.
- ToNURBS selected regular C1 cubic patches, open sheets, not closed extraordinary Catmull-Clark.
- Chamfer three rails and miter; triple spherical rolling-ball fillet explicitly refused.
- Presentation mesh enumeration, generated UUIDs and SKP package bytes have preexisting nondeterminism; not counted as exact B-Rep proof.

## Reproduce

On a Rust toolchain with workspace dependencies installed, using Bash from the repo root:

    cargo test --workspace --exclude tomo-desktop --exclude tomo-kernel-wasm 2>&1 | tee /tmp/h-rust-tests.log
    cargo build --release -p tomo-cli 2>&1 | tee /tmp/h-release.log
    (find crates bench -type f ! -path "*/__pycache__/*" ! -name "H_PUBLIC_MEASUREMENTS.*" -print0 | sort -z | xargs -0 sha256sum; sha256sum Cargo.toml Cargo.lock) > /tmp/h-source.sha256
    python3 bench/h4_cold_workloads.py --tomo3d target/release/tomo3d --build-log /tmp/h-release.log --out /tmp/h-public-run --source-root . --source-manifest /tmp/h-source.sha256 --rust-test-log /tmp/h-rust-tests.log --repeats 30

Run bench/h4_step_readback.py with FreeCAD Python bindings on the retained witness STEP files, and bench/h1_ifc_readback.py with IfcOpenShell on the retained roundtrip IFC files (see --help). The JSON report records per-step samples, independent returns and input hashes. Source manifest excludes the two self-referential final report files. No third-party geometry kernel is incorporated into the Rust product.

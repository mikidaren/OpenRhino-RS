# Wave J public measurements

Actual optimized fresh Linux processes; OS cache was not cleared. This is not packaged desktop/GPU performance.
Rust workspace: 3,083 passed, 0 failed, 0 ignored (61 suites).

## J1–J3 cold workloads

| Case | 30-round p50 (ms) | p95 (ms) | peak RSS (MiB) |
|---|---:|---:|---:|
| J1-curve-boolean | 25.612 | 61.388 | 14.250 |
| J1-mesh-path-panic-regression | 12.343 | 38.758 | 14.250 |
| J2-dxf-dirty | 6.091 | 23.493 | 14.250 |
| J2-3dm-dirty | 5.836 | 24.381 | 14.250 |
| J2-skp-reflection | 11.235 | 25.603 | 14.250 |
| J2-skp-upstream-integrity-refusal | 5.792 | 10.766 | 14.250 |
| J3-pushpull-through | 19.226 | 30.579 | 14.250 |
| J3-mixed100-undo-redo | 399.519 | 531.503 | 29.027 |

Observed child RSS is the OS wait4 fork/exec high-water mark from a fresh lightweight controller, not isolated application heap use. The earlier parent-driven run recorded an inherited high-water floor; its receipt is retained separately, and this report uses the fresh-controller rerun.
510 actual processes. Typed dirty-import omissions/refusals are recorded, not counted as complete imports. J3 actual checkpoints and cold Undo/Redo must match the previous independent geometry receipts.

## J4 city kernel

1,000 true bodies plus one curve; 30 separate optimized preflight overlap test processes, before the unrelated cardinal ray acceleration. Peak RSS observed 146.715 MiB.
1,000 local overlap queries p50: brute 6638 µs; BVH 755 µs; ratio 8.792×.
Receipt-driven one-body actual edit+cache p50 405 µs; unchanged 999 body display/edges/index + 1 curve reused. Timing includes the transaction and cache update; no general HLR/narrowphase or desktop UI claim.

## Differential gate

{
  "passed": true,
  "carriers": {
    "j2": {
      "bytes": 517348,
      "sha256": "d91a5b1de1eaebeb08d655905cab06a51e49740c8ecf583fa6c5c63be1ba81d1",
      "streams": 4
    },
    "j3": {
      "bytes": 26279100,
      "sha256": "4012709c70940ce23c5a91885b3eab422c20c0ac349799e7b278cc1ed82b6ec3",
      "streams": 4
    },
    "j4": {
      "bytes": 41691755,
      "sha256": "635cffc892236337ab0b59f7f9b84866a2c352ccf22468c029a9f01fe87006e8",
      "streams": 4
    },
    "i5": {
      "bytes": 11576668,
      "sha256": "68f825bc675f0fae75f63185ff13ed7c21cc70ec57bdbe957a865f3790f5b857",
      "streams": 4
    }
  },
  "node_native_normalized": {
    "branches": 113,
    "bytes": 11943424,
    "sha256": "4cc295714a466bce3562624283907749803b1de8360069b55fd927b918e0b95e",
    "streams": 4,
    "normalization": "only generated display UUIDv4; no geometry normalization"
  },
  "preset_definitions": 5,
  "preset_comparison": "unordered JSON object keys only; exact numeric lexemes"
}

Reproduction: j5_j1j3_cold.py, j4_city_measure.md and the actual differential carrier. Receipt hashes and raw numeric summaries are in the companion JSON.

Initial optimized cardinal-ray broad phase was slower than linear (ratio 0.557×). The exact single-axis interval path addresses that observed regression; the initial receipt is retained.

## J4 supplemental cardinal candidate queries

| Query (1,000 each) | linear p50 (ms) | indexed p50 (ms) | ratio |
|---|---:|---:|---:|
| ray | 4.913 | 3.425 | 1.434× |
| marquee | 3.072 | 2.024 | 1.518× |
| osnap | 134.643 | 2.048 | 65.759× |

## Independent readback scope

{
  "j1": {
    "external": "FreeCAD analytic reconstruction, not product format roundtrip",
    "actual_analytic_checks": 8
  },
  "j2": {
    "dxf": 4,
    "rhino_source": 8,
    "rhino_writers": 4,
    "skp_profiles": 3,
    "skp_writer": 6
  },
  "j3": {
    "files": 36,
    "probes": 7570,
    "max_area_error": 2.842170943040401e-14,
    "max_volume_error": 5.684341886080802e-14
  },
  "j4": {
    "representative_closed_step_files": 8,
    "material_probes": 22,
    "max_volume_error": 1.07784003944289e-10
  },
  "j5_candidate": {
    "rhino_readback": 4,
    "dxf_source_audits": 4,
    "j3_step_files": 36,
    "j3_material_probes": 7570,
    "j4_step_files": 8,
    "j4_material_probes": 22,
    "skp_scope": [
      {
        "file": "authored-proper.skp",
        "profile_bodies": 2,
        "scope": "actual raw profile parity only; no independent SketchUp geometry reader"
      },
      {
        "file": "authored-reflection.skp",
        "profile_bodies": 2,
        "scope": "actual raw profile parity only; no independent SketchUp geometry reader"
      },
      {
        "file": "authored-double-reflection.skp",
        "profile_bodies": 2,
        "scope": "actual raw profile parity only; no independent SketchUp geometry reader"
      }
    ]
  }
}
J1 analytic reconstruction is not native exchange; J2 SKP evidence is native cold geometry plus independently checked ZIP integrity, not a full independent SketchUp geometry engine. J4 is four representative live city bodies, not whole-city STEP export.
Candidate sets equal the exact linear oracle; this does not certify actual ray hits, visibility or nearest snap geometry.

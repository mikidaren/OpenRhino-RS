# Optional planar STEP proof (Rust → independent OCCT reader)

`BrepBody::planar_step_ap214()` is compiled only with the
`openrhino-nurbs/planar-step-proof` feature. This single-body experiment
does not change any existing exporter, UI command, default build or CI job.

The writer recertifies a canonical straight extrusion. It uses shared
vertices and edges by ID and follows directed coedges into outer and inner
loops. A through window belongs to the same closed shell, not a separate
void or a cap tessellation. A rigid frame is applied once in f64. File units
are millimetres, with 1e-6 mm declared uncertainty. This proof rejects
coordinates with 32 × f64 epsilon × world radius above that budget and
checks transformed face planarity. It does not rebase survey sites or export
the original IDs. The synthetic header uses the Unix epoch for repeatability.

## Optional transport

The canonical `body_command` adds the same read-only `exportPlanarStep`
operation in opt-in WASM and Native builds; it accepts one canonical graph,
returns the analytic STEP text and source shell ID, and never returns a mesh.
Enable `planar-step-proof` explicitly for Native Tauri or the smoke CLI.
For Web, build the ignored bindings with
`VITE_EXACT_STEP=1 node scripts/build-kernel.mjs` from `apps/desktop`;
the regular binding build leaves the export disabled. Combine with the
canonical kernel for a test build only. No user export entry is enabled here.

## Local check

From the repository root with Rust and Python 3 plus an existing
`cadquery-ocp` installation (tested 7.8.1.1.post1). No CAD input needed.

```sh
set -eu
out=$(mktemp -d)
cargo test -p openrhino-nurbs --features planar-step-proof --lib brep::body::step::
for n in 1 2; do
  cargo run -q -p openrhino-nurbs --features planar-step-proof --example planar_step -- "$n" > "$out/$n.stp"
done
python3 tools/kernel-smoke/step-proof.py "$out/1.stp" "$out/2.stp"
```

Synthetic 6 × 4 × 0.2 m wall, yaw 37° plus tilt, world origin
(12.5, −7.25, 3) m. Opening one is 2 × 1 m; opening two is 1 × 1 m.
The OCCT reader checks one solid, one closed shell, analytic lines and
planes, trimmed cap areas, both cap normals and plane offsets, and point
classification in wall material and through each window.

| Windows | Faces | Net per cap | Total surface | Volume | Sample bytes |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 10 | 22 m² | 49.2 m² | 4.4 m³ | 13,180 |
| 2 | 14 | 21 m² | 48 m² | 4.2 m³ | 18,767 |

An OCCT readback is not ISO certification, native-ID roundtrip, or a test
of Rhino, AutoCAD or Revit. No curved surfaces, assemblies, PMI or styles.
Bytes are observations, not test thresholds.

## Sources and boundaries

- [OCCT STEP translator](https://dev.opencascade.org/doc/overview/html/occt_user_guides__step.html):
  AP214, manifold solid mode and entity translations. Cross-checked a local
  OCCT 7.8 box export for product and representation contexts.
- [Advanced face](https://www.steptools.com/stds/stp_aim/html/t_advanced_face.html),
  [manifold solid](https://www.steptools.com/stds/stp_aim/html/t_manifold_solid_brep.html),
  [advanced B-rep representation](https://www.steptools.com/stds/stp_aim/html/t_advanced_brep_shape_representation.html):
  STEP Tools merged EXPRESS entity reference, not an AP-specific validator.
- Rust stays under the workspace licence (AGPL-3.0-only), with no new crate
  dependencies. The optional Python checker uses [OCP bindings](https://github.com/CadQuery/OCP)
  (Apache-2.0) and [OCCT](https://github.com/Open-Cascade-SAS/OCCT/blob/V7_8_1/OCCT_LGPL_EXCEPTION.txt)
  (LGPL 2.1 with exception). Neither is linked, bundled or installed by the writer.

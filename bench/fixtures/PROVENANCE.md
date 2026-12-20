# Public architectural fixtures

All source geometry is synthetic. The benchmark does not need project data,
network access, or a commercial CAD system. It uses the release `tomo3d`
binary. The closed twist case additionally requires a local FreeCAD reader.
An independent format oracle is not implied by an exit code
or a valid native topology report.

## Prepare and execute

From the repository root on a non-Windows shell, with Python 3.10+ and a
prebuilt release binary:

```sh
work=$(mktemp -d)
TOMO_E3_FIXTURE_OUT="$work" cargo test -p tomo-cli \
  --test e3_public_fixtures e3_public_fixture_generator -- --nocapture &&
python3 bench/run_e3.py --tomo3d target/release/tomo3d \
  --fixtures "$work" --out "$work/report" --repeats 3 \
  --freecad-python /usr/bin/python3 --freecad-lib /usr/lib/freecad-python3/lib
```

The FreeCAD interpreter and module paths vary by installation; select local
paths that import FreeCAD and Part. Supply both only if the module directory
is not already visible to that interpreter. If omitted, the twist case
remains blocked rather than being credited based on internal topology or
STEP entity counts. An attempted read that yields invalid/nonclosed shapes
fails the case. The independent process is not included in CLI latency.
The generator test is the fixture recipe, not a timed operation. The runner
uses tracked fallback files in this directory for fixture names not present in
the generated directory. Inspect both `report.json` and `report.md`. The
runner's exit code 2 indicates configured but unmeasured/unavailable cases,
not necessarily a failure of an executable case. No OS cache purge is done.

## Tracked carriers

- `curtain-open-sheet-ap214.step` is a verbatim copy of
  `crates/tomo-nurbs/src/brep/v2/fixtures/affine_quad_two_cutouts_mm.stp`,
  the project's independently authored planar affine STEP case. Its outer
  rectangle is 8×6 m. The first excluded triangle has coordinates
  (1, 1.5), (1.5, 3), (3, 1.875) in metres; the second is translated by
  four metres in x. A determinant yields 1.40625 m² each, so the net sheet
  is 45.1875 m². It is open and has no solid volume. The checked-in command
  file embeds the identical STEP text for a real `kernel apply` input.
- `roof-bounded-rational-ap214.step` is a verbatim copy of
  `crates/tomo-nurbs/src/brep/v2/fixtures/unequal-rational-roof-214.stp`.
  The fit is not inferred from display meshes. The rational patch in
  normalized parameters has (B=4u(1-u)v(1-v)), (D=1+B/2),
  (x=6(1/2+(u-1/2)/D)), (y=4(1/2+(v-1/2)/D)),
  (z=3+9B/(8D)). Integrating (z,det(d(x,y)/d(u,v))) yields
  74.58396315308225 m³. The floor and four walls total 84 m²; adding the
  cross-product area integral of the patch gives reference
  108.18104031232107 m². The test checks containment and interval width,
  not equality to a rounded scalar. The paired command file embeds the
  unchanged STEP text for an actual session import.
- `cylinder.commands.json` authors a unit-radius, two-metre analytic
  cylinder, area (6pi), volume (2pi). Its corresponding MCP fixture
  is an initialize, tools/list, and one actual exact-CAD tools/call
  (the initialized notification has no reply). The runner counts the
  actual protocol wire and tool response; UTF-8 bytes are not tokens.
- `twist.commands.json` authors a closed generic section sweep rather than
  discrete rotated slabs. A 4×4 metre square has constant section area 16 m²
  and height 16 m, hence volume 256 m³ and centroid (0,0,8) m. For
  parameter t, the normalized rotation is ((1−t²)I+2tJ)/(1+t²) and
  z=16t(1+t)/(1+t²). At t=1/2, the four section vertices at z=9.6 m are
  (−2.8,−0.4), (−0.4,2.8), (0.4,−2.8), (2.8,0.4). At z=8 m, the
  point (2.5,0,8) lies inside, (1.9,1.9,8) lies outside. The independent
  area reference is 289.651940208 m²: define
  a=16(1+2t−t²)/(1+t²)² and b=2/(1+t²), integrate
  32+4∫₀¹[2 sqrt(a²+4b²)+(a²/b) asinh(2b/a)]dt.
  Composite Simpson results at 512 and 8192 subdivisions agree within
  5.2e−10 m²; the certified kernel interval must contain the reference and
  have width no greater than 0.05 m². The world X/Y extrema are ±sqrt(8),
  and Z is [0,16]; bounds must enclose them with 1 mm maximum interval.
  Use takeoff for certified moments/area/bounds, not the informational
  scalar measurement in lint. The benchmark
  requires both actual STEP carriers to be independently read by FreeCAD:
  one valid closed solid, one shell, four B-spline sides, two planar caps,
  volume relative error no more than 1e−7, centroid/section coordinate
  absolute error no more than 1 µm. The witness does not call healing or
  mesh conversion. The version and geometric observations are retained.
- `native-skp.commands.json` authors a 4×7×5 inch box with a 90° proper
  world-axis rotation and origin (10,20,30) inches. Its native VFF writer
  must write actual polygon face loops; the strict native CLI importer
  reopens that file in a separate process into a fresh durable exact
  checkpoint. The cold lint verifies volume 140 in³, area 166 in²,
  world bounds and centroid, and 8 V/12 E/6 F. The source maps contain
  8 vertex, 12 edge, 6 face entries and one occurrence path. The case
  does not claim support for arbitrary SKP document graph/appearance,
  curved bodies, or deterministic native container GUIDs.
- `survey-panel.commands.json` uses a six-face box with exact dyadic
  thickness (1/128) m at a survey origin. Wall-width limits of 5 mm and
  10 mm must yield different results without changing closure.

Other checkpoint and command inputs are independently authored by
`crates/tomo-cli/tests/e3_public_fixtures.rs`. The 3DM case reads the
project's existing native fixture and checks durability; it does not claim
lossless native re-export of opaque source tables. The STEP witness counts
carrier records; an independent external CAD kernel is separately needed
to certify interchange sewing and mass. The continuous twist explicitly
runs that reader on each exported STEP schema; an absent reader leaves it
blocked. Native SKP exact round-trip is restricted to the certified
geometry-only profile described above.

Two separately runnable kernel-level witnesses distinguish useful partial
capabilities from those blocked end-to-end CLI cases:

- `cargo test -p tomo-cli --test e3_twisted_envelope`: four generic
  rational Sweep2 facades form an exact continuously rotated envelope.
  The test checks the control nets, section stations and coincident
  geometric boundaries; the four faces remain separate open shells.
  It does not certify a sewn, watertight tower or report solid volume.
- `cargo test -p tomo-skp --test e3_native_face_loop_witness`: an
  independently authored six-quad polyhedron uses native VFF face loops,
  then exact import/promotion and two STEP round trips. No triangle
  conversion is used. This does not enable general native SKP export
  from the CLI, curved solids or arbitrary document metadata.
  `TOMO_E3_FIXTURE_OUT` can capture the native witness; native container
  metadata may vary, so an unchanged file hash is not asserted.

These E3 partial witnesses are not counted as successful end-to-end cases
by the 12-case CLI scorecard. F1 measures the new closed sweep and the new
exact native SKP CLI path directly; results must pass every semantic
assertion rather than relying on these E3 witnesses.

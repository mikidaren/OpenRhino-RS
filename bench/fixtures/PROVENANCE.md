# Public architectural fixtures

All source geometry is synthetic. The benchmark does not need project data,
network access, or an installed CAD system. It uses the release `tomo3d`
binary. The optional external-format oracles are not implied by an exit code
or a valid native topology report.

## Prepare and execute

From the repository root on a non-Windows shell, with Python 3.10+ and a
prebuilt release binary:

```sh
work=$(mktemp -d)
TOMO_E3_FIXTURE_OUT="$work" cargo test -p tomo-cli \
  --test e3_public_fixtures e3_public_fixture_generator -- --nocapture &&
python3 bench/run_e3.py --tomo3d target/release/tomo3d \
  --fixtures "$work" --out "$work/report" --repeats 3
```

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
- `survey-panel.commands.json` uses a six-face box with exact dyadic
  thickness (1/128) m at a survey origin. Wall-width limits of 5 mm and
  10 mm must yield different results without changing closure.

Other checkpoint and command inputs are independently authored by
`crates/tomo-cli/tests/e3_public_fixtures.rs`. The 3DM case reads the
project's existing native fixture and checks durability; it does not claim
lossless native re-export of opaque source tables. The STEP witness counts
carrier records; an independent external CAD kernel is separately needed
to certify interchange sewing and mass. The continuous twist and native
exact SKP round-trip rows retain explicit unverified prerequisites.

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

These witnesses are not counted as successful end-to-end cases by the
12-case CLI scorecard.

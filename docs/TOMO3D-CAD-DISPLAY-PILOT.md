# Optional CAD display pilot (not enabled by default)

This display-only work is based on the exact #573 commit `349af3e`.
To include the candidate in a deliberate build, use
`VITE_TOMO3D_CAD_DISPLAY_PILOT=1` alongside the ordinary Vite build
options. Omit it (or set it to zero) for the standard desktop bundle.
There is no URL, preference, or file switch. Even when included in an
opt-in build, the renderer module is not needed by initial application
mount; it is loaded only for an eligible view and document.

## Narrow operating envelope

- WebGL2, a recognized non-software GPU, sufficient reported fragment
  units, array layers, dimensions and anisotropy. Missing, unrecognized,
  denied, lost, and known software contexts keep normal drawing.
  Driver information is inspected only in memory for this decision; it
  is not sent to telemetry, stored, returned by the pilot, or shown in
  its proof report.
- One Top viewport on a plain, editable standalone CAD scene (no clip,
  custom lighting, references, special analysis, mesh editing, or first-
  party overlays that can interleave). A selected text annotation
  stays with the original drawing. Small or unverifiable ranges
  use ordinary drawing.
- Text is only batched on an exactly repeated, unattended camera. It
  preserves original transparent draw order; only contiguous runs can
  use up to four separate source-array pages per submission. Pixel
  derivatives are computed before selecting a page. It keeps native
  texture sampling, geometry, glyph opacity, and an additional-memory
  budget capped at 32 MiB. Over-budget or split ranges, material or
  shader mismatches, and an unrecognized program link use the original
  Sprites. The labeled arithmetic estimates used for admission are
  not timing results.
- Curves are display-only after the existing strict certification for
  one fully selected set of simple, coplanar Line/Arc records. A
  trusted unmodified primary Rhino Top RMB pan can continue the curve
  tiles. During navigation text stays native when the camera changes;
  there is no special wheel recovery guarantee. Unsupported edits,
  mixed gestures and views retain their original paths.
- The passes never change native hit objects, document IDs or selection,
  project serialization, saved CAD or history, screenshot rendering,
  or tool/camera input. The prior drawing is restored if a draw
  throws. Context loss retires the trial for that renderer.

## Proofs and limits

The prior isolated App experiment used the real importer and a generated
editable DXF, not a user file. On SwiftShader, the separate proof path
measured 8,020 imported lines/arcs and 2,808 labels. Unselected Top used
10,836 versus 8,029 submitted calls with the same pixels; all selected
used 10,875 versus 168, with 145,996 exactly equal RGBA pixels. The
certified held Top pan kept curve tiles and drew native text; the actual
Save bytes (except their timestamp) and original selected IDs matched.
Those results do not establish FPS or performance on specific GPUs.
The real wheel proof verified native text on the first changed
projection in the unselected case; recovery after wheel is not accepted
or advertised. These observations predate the production-link guard
and do not establish behavior on hardware admitted by that guard.

For an isolated shader experiment, run the loopback Vite dev server
and `CAD_TEXT_PROOF_MULTI_PAGE=1 node tools/cad-smoke/layered-drafting-text.cjs
http://127.0.0.1:1420`. That proof directly passes the real layered
sources through the display factory pieces, not through the product
hardware check. It is intentionally not part of the App build or any
normal entry. It can test sampling/link/alpha behavior on software;
it does not permit the software driver in the normal pilot.

For package verification, build Vite with `--manifest` in the exact
base and in this branch (zero and one) with the same Node/Vite and all
other flags equal. Then run `node tools/cad-smoke/cad-pilot-footprint.cjs
BASE_DIST OFF_DIST ON_DIST`. The audit distinguishes the main static
entry and its dependencies from emitted dynamic chunks and the renderer
implementation.

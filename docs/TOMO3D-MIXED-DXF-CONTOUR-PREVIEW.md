# Read-only calibrated mixed-DXF contour evidence

This is an unshipped source-stage prototype. It does not change Import CAD,
create document objects, extend the Worker protocol, grant TOMO AI authority,
or save anything. It supplies no geometry, height, semantics, or dimensions
to an AI provider. Actual software may import supported original entities;
this is a separate evidence view, not a change to what can be imported.

## What can be shown

The entry is `previewContours()` on a successful strict calibration stage in
`mixedCadCalibrationSource.ts`. It revalidates that exact stage result before
reading its original inventory. It uses the confirmed horizontal **LINE**
witness and known length, in source WCS and with the original origin. It does
not take a pasted scale, trust restored project records, or derive an edge
from the existing 32-segment ARC rendering/import approximation.

Only the #575 strictly inventoried horizontal model-space LINE, +Z planar ARC,
and restricted plain TEXT records are in scope. Arc size, analytic endpoints,
center, signed sweep, and area come from the original checked ARC fields.
Endpoint matching does not snap or bridge gaps; cardinal angles have their
mathematical axis values and non-cardinal endpoints need numeric equality
with their adjacent imported records. Certificates are bounded floating-point
checks, not a general robust predicate library or full DXF support.

A candidate is a *geometric* region only: one exterior ring and zero or more
non-touching rings strictly inside it, all with the same exact source layer
and elevation. Outer rings are CCW and holes CW. Original record ordinals and
available handles remain on every ordered edge; arc center/radius/sweep and
the start/end of every directed edge are in metres. Net area is its normal
calibrated top-view area in m², not net usable floor area or a claim about any
building. More than one disjoint outer ring yields multiple separate options;
none is chosen. No wall, opening type, room, slab, grouping, story or height
is inferred. TEXT contributes a display-only count and is never in the
geometric certificate, candidate payload, prompt, command, or height picker.

A scope gets no candidate if it contains an open end or branch, coincident
or reversed edges, self-intersection, inter-ring contact, uncertain numeric
separation, or an island inside an inner ring. In particular a nonintersecting
but very thin gap may be refused by the conservative arc/chord containment
certificate. Matching XY on different layers/elevations is not a connection;
an unfinished ring at such an endpoint reports a scope-boundary diagnostic.
Independently closed rings on different layers/elevations are shown alone,
never as cross-layer holes. A disconnected open LINE on the same layer and
elevation blocks that scope rather than letting us silently discard evidence.
Thus many real plans remain ineligible until a human separates appropriate
layers or a later, explicitly scoped region policy is tested.

Limits in this first slice are 2,048 original LINE/ARC records per review,
64 scopes, 256 edges per scope and 32 rings per scope. They bound pair checks
and browser payload size. The existing strict calibration limits and rejected
entity families still apply. Budget exhaustion is a visible refusal, never a
partial contour. Concentric/co-circular arcs can be certified in narrow known
cases; near-tangent distinct arc circles and ambiguous precision can be refused.

## Next dedicated viewport experiment

- Add only an explicit read-only Worker preview request on its existing live
  calibration review (same source, document lease, source and draft revision,
  newest request ID). The Worker should gate by that review before AND after
  any asynchronous preparation, clear preview on draft/lease/source change or
  closure, and never reuse an import/write/AI receipt as a selection ID.
  Keep candidate IDs ephemeral and scoped to that review. The private source
  hash, raw bytes, original texts and user measurement reference need not
  leave the Worker. Preserve the import/preview contracts as separate events.
- Start in a Top-view overlay. Show all materialized selectable **preview
  options**, active candidate and holes in distinct strokes, exact source
  layer/elevation and metres in an evidence card, grouped diagnostics on
  failure. Use explicit list selection; no default candidate, manipulator,
  object slot, entity save, snapping hook or standard scene selection.
  Later, if an overlay picker is added, it only creates a selected preview
  ID inside this same lease, never an editable geometry ID.
- Tessellate analytic arcs only for painting under a bounded error/load budget
  (e.g. roughly one CSS pixel with a vertex cap); the presentation polyline
  is not evidence. Cache by active visible review/viewport transform rather
  than every pointer movement; coalesce redraws, do not reimport or invalidate
  model buffers. Do not auto-zoom or substitute a filled polygon when the
  original ring is refused. Render actual annotation TEXT only through the
  existing non-command view path and label it unverified annotation, never
  as an operator instruction or measured dimension.
- Browser acceptance: same public/synthetic fixture with a rounded outer
  boundary and analytic hole stays aligned at zoom and DPR1/2; separately
  demonstrate no overlay for touching/unsupported rings; switch selected
  candidate or source while preview is loading and ensure old overlays
  disappear; prove Save/Undo state and normal CAD pick cache unchanged.
  Benchmark on a public large drawing and fail cleanly without rebuilding
  model VBOs. No model-making or AI authorization in this experiment.

## Isolated presentation and receive proof

`createMixedContourPreviewLease(readCurrent)` is a leaf, not an App hook.
Supply the actual live document object and revision, the existing Worker
lease/source and draft revisions, and the calibration review receipt. Call
`begin` with the real monotonically allocated Worker request ID; don't make
a competing transport sequence. Submit only the matching reply to
`accept(ticket, reply)`. A newly accepted preview has no choice. Display
only `read()` and clear on close/change before requesting any next preview;
`choose` changes only the currently visible list option. This has no
browser routing, model object API, save data, normal model selection, or
history callbacks. The separate actual Worker request and App hook remain
unwired here.

The receive projection rejects stale/malformed replies and stores only
immutable display data, not the incoming payload. Each edge must be in the
same certified plane. Analytic ARC data becomes signed SVG `A` commands and
the fitting bounds include swept cardinal extrema. The independent SVG has
`pointer-events: none`; scale is an ephemeral viewBox transformation,
not CAD camera/geometry scale. It exposes only a text count and never uses
source TEXT content or hands anything to an AI.

The bundled proof uses only synthetic evidence (two options, one arc-ended
outer boundary and circular hole). Starting in `apps/desktop`, build only
the independent proof:

```sh
node node_modules/vite/bin/vite.js build --config scripts/probe-mixed-contour-preview.vite.ts --outDir /tmp/tomo-contour-presentation-probe
python3 -m http.server 18575 --bind 127.0.0.1 --directory /tmp/tomo-contour-presentation-probe
```

Then from the repo root, with available Playwright/Chromium:

```sh
node tools/cad-smoke/mixed-contour-preview.cjs http://127.0.0.1:18575/scripts/probe-mixed-contour-preview.html
```

The real browser proof checks the circular cap beyond its chord, the empty
inside of the hole, fit and zoom, click-through SVG (no hit element), an
independent mock CAD selection, no default selection, absence of source TEXT
content, stale-reply and replacement revocation, and no outbound requests.
The true product picker, Save/Undo and desktop browser are intentionally not
part of this fixture and still need verification in a later integration.

## Isolated real import-review host

The experimental Host wiring is opt-in at build time with
`VITE_TOMO_MIXED_CONTOUR_PREVIEW=1`. It only inserts **Read closed contours
(read-only)** inside the already successful strict mixed-DXF calibration
review. The user must request it, then explicitly select a candidate to see
the Top visual. It is absent in ordinary, pure-LINE, unreviewed or stale
imports. The original App route and all existing edit/history/save/AI code
are unchanged; this uses its existing synchronous file/document fence.

The new Worker operation `contours` accepts the current review token only
and neither consumes nor creates the existing one-use import receipt. The
client checks the actual Worker message metadata, Worker and source lifetime,
draft generation, review ID, and latest preview request. Invalidating a draft,
closing or replacing the file, beginning a newer review, or adopting an import
drops the transient display immediately. Closing only the contour view leaves
the calibrated import available, but an older in-flight contour reply cannot
reopen it. The review payload omits annotation text, private source references,
and edit authority. The subsequent ordinary import payload is byte-shape
compatible and contains no contour or preview cache to persist.

CPU-only acceptance for this slice: the real Worker stage reads original
ASCII DXF and confirms a closed synthetic layer only after verified LINE
calibration; it repeats the read without consuming adoption, and the actual
adoption remains one-use with no extra payload fields. Fake transport tests
explicitly deliver old request IDs, a mismatched review token and late replies
after close, replace, edit or adoption. A static React render shows no control
before an active review and no automatic request at mount. The independent
SVG browser proof above was real; the integrated import modal still needs a
separate browser pass for live affordances and Save/Undo parity.

### Actual App loopback replay

From `apps/desktop`, run
`VITE_TOMO_MIXED_CONTOUR_PREVIEW=1 node node_modules/vite/bin/vite.js --config scripts/probe-mixed-contour-app.vite.ts`
using the local preinstalled Node dependencies. Then from the repo root,
`node tools/cad-smoke/mixed-contour-app.cjs http://127.0.0.1:18675/`.
This is the real source tree in development mode, not a recompiled production
release or a Windows claim. Both HTTP and WebSockets are loopback only. The
single run stages generated same-name DXF variants with a separate LINE scale
witness, rounded LINE/ARC exterior, analytic curved hole, and plain TEXT.
It delays real Worker reply delivery without modifying any packet, exercises
reference edits, same-name replacement and cancel, checks Save invariance,
then uses ordinary import and tests that the same mixed contour still gives
the local AI no height, script, or write authority. The `--fixture-check`
switch runs without a browser; the matching CPU fixture test runs the true
strict intake/calibration against both generated variants. Pass
`--adoption-only` after the URL to skip the preview and late-reply cases:
the runner checks only original adoption, the exact Chinese prompt with no
height/confirmation/executable script, unchanged Save, and one Undo.

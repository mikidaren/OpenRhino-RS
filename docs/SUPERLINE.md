# SuperLine · SketchUp profile · Refs #715

Accepted product specification, not a completion report. The authority for edits is
KernelSessionV2 (tomo.brep/2) on native and WASM. The viewport sends world picks
and topology handles, renders derived buffers and owns no fallback geometry.

## Rhino and SketchUp entry points

Rhino exposes a standalone SuperLine button in the first left palette row.
The adjacent space is intentionally empty. The bare SuperLine command uses
the same V2 pencil. Ordinary Rhino Line and L keep their two-point behavior.
In SketchUp the Line shortcut and the pencil button both start SuperLine.

## Contract and implementation order

- S0–S3. One accepted stroke is one reversible kernel transaction including intersections,
  overlap normalization, splitting and bounded region discovery across commands.
  Preserve loose ends. Only real 3D contacts count. Close on arbitrary planes, reuse
  existing boundaries, discover every minimal cell including self-crossings. Inner
  loops yield editable inserts and trimmed surrounding faces. A deleted region
  remains void until explicitly retraced. Erase a divider to heal coplanar faces.
- S4. SketchUp L, Line, SuperLine and pencil share continuous click/drag drawing.
  Closure resets the start. Escape drops the pending segment then exits. Space
  selects. Camera motion preserves the gesture. Axis keys right/left/up, down for
  parallel/perpendicular, Shift hold, Alt cycle, hover inference, point/edge/face
  snaps, occlusion and X-Ray. Explicit constraint wins. Display inferred color,
  guides, dimension, cut points and candidate regions. Accept unit lengths,
  absolute and relative coordinates. Amend the latest stroke before the next pick.
- S5–S7. Preserve closed solids; allow attached sheets via cross-shell associations.
  Identify sealed shells, inherit orientation, UV, material and references. On heal
  prefer larger area then stable ID. Preserve independent neighbors through extrusion,
  recess and through-cut. Linked vertex/edge move, auto-fold, connected selection,
  component propagation. Real curves participate. Straight chords by default,
  explicit on-surface and projection tools for curved trims. Hidden geometry excluded,
  locked and out-of-context geometry reference only. Respect groups and active layer.
- S8. Share the exact document with Rhino. Preserve legacy data, never infer exactness
  from tessellation. Reopen with topology intact. Serialize confirmed input, discard
  stale previews. One history entry per stroke. Use local spatial queries and incremental
  changes. No arbitrary polygon count or world-axis limits. Distinguish snap pixels
  from model tolerance. Geometry failure leaves the session intact.
- S9. Verify native and WASM, then real Chromium gestures. Log hardware, model, versions
  and p95. Targets 60 FPS, snap 16 ms, line 50 ms, closure 100 ms; test 100k and 1M edges.

## Acceptance scenarios

T01 separate strokes close; T02 pentagram; T03 floor-plan partitions; T04 through-window;
T05 nested frames; T06 pitched roof; T07 folded roof; T08 floor/wall junction;
T09 canopy; T10 arch; T11 cylindrical curtain wall; T12 linked components;
T13 erase/heal; T14 undo/redo compound partition; T15 reopen and edit;
T16 Rhino round-trip; T17 large model; T18 six-sided shell recognition.

## Reproducing the second-stage checks

Use a blank document in the SketchUp profile. Select Top in the view menu,
press L without clicking the canvas first, then draw a rectangle. Pause at
the first point before closing it. The blue candidate must leave three
committed curves and three undo steps. Click to publish one four-edge face.
A diagonal between opposite endpoints gives two faces sharing one edge.
Delete the divider, then undo and redo. Expect one, two, then one face.

Draw a second rectangle. Use two vertical and two horizontal dividers,
pressing Escape once between cuts. Expect 2, 3, 6, then 9 faces and 24 edges.
Switch to Perspective and pull only the middle cell. The open shell should
have 13 faces and 32 edges. Retain the 16 original vertices and add four
cap vertices. Undo, redo, save the project, open it in a fresh session and
undo the pull. A diagonal across one cell should give 10 faces and 25 edges.

After clicking Top, Perspective or Zoom Extents, press L without first
clicking the canvas. A new pencil gesture should own the next point.
Click 21 alternating high and low points inside the canvas without waiting
for each Worker reply. Check 20 contiguous super_line transactions and
20 undo entries. A new command or Esc must retire the previous gesture.

Close a unit square from (1000000,1000000,0) to (1000001,1000001,0).
Bisect it at y = 1000000.5 and undo. Expect one face, two faces and one
face. Compare world coordinates after applying the rigid placement. The
surface profile and its topology use local coordinates.

With a loose line, type a new length without moving the pointer. Repeat,
then move the pointer in a different direction and type the next length.
The revision for each correction should be reversible. The new line starts
at the corrected endpoint. A stroke already split or consumed into a face
does not yet support length correction.

For an open fold, close the floor first and use one floor edge to
complete the wall. Check one open shell, two faces, seven edges, six
vertices and two mutually paired coedges. Keep the original floor body,
face and whole boundary IDs. Move the shared edge and undo. Move one
corner out of both planes and check the two new fold edges. For a gable,
cut from eave to ridge and then to the opposite eave. Expect four faces,
twelve edges and nine vertices. A canopy meeting the middle of a wall
forms a three-way junction. Keep separate manifold shells and check a
new cut reaching the junction inserts a vertex on both shells.

For a planar insert, draw a square within a larger planar sheet. In SketchUp,
click the inner face once and press Delete. Check one
face with a free inner loop. Save, reopen and draw away from the hole.
The hole should remain open. Retrace a complete free rim edge in either
direction to refill. Undo restores the hole. Deleting a through-hole
wall or an arbitrary outer face is outside this operation.

For a solid test, close a cube of side 6 and split a face along its diagonal.
Pull the half-face by 2, undo and recess by 2. The expected volumes are
252 and 180. Separately draw a centered square of side 2 in an uncut face
and push it to the opposite face. Expect volume 192, two trimmed faces,
four tunnel walls and a twin on every coedge.

### Performance measurement

Measure sparse edits separately from global intersections. The background
fixture uses 1,000 segments per degree-one curve. Point j on curve i is
(j / 20, i / 50 + 0.005 × (j mod 2), 0) in model metres for j from 0 to
1,000. Confirm 100,100 or 1,001,000 displayed vertices before timing.
Use a separate area of the viewport for 20 four-stroke rectangles. Record
pointer release to receipt of the matching committed delta, keeping the
60 open and 20 closing strokes separate. This does not measure final
presentation or prove the frame-rate target.

### Three-face junction replay

Draw a 20 by 20 floor and an upright wall along its front edge. Draw a
20 by 10 canopy at height 10 with its back edge across the wall. The wall
divider and the free canopy edge should share both endpoints. Select that
edge and move it vertically. Check both shells in preview, on release and
after a single undo and redo. Repeat from one endpoint and check that the
opposite endpoint stays put.

MovePencilJoint resolves complete matching straight edges in world space
on open planar shells. One edge must be a divider and the other free.
Document objects must be eligible for merging on the same layer. Incidence
is derived again on each move. Partial overlaps and isolated point contacts
do not establish a joint. No association is saved separately.

### Repeated rectangles and recovery

Use the same 100 pointer locations at both model sizes. Verify all 80
commands are axis-aligned and that every fourth stroke closes a new face.
Check the first segment of each new rectangle separately for contention
with automatic checkpoints. A new start point restarts the existing idle
timer without adding a revision. Leaving the tab still flushes pending work.
The local recovery size limit still applies. Check manual Save separately.

After dwelling at a previous corner, try a starting point near its imaginary
45-degree diagonal. The pencil should track orthogonal guides within the
same six CSS pixels as axis inference. Angled references require an acquired
edge. Ordinary Rhino polar tracking remains available.

### Shared definition pencil

In SketchUp, double-click the same visible block leaf to start SuperLine in
its root occurrence. The selected occurrence supplies the display transform
and the layer for new strokes. The kernel maps the two world picks into
definition metres and runs a normal V2 stroke on the ungrouped direct leaves
of that definition. Committing changes the shared definition in one history
entry. Other definitions and loose model entities stay outside that edit.
Escape drops a pending start, then leaves the tool. Check that the next
ordinary stroke goes to the model. Rhino's BlockEdit keeps its replacement
line prompts.

Use two occurrences of one definition (one mirrored) plus a similar box
with an independent definition. Draw a divider on the mirrored box, check
both linked faces and compare the independent box. Undo, redo and reopen.
Also draw a loose triangle across three clicks and a closing click. Check
that undo restores the two previous lines.

### Planar face paint

Paint both sides of a divider differently. Delete the divider. Keep the
larger face's ID, chart and override. Compare signed planar areas including
holes, then use the smaller stable face ID on ties. Verify that bindings
to retired faces disappear. On another cut both trims must retain the
same plane coordinates and paint. Checkpoint replay verifies the original
stroke for edits that also inherited face bindings. Reopen and undo each
step. This applies to straight-sided planar partitions within one body.

### Cylindrical generators and large scenes

Open a capped V2 cylinder with local radius 10 and height 20. In the SketchUp
profile draw from (0,-10,20) to (0,-10,0). The original seam and the new rail
bound two circular walls. Draw a second rail at (-10,0) and a third at (6,8).
Expect one solid with 4, 5 and 6 faces including the two caps, then 6, 9 and
12 edges respectively. Repeat a rail in reverse without adding history.
Undo, redo and reopen. A diagonal between opposite rims remains a straight chord.
Enable Quad to target the four analytic stations on either rim by mouse.

The kernel recognizes a complete, unperforated circular cylinder in body-local
XY with a positive local Z sweep, including rigid placements. Repartitioning
uses circular arc profiles, exact extrusion, paired rails and shared cap edges.
The original sector ID stays on the lower-angle piece. Its new neighbor inherits
face paint. This changes the surface representation from a periodic cylinder to
swept circular arcs. Tools restricted to a primitive cylinder may no longer apply.
Face and shell handles survive. Edge and vertex handles are rebuilt.

For an incremental host, a pencil execute can include deltaChordTolerance.
The reply carries the same change set as a read against the preceding revision.
When a change exceeds journal capacity the ordinary read contract still applies.
Snap queries retain the original sampled strip and traverse prefix, strip and
suffix in order. Measure release to returned geometry separately from display
latency. Draw 20 rectangles outside the background at each size and check
the 60 ordinary and 20 closing strokes separately.

### Dense strokes and batch size

KernelSessionV2 accepts up to 32,768 new entities per batch, inclusive.
Document admission also reserves room for layers, materials and block rows.
When cutting degree-one NURBS, a continuous run of untouched spans retains
its weights and knot intervals. A junction, repeated knot or consumed edge
ends that run. A stroke that exceeds the batch size is rejected atomically.
This does not change the array, instance traversal or file decoder limits.

Segment snapping keeps the nearest 64 candidates in source order on ties.
A previous full window predicts the initial search radius. When fewer than
64 hits qualify, search the full aperture. Parallel views use inflated
block bounds, including when the view direction is oblique.

### Surface commands in both interaction profiles

Choose SuperLine and enter a mode before the first point or after anchoring it.
In SketchUp, click the mode pill or focus the command input before typing
SplitFace. Single-letter shortcuts remain active over the canvas.

A sheet split updates existing bodies and inserts new bodies together.
The document checkpoint retains the stroke for mixed-operation replay.
A wall cut with unchanged object rows records only its topology change.
Exercise both unpainted and painted projects through cold reopen and undo.

Ring takes one point on the cylinder. It splits every angular sector at that
axial station. A later generator crosses all existing bands. Undo treats each
cut as one transaction. Repeating a station leaves the revision unchanged.

Project takes two points above a NURBS height field with affine local XY
coordinates. It projects along the body's local Z axis. OnSurface uses
closest surface parameters at the two endpoints and traces the straight
UV segment between them. Both operations clip to the chart's domain or
line and circular-arc trim loops, including inner loops. Each surviving
interval produces a NURBS curve by rational restriction across knot spans.
The source surface stays intact.

SplitFace (分面) uses the same local Z projection. Draw across an open
height field bounded by straight UV segments. A stroke can cross several
cells of the same chart, a concave boundary and inner loops. Each cut must
reach the trim at both ends. A stroke stopping in material leaves the
transaction unchanged. Each result keeps its source NURBS surface, rigid
placement, layer, object finish and face binding. Each has its own body
identity. Pick any sheet to Move it. One Undo restores the entire cut.

The Rust surface_trace::trimmed_sheet constructor accepts a full patch and
oriented UV loops (counterclockwise outside, clockwise inside). For a cut,
the kernel connects boundary paths across pairs of trim hits and assigns
untouched holes to the surrounding region. Display triangulation uses the
same saved UV boundaries, normalized into the display grid's knot domain.

Reproduction on a 6 × 3.6 m twisted canopy with a central 3 × 1.8 m void:
- Cut from (-1,1.8,6) to (7,1.8,6). Both panels have an open notch.
- On the original, cut at y = 0.6. Only one panel owns the inner loop.
- Open the void to the upper edge and repeat at y = 1.8. Three sheets remain.

On a partitioned cylinder, SketchUp clicks select a wall panel. Rhino
uses Ctrl+Shift+click. The panel belongs to the solid and can take a
face finish. The caps retain ordinary body selection.

### Direction and curved openings

In either toolbar choose SuperLine → Direction. Pick two world points
to specify a parallel projection axis, then the two ends of the line.
The first pair creates no geometry. The command uses the closest
candidate by perpendicular depth of its first piece's midpoint.
It retains all clipped pieces on that sheet or one cylinder branch.
On the same cylindrical body, follow touching endpoints from that branch across panel seams, sort along the stroke and join the supported spans as one clamped NURBS curve.

- On a 6 × 3.6 m bilinear canopy, use a plan circle centred at (3,1.8)
  with radius 0.9. Set the axis from (0,0,0) to (0.3,0.15,-1).
  Project (-1,1.8,6) to (7,1.8,6). Two rational traces stop at the hole.
- Use SplitFace on a fresh sheet along y = 1.8 or y = 2.16, or from
  (3,-1,6) to (3,5,6). The local Z cut opens the circular rim into
  two independent notched sheets. Each can be selected and moved.
- On the radius 5.4 m rotunda use the axis (0.05,1,0.1) from the origin.
  Draw (0.25,-8,4.2) to (1.1,-8,5.4) onto the near panel.

The Rust spline_trimmed_sheet constructor accepts oriented UV line,
arc and positive-weight NURBS spans through degree 16 on a regular unit-domain
single-span tensor patch with a certified injective chart. Trim edits use
homogeneous subdivision. Only display uses a tessellated rim. Cuts
require transverse, paired crossings. Direction creates curves.
SplitFace still uses local Z. Cylinder projection requires a rectangular
UV panel. Plane projection supports single-face sheets.

### SlopeSplit and multi-panel Direction

Pick SuperLine → SlopeSplit (斜投分面). The first pair specifies the
projection axis. The second pair specifies the finite source line.
The first pair creates no objects. A short stroke cannot divide a sheet.
One committed operation replaces the original and creates its neighbours
on the same layer. Each has its own object ID and retained trims.

On the canopy use (0,0,0), (0.3,0.15,-1), (-1,1.8,6), (7,1.8,6).
The native regression uses a bicubic loft with variable plan width,
a twist and a rational inner loop. The bilinear case uses a rational
section directly. Higher orders require a monotone homogeneous section
in one UV coordinate. Cubic UV pieces are subdivided until every lifted
control point is within 1e-9 m of the projection plane. The retained
3D curve is composed from the patch and its corresponding UV span.
This bounds plane residual, not Hausdorff distance near a tangency.

On the 5.4 m cylindrical facade use Direction, (0,0,0), (0,1,0),
(-4,-8,2.2), (4,-8,9.4). Select the resulting curve as a single object.
It follows vertical and horizontal seams. One undo removes the whole
curve. On the default light layer shaded edges and curves use separate
contrasting colours. Explicit finishes keep their authored colours.

### Remaining coverage

Oblique projected trims on cylinders, non-affine local Z shortcuts, multi-knot supports, folded or multi-branch sections, cross-body wall projection, tangencies and coincident cuts, general cross-shell attachments, nested component editing,
deletion beyond simple inserts, cross-body material conflicts, complex folds and sustained
large-model frame rate remain open.

# Gap Report — Hazza Bin Zayed Stadium: Kinetic Architecture & `openrhino animate`

Build: `py examples/hazza-stadium/build_hazza.py` (exit 0, 21s total).
Blueprint 116 nodes / 107 wires; buckets {'Plaza': 5, 'Bowl': 3, 'Podium': 1, 'Pitch': 1, 'PitchLines': 6, 'Diagrid': 1, 'Louvers': 1, 'HexVeil': 1, 'Roof': 1, 'Oculus': 1, 'Steel': 1}.
Artifacts: {'hazza.obj': 1291521, 'hazza.mtl': 419, 'hazza.step': 4899743, 'hazza_render.png': 4411453, 'hazza_kinetic.gif': 416449}; keyframes ['frame_end.png', 'frame_mid.png', 'frame_start.png'].

## What worked

- **`kinetic_t` (input.float_slider 0..1, default 0.35) drives two kinetic systems in one DAG:**
  `math.lerp` -> `panel.louvers.open_angle_deg` = lerp(12, 82, t) (32x8 = 256 palm-bole blades,
  blade_d 3.2, blade_t 0.24, along_u) and `math.lerp` -> `transform.scale_xyz` sx/sy =
  lerp(1.0, 0.32, t) on the merged oculus disc+spokes+hub (tilted 2.7deg to the roof slope).
  `openrhino animate --param kinetic_t=0..1 --ping-pong` therefore re-evaluates the *same*
  blueprint per frame with no script-side geometry rewriting — louvers pivot and the oculus
  visibly retracts to a central hub, revealing the pitch. Static eval used kinetic_t=0.45.
- **`panel.diagrid`** (u28 v8, strut 0.45/0.65, inset_glass=false) on 5 elliptical
  curve.nurbs rings via list.collect_curves gives the structural steel drum; a second drum
  offset -2.4m feeds `panel.hex_grid` champagne veil, +2.4m feeds the louvers. Separate ring
  sets per panel node avoids relying on curve fan-out semantics. Both panel nodes are
  wired from their **`"frames"`** output pin (not `"geometry"`, which is empty for
  panel.diagrid/hex_grid) via `emit(..., "frames")`, so diagrid + hex veil geometry is
  non-empty in the export, snapping into view behind the kinetic louvers.
- **Round 2 QA fix — concourse podium collar + recessed pitch:** a solid elliptical
  hollow podium skirt (`panel.shell` loft of 4 level rings, rx90.8m, Z0->9.5m,
  warm sand-concrete [188,184,176]) seals the lower facade around the bowl
  perimeter, and the pitch shrank 105x68 -> 96x62m recessed 0.6m below the z9.5
  collar (top z8.9; corners inside the rx68 collar ellipse). No sightline through
  the louver gaps below z9.5 can reach green turf: zero grass visible from outside,
  while the pitch stays fully visible from above through the open oculus.
- **`panel.shell`** annular ghutra canopy (thickness 0.6, u48 v10) lofted from 4 concentric
  elliptical rings whose z slopes 52m west -> 40m east; drum top edges use the same
  `45 - 5.5*cos(theta)` slope so the facade tucks under the canopy instead of piercing it.
- Bowl/pitch/plaza from ellipse-scaled cylinders + boxes (Harbin pattern): OPEN hollow
  stepped bowl lofted by `panel.shell` (never solid discs, which swallow the pitch),
  pitch slab on the z8.2 inner floor disc, white line boxes + torus circle.
- **`openrhino animate`** produced a real looping GIF (416449 bytes,
  20 frames, 10fps, ping-pong, orbit -45..-15, elevation 30) plus start/mid/end keyframes
  showing louvers opening and oculus shrinking. Camera orbit + parameter sweep compose well.

## Gaps / next steps

1. **Per-blade hinge variation**: panel.louvers takes one global open_angle. Real palm-bole
   facades phase blades by height/sun angle. Needs either an angle-list input or a
   `phase`/`wave` parameter (e.g. angle = base + amp*sin(u*k + t*2pi)) — the echo-wave idea.
2. **Non-linear easing**: math.lerp is strictly linear; arrivals should ease (smoothstep /
   cubic). A math.remap with curve or an `math.ease(t, kind)` node would let kinetic_t drive
   mechanical motion believably; ping-pong GIF currently reverses at constant speed.
3. **Oculus as true petals**: scale_xyz disc is a *retracting iris*, not translating petals.
   Petals need per-petal transform.move offsets = direction * lerp(0, dx, t) — expressible
   today (8-12 move nodes fed by one lerp via math.mul by constant), but verbose; a
   `list.copy_to_points` + radial-offset helper would make petal roofs one node.
4. **Camera path keyframes**: animate supports orbit/elevation ramps only. Interpolated
   camera keyframes (position+target, catmull-rom) would enable fly-throughs that dive
   through the retracting oculus toward the pitch.
5. **KineticTimeline UI**: the slider is node-only. Exposing kinetic_t ranges as named
   timeline tracks (parameter + orbit + elevation keyframes, playhead scrub in viewport)
   would make the GIF workflow interactive; today it is CLI-only.
6. **Panel glass tint**: diagrid/hex veins share one viewport colour; inset_glass=false
   avoids an uncoloured glass bucket. A per-output color on panel nodes (frames/glass)
   would let glass diagrid bays read as glazing.
7. **Louver self-shadow depth**: at 82deg blades are edge-on and nearly vanish — correct
   physics, but a slight thickness/darkening ramp with angle would keep the open state
   legible in flat-shaded renders.

## Verdict

Kinetic architecture is production-usable today for global-parameter mechanisms
(louvers + iris oculus + orbit in one animate call). The missing pieces are *phased*
motion (per-instance easing/phase), petal-translate helpers, camera keys, and a
KineticTimeline UI — all additive, none blocking.

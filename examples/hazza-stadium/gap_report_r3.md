# Gap Report R3 — Hazza Bin Zayed Stadium: Translucent Kinetic Oculus + Champagne Veil

Build: `py examples/hazza-stadium/build_hazza.py` (exit 0, 27s total).
Blueprint 129 nodes / 119 wires; buckets {'Plaza': 5, 'Bowl': 3, 'Podium': 1, 'InnerDrum': 1, 'Pitch': 1, 'PitchLines': 6, 'Diagrid': 1, 'Louvers': 1, 'HexVeil': 1, 'Roof': 1, 'Oculus': 1, 'Steel': 1}.
PBR (material.pbr after bucket merge): {'Oculus': (120, 188, 228, 0.48, 0.08, 0.12, 'KineticOculusRoof'), 'Louvers': (216, 186, 132, 1.0, 0.28, 0.58, 'ChampagneLouvers'), 'HexVeil': (216, 186, 132, 1.0, 0.28, 0.58, 'ChampagneHexVeil'), 'InnerDrum': (54, 56, 62, 1.0, 0.85, 0.05, 'DarkCharcoalInnerDrum'), 'Diagrid': (220, 225, 232, 1.0, 0.24, 0.72, 'SteelDiagrid'), 'Steel': (220, 225, 232, 1.0, 0.24, 0.72, 'SteelDiagridRim')}.
Artifacts: {'hazza.obj': 1385333, 'hazza.mtl': 981, 'hazza.step': 5402449, 'hazza_render.png': 4411453, 'hazza_r3_closed.png': 3687708, 'hazza_r3_open.png': 3687708, 'hazza_r3_hero.png': 3687708, 'hazza_r3_kinetic.gif': 409781, 'hazza_r3_closed.obj': 1385309, 'hazza_r3_open.obj': 1385257, 'hazza_r3_hero.obj': 1385377, 'hazza_r3_closed.mtl': 981, 'hazza_r3_open.mtl': 981, 'hazza_r3_hero.mtl': 981}; keyframes_r3 ['frame_end.png', 'frame_mid.png', 'frame_start.png']; gif_ok=True png_ok=True.

## R3 upgrades

- **Translucent retractable oculus roof (`material.pbr`, opacity=0.48):** the merged
  oculus disc+spokes+hub bucket is wired through `material.pbr`
  (120,188,228, opacity 0.48, roughness 0.08, metalness 0.12, name KineticOculusRoof)
  *after* `merge_tree` and before `output.viewport`, so the tag survives to OBJ/MTL
  (Kd + `d 0.4800` / Pr / Pm) and into the renderer's translucent second pass. At
  `kinetic_t=0.0` (closed) the saturated emerald pitch (36,165,82) and stepped bowl
  read through the sky-blue roof; the separate opaque steel rim ring (Steel bucket)
  frames the opening. As kinetic_t animates 0->1 the roof retracts (scale 1.0->0.32)
  while the 256 palm-bole louvers open 12deg->82deg.
- **Anodized champagne metallic louvers/veil:** Louvers and HexVeil buckets wired
  through `material.pbr` (216,186,132, opacity 1.0, roughness 0.28, metalness 0.58).
- **Steel diagrid:** Diagrid + Steel rim wired through `material.pbr`
  (220,225,232, opacity 1.0, roughness 0.24, metalness 0.72). Viewport RGB matches
  the PBR RGB for every tagged bucket.
- **R3 renders:** `render` has no `--param`, so closed/open/hero each eval to
  `hazza_r3_<state>.obj` first, then render 1280x960 `--bg light --mode shaded`
  (persp->`--views perspective`, quad->`--views 4view`). Closed/open are perspective,
  hero (kinetic_t=0.55) is 4view. GIF: `animate --param kinetic_t=0.0..1.0
  --frames 20 --fps 10 --ping-pong --orbit -18..18 --width 720 --height 540
  --bg light` (spec `--orbit 36` = 36deg total sweep); GIF89a + NETSCAPE2.0
  infinite loop verified in-script. Canonical hazza.obj/step/render (t=0.45)
  retained for backward compatibility; R2 hazza_kinetic.gif superseded by the R3 GIF.

## What worked (carried from R2)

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
- **`openrhino animate`** produced a real looping GIF (409781 bytes,
  20 frames, 10fps, ping-pong, orbit -18..18, bg light) plus start/mid/end keyframes_r3
  showing louvers opening and oculus shrinking. Camera orbit + parameter sweep compose well.

## Gaps / next steps

1. **Per-blade hinge variation**: panel.louvers takes one global open_angle. Real palm-bole
   facades phase blades by height/sun angle. Needs either an angle-list input or a
   `phase`/`wave` parameter (e.g. angle = base + amp*sin(u*k + t*2pi)) — the echo-wave idea.
2. **Non-linear easing**: math.lerp is strictly linear; arrivals should ease (smoothstep /
   cubic) in-graph. A math.remap with curve or an `math.ease(t, kind)` node would let
   kinetic_t drive mechanical motion believably; the GIF's cosine ping-pong easing
   currently lives in the CLI, not the blueprint DAG.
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
6. **Panel glass tint (R3 update)**: diagrid frames + hex veil now carry distinct PBR
   (steel vs champagne) via bucket-level material.pbr, but panel nodes still share one
   tag per bucket; a per-output PBR on panel nodes (frames/glass separately) would let
   inset_glass bays read as glazing in the same call.
7. **Louver self-shadow depth**: at 82deg blades are edge-on and nearly vanish — correct
   physics, but a slight thickness/darkening ramp with angle would keep the open state
   legible in flat-shaded renders.
8. **Aerial pitch sightline (pre-existing R2, unchanged by R3)**: from the elevated
   perspective camera the pitch near-edge strip is visible through upper louver gaps
   above the z9.5 podium (also present in the R2 render). Ground-level sightlines below
   z9.5 stay sealed by the podium skirt; sealing the aerial sightline needs an inner
   drum wall between bowl top (z19) and roof — out of R3's PBR-only scope.

## Verdict

Kinetic architecture is production-usable today for global-parameter mechanisms
(louvers + iris oculus + orbit in one animate call). The missing pieces are *phased*
motion (per-instance easing/phase), petal-translate helpers, camera keys, and a
KineticTimeline UI — all additive, none blocking.

"""Hazza Bin Zayed Stadium (Al Ain) — KINETIC parametric Blueprint build (R3).

使用 ONLY `py.exe` + `target/debug/openrhino.exe eval/render/animate`。

形态 (~190 x 156 x 52 m):
  * FIFA bowl: stepped elliptical concrete tiers + recessed 96x62 emerald
    pitch (top z8.9, 0.6m below the z9.5 inner collar) with white lines,
    fully enclosed by a warm sand-concrete concourse podium skirt ring
    (elliptical hollow wall z0->9.5 at rx90.8) so no green shows outside.
  * panel.diagrid outer steel drum (5 elliptical NURBS rings -> collect ->
    diagrid u28 v8), champagne panel.hex_grid inner veil.
  * KINETIC panel.louvers palm-bole facade: open_angle = lerp(12,82,kinetic_t).
  * Ghutra parasol roof: panel.shell annular canopy, 52m west -> 40m east.
  * KINETIC retractable oculus: translucent elliptical disc + spokes + hub,
    horizontal scale = lerp(1.0, 0.32, kinetic_t) via transform.scale_xyz,
    retracting to a central hub and opening the roof over the pitch.
  * Desert limestone elliptical concourse plinth + entry slabs.

R3 PBR (`material.pbr` wired after each bucket merge, before viewport):
  * Oculus roof: 120,188,228 opacity 0.48 roughness 0.08 metalness 0.12 —
    closed (kinetic_t=0) the emerald pitch shimmers through the roof.
  * Louvers + hex veil: anodized champagne 216,186,132 opacity 1.0
    roughness 0.28 metalness 0.58.
  * Diagrid + steel rim ring: 220,225,232 opacity 1.0 roughness 0.24
    metalness 0.72.
  * InnerDrum: dark charcoal 54,56,62 opacity 1.0 (opaque inner concourse
    drum at rx90.2, z9.0 -> roof soffit, sealing side sightlines so no
    green pitch can show through the facade louvers).

运行 (仓库根目录): py examples/hazza-stadium/build_hazza.py
产物: hazza.blueprint.json / hazza.obj(+mtl) / hazza.step / hazza_render.png /
      hazza_r3_closed.png / hazza_r3_open.png / hazza_r3_hero.png /
      hazza_r3_kinetic.gif / keyframes_r3/*.png / gap_report_r3.md
"""
import json
import math
import pathlib
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "examples" / "hazza-stadium"
EXE = ROOT / "target" / "debug" / "openrhino.exe"
T0 = time.time()

# ------------------------------------------------------------ blueprint ----
nodes, wires = [], []
BUCKETS = {k: [] for k in ["Plaza", "Bowl", "Podium", "InnerDrum", "Pitch",
                           "PitchLines", "Diagrid", "Louvers", "HexVeil",
                           "Roof", "Oculus", "Steel"]}
_counter = [0]

def add(kind, params=None, label=None, nid=None):
    if nid is None:
        _counter[0] += 1
        nid = f"n{_counter[0]}"
    nodes.append({"id": nid, "kind": kind, "position": [0, 0],
                  "params": params or {}, "label": label})
    return nid

def wire(fn, fp, tn, tp):
    wires.append({"id": f"w{len(wires)+1}", "from_node": fn, "from_pin": fp,
                  "to_node": tn, "to_pin": tp})

def F(v):  return {"kind": "Float", "value": float(v)}
def I(v):  return {"kind": "Int", "value": int(v)}
def S(v):  return {"kind": "String", "value": v}
def B(v):  return {"kind": "Bool", "value": bool(v)}
def V3(p): return {"kind": "Vec3", "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}

def pts_json(pts):
    return S(json.dumps([[round(float(c), 4) for c in p] for p in pts]))

def emit(bucket, geo, pin="geometry"):
    """Bucket entries are (node, output_pin) — panel.diagrid/hex_grid expose
    `frames`, not `geometry`; wiring the wrong pin silently drops the mesh."""
    BUCKETS[bucket].append((geo, pin))
    return geo

def box(bucket, wd, dp, ht, c):
    n = add("solid.box", {"width": F(wd), "depth": F(dp), "height": F(ht), "center": V3(c)})
    return emit(bucket, n)

def beam(bucket, p, q, w, d):
    n = add("solid.beam", {"start": V3(p), "end": V3(q), "width": F(w), "depth": F(d),
                           "end_width": F(0.0), "end_depth": F(0.0)})
    return emit(bucket, n)

def pbr_wrap(geo, r, g, b, opacity, roughness, metalness, name):
    """material.pbr after merge: tags the merged mesh with PBR fields
    (opacity/roughness/metalness + RGB + material name). Applied at the
    viewport stage so merge_two (which keeps bucket-a's material) cannot
    dilute it, and so panel `frames` pins are already merged to geometry."""
    n = add("material.pbr", {"r": F(r), "g": F(g), "b": F(b),
                             "opacity": F(opacity), "roughness": F(roughness),
                             "metalness": F(metalness), "name": S(name)})
    if isinstance(geo, tuple):
        wire(geo[0], geo[1], n, "geometry")
    else:
        wire(geo, "geometry", n, "geometry")
    return (n, "geometry")

def scale_xyz(geo, sx, sy, sz, center, wire_sx=None, wire_sy=None):
    n = add("transform.scale_xyz", {"sx": F(sx), "sy": F(sy), "sz": F(sz), "center": V3(center)})
    if isinstance(geo, tuple):
        wire(geo[0], geo[1], n, "geometry")
    else:
        wire(geo, "geometry", n, "geometry")
    if wire_sx: wire(wire_sx[0], "result", n, "sx")
    if wire_sy: wire(wire_sy[0], "result", n, "sy")
    return n

def ellipse_disc(bucket, rx, ry_ratio, zbase, height, seg=48):
    cyl = add("solid.cylinder", {"radius": F(rx), "height": F(height), "segments": I(seg),
                                 "base": V3((0, 0, zbase))})
    return emit(bucket, scale_xyz(cyl, 1.0, ry_ratio, 1.0, (0, 0, zbase)))

def merge_tree(geos):
    """geos are (node, pin) tuples; returns a (node, pin) tuple."""
    level = [(g, p) if isinstance(g, tuple) else (g, "geometry") for g, p in
             ((x[0], x[1]) if isinstance(x, tuple) else (x, "geometry") for x in geos)]
    while len(level) > 1:
        nxt = []
        for i in range(0, len(level) - 1, 2):
            m = add("transform.merge")
            wire(level[i][0], level[i][1], m, "a")
            wire(level[i + 1][0], level[i + 1][1], m, "b")
            nxt.append((m, "geometry"))
        if len(level) % 2:
            nxt.append(level[-1])
        level = nxt
    return level[0]

def ring_curve(pts):
    return add("curve.nurbs_points", {"points_json": pts_json(pts),
                                      "closed": B(True), "samples": I(56)})

def collect(ring_ids):
    """list.collect_curves c0..cN from a fresh set of ring curve ids."""
    n = add("list.collect_curves", {})
    for i, rid in enumerate(ring_ids):
        wire(rid, "curve", n, f"c{i}")
    return n

def ellipse_pts(rx, ry, zfn, n=28, cx=0.0):
    pts = []
    for i in range(n):
        th = 2 * math.pi * i / n
        ct, st = math.cos(th), math.sin(th)
        pts.append((cx + rx * ct, ry * st, zfn(ct, th)))
    return pts

# ============================================================ kinetic input ==
kinetic = add("input.float_slider", {"value": F(0.35), "min": F(0.0), "max": F(1.0)},
              label="kinetic_t", nid="kinetic_t")

def lerp(a, b):
    n = add("math.lerp", {"a": F(a), "b": F(b)})
    wire(kinetic, "value", n, "t")
    return n

louver_angle = lerp(12.0, 82.0)     # 12deg closed noon -> 82deg open night
oculus_sx = lerp(1.0, 0.32)         # oculus disc retracts toward hub
oculus_sy = lerp(1.0, 0.32)

# ================================================================ plaza =====
ellipse_disc("Plaza", 112, 0.80, 0.0, 1.2, seg=56)                    # elliptical plinth top z1.2
box("Plaza", 34, 15, 1.2, (124, 0, 0.6))                              # east entry slab
box("Plaza", 34, 15, 1.2, (-124, 0, 0.6))                             # west entry slab
box("Plaza", 15, 30, 1.2, (0, 98, 0.6))                               # north entry slab
box("Plaza", 15, 30, 1.2, (0, -98, 0.6))                              # south entry slab
ellipse_disc("Bowl", 90, 0.82, 1.2, 1.8)                              # facade base plinth (inside hex veil)

# ====================================================== hollow bowl + pitch ==
# OPEN hollow bowl: concentric elliptical rings lofted by panel.shell.
# Profile alternates tread (same z, shrinking r) / riser (same r, dropping z)
# => stepped grandstand seating, hollow in the middle (never solid discs,
# which swallow the pitch). Outer ring rx90 stays inside the hex veil
# (rx~91.6+) and diagrid (rx94+): nothing pokes through the facade.
BOWL_PROFILE = [(90, 19.0), (85.5, 19.0), (85.5, 17.1), (81, 17.1), (81, 15.2),
                (76.5, 15.2), (76.5, 13.3), (72, 13.3), (72, 11.4), (68, 11.4),
                (68, 9.5), (68, 8.2)]
bowl_rings = [ring_curve(ellipse_pts(rx, rx * 0.82, lambda ct, th, z=z: z))
              for rx, z in BOWL_PROFILE]
bowl_shell = add("panel.shell", {"thickness": F(0.5), "u_divs": I(48), "v_divs": I(24), "degree_v": I(3)})
wire(collect(bowl_rings), "curves", bowl_shell, "curves")
emit("Bowl", bowl_shell)
ellipse_disc("Bowl", 68, 0.82, 1.2, 7.0)                              # inner floor disc, top z8.2 (only under pitch)

# Concourse podium skirt: solid elliptical hollow wall (panel.shell loft of
# 4 level rings) from z0 to z9.5 around the bowl perimeter (rx90.8, just
# inside the hex veil rx91.6+, outside the bowl plinth rx90). It seals the
# lower facade, so no sightline through the louver/diagrid gaps below z9.5
# can ever reach the pitch -- zero green turf visible from outside.
podium_rings = [ring_curve(ellipse_pts(90.8, 90.8 * 0.82,
                                       lambda ct, th, z=pz: z))
                for pz in (0.0, 3.17, 6.33, 9.5)]
podium_shell = add("panel.shell", {"thickness": F(0.6), "u_divs": I(48),
                                   "v_divs": I(6), "degree_v": I(3)})
wire(collect(podium_rings), "curves", podium_shell, "curves")
emit("Podium", podium_shell)

# Pitch shrunk 105x68 -> 96x62 and recessed 0.6m below the z9.5 collar top
# (top z8.9, centre z8.55; an absolute z0.6 slab would be buried under the
# z1.2 plaza disc and z8.2 floor disc). Corners (+-48, +-31) sit well inside
# the rx68 x ry55.8 inner collar ellipse and behind the podium skirt.
box("Pitch", 96, 62, 0.7, (0, 0, 8.55))                               # top z8.9
# crisp white lines (bucket PitchLines)
box("PitchLines", 92, 0.5, 0.14, (0, 28, 8.96))
box("PitchLines", 92, 0.5, 0.14, (0, -28, 8.96))
box("PitchLines", 0.5, 56, 0.14, (46, 0, 8.96))
box("PitchLines", 0.5, 56, 0.14, (-46, 0, 8.96))
box("PitchLines", 0.5, 56, 0.14, (0, 0, 8.96))                        # halfway line
tor = add("solid.torus", {"major_radius": F(9.15), "minor_radius": F(0.24),
                          "u_segments": I(36), "v_segments": I(8), "center": V3((0, 0, 8.92))})
emit("PitchLines", tor)                                               # centre circle

# ============================================================ facade rings ===
# drum fraction levels; top edge slopes 50.5m west -> 39.5m east to meet roof
FRACS = [0.0, 0.25, 0.5, 0.75, 1.0]
DIAG_RX = [94, 95, 96, 97.5, 99]
DIAG_RY = [77.5, 78.5, 79.5, 80.5, 81.5]

def drum_collect(rx_off, ry_off, z0, top_c, top_amp):
    rings = []
    for rx, ry, fr in zip(DIAG_RX, DIAG_RY, FRACS):
        def zfn(ct, th, fr=fr, z0=z0, tc=top_c, ta=top_amp):
            top = tc - ta * ct
            return z0 + (top - z0) * fr
        rings.append(ring_curve(ellipse_pts(rx + rx_off, ry + ry_off, zfn, cx=-2.0 * fr)))
    return collect(rings)

# steel diagrid drum ---------------------------------------------------------
diag = add("panel.diagrid", {"u_divs": I(28), "v_divs": I(8), "strut_w": F(0.45),
                             "strut_d": F(0.65), "inset_glass": B(False)})
wire(drum_collect(0.0, 0.0, 2.0, 45.0, 5.5), "curves", diag, "curves")
emit("Diagrid", diag, "frames")

# champagne hex veil (inside diagrid) ---------------------------------------
hexn = add("panel.hex_grid", {"u_divs": I(24), "v_divs": I(6), "frame_w": F(0.32),
                              "frame_d": F(0.45), "inset_glass": B(False)})
wire(drum_collect(-2.4, -2.0, 3.0, 43.8, 5.5), "curves", hexn, "curves")
emit("HexVeil", hexn, "frames")

# KINETIC palm-bole louvers (outside diagrid), angle driven by kinetic_t ----
louv = add("panel.louvers", {"u_divs": I(32), "v_divs": I(8), "blade_d": F(3.2),
                             "blade_t": F(0.24), "along_u": B(True)})
wire(drum_collect(2.4, 2.0, 5.0, 42.5, 5.5), "curves", louv, "curves")
wire(louver_angle, "result", louv, "open_angle_deg")
emit("Louvers", louv)

# ================================================================ ghutra roof
ROOF_RINGS = [(54, 44, 41.5, 2.5), (70, 57, 43.0, 3.8), (86, 70, 44.5, 5.0), (102, 83, 46.0, 6.0)]
roof_rings = []
for rx, ry, zc, amp in ROOF_RINGS:
    roof_rings.append(ring_curve(ellipse_pts(rx, ry, lambda ct, th, zc=zc, amp=amp: zc - amp * ct)))
shell = add("panel.shell", {"thickness": F(0.6), "u_divs": I(48), "v_divs": I(10), "degree_v": I(3)})
wire(collect(roof_rings), "curves", shell, "curves")
emit("Roof", shell)

def roof_z_at(rx, ct):
    for (r0, _, z0, a0), (r1, _, z1, a1) in zip(ROOF_RINGS, ROOF_RINGS[1:]):
        if r0 <= rx <= r1:
            t = (rx - r0) / (r1 - r0)
            return (z0 + (z1 - z0) * t) - (a0 + (a1 - a0) * t) * ct
    return 46.0 - 6.0 * ct

# canopy is cantilevered from the drum (spec): no free columns — at rx98 they
# pierced the diagrid/louver layers (rx94-99 through the height).

# Inner concourse drum -------------------------------------------------------
# Dark charcoal OPAQUE elliptical drum (panel.shell loft of 4 rings at
# rx=90.2, ry=90.2*0.82) just inside the hex veil/diagrid (rx94+) and just
# outside the bowl outer ring (rx90). It runs from z=9.0 (overlapping the
# z9.5 podium skirt top) up to the sloped roof-ring soffit height at rx90.2:
# roof_z_at(90.2, ct) - 0.3 (the 0.6-thick roof shell is centred on its
# surface, so its soffit sits 0.3 below the centreline). This seals every
# side sightline through the louver/diagrid/hex gaps -- including the
# elevated aerial sightline above the podium -- so no green pitch can EVER
# show through the side facade louvers (the pitch stays visible only from
# above, through the oculus/roof opening). Portion visible through
# louver gaps reads as dark shadowed concourse, emitted to InnerDrum and
# registered in COLORS/PBR below with dark charcoal (54,56,62), opacity 1.0.
inner_drum_rings = []
for _fr in (0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0):
    def _inner_drum_z(ct, th, fr=_fr):
        soffit = roof_z_at(90.2, ct) - 0.3
        return 9.0 + (soffit - 9.0) * fr
    inner_drum_rings.append(ring_curve(ellipse_pts(90.2, 90.2 * 0.82, _inner_drum_z)))
inner_drum_shell = add("panel.shell", {"thickness": F(0.6), "u_divs": I(48),
                                       "v_divs": I(6), "degree_v": I(3)})
wire(collect(inner_drum_rings), "curves", inner_drum_shell, "curves")
emit("InnerDrum", inner_drum_shell)

# ============================================ kinetic retractable oculus ====
OC_Z = 42.4
disc = add("solid.cylinder", {"radius": F(54), "height": F(0.55), "segments": I(48),
                              "base": V3((0, 0, OC_Z))})
disc_e = scale_xyz(disc, 1.0, 44.0 / 54.0, 1.0, (0, 0, OC_Z))
oc_parts = [disc_e]
hub = add("solid.cylinder", {"radius": F(7), "height": F(1.0), "segments": I(24),
                             "base": V3((0, 0, OC_Z + 0.2))})
oc_parts.append(scale_xyz(hub, 1.0, 0.82, 1.0, (0, 0, OC_Z + 0.2)))
for i in range(8):                                                    # radial iris spokes
    th = 2 * math.pi * i / 8 + 0.2
    rim = (53 * math.cos(th), 43.5 * math.sin(th), OC_Z + 0.85)
    sp = add("solid.beam", {"start": V3((0, 0, OC_Z + 0.85)), "end": V3(rim),
                            "width": F(0.55), "depth": F(0.55),
                            "end_width": F(0.3), "end_depth": F(0.3)})
    oc_parts.append(sp)
# merge parts -> tilt to roof slope (east lower) -> kinetic scale_xyz retract
oc = oc_parts[0]
for g in oc_parts[1:]:
    m = add("transform.merge"); wire(oc, "geometry", m, "a"); wire(g, "geometry", m, "b"); oc = m
tilt = add("transform.rotate_axis", {"origin": V3((0, 0, OC_Z + 0.3)), "axis": V3((0, 1, 0)),
                                     "angle_deg": F(2.7)})
wire(oc, "geometry", tilt, "geometry")
oc_scaled = scale_xyz(tilt, 1.0, 1.0, 1.0, (0, 0, OC_Z + 0.3),
                      wire_sx=(oculus_sx,), wire_sy=(oculus_sy,))
emit("Oculus", oc_scaled)
# static oculus rim ring framing the opening
rim_t = add("solid.torus", {"major_radius": F(54), "minor_radius": F(0.7),
                            "u_segments": I(48), "v_segments": I(8), "center": V3((0, 0, OC_Z + 0.9))})
rim_s = scale_xyz(rim_t, 1.0, 44.0 / 54.0, 1.0, (0, 0, OC_Z + 0.9))
rim_tilt = add("transform.rotate_axis", {"origin": V3((0, 0, OC_Z + 0.3)), "axis": V3((0, 1, 0)),
                                         "angle_deg": F(2.7)})
wire(rim_s, "geometry", rim_tilt, "geometry")
emit("Steel", rim_tilt)

# ============================================================ viewport out ===
# R3: viewport RGB mirrors the material.pbr RGB below; the pitch is pushed
# to a saturated emerald so it reads through the 0.48-opacity oculus roof
# when kinetic_t=0 (closed) in the renderer's translucent second pass.
COLORS = {"Plaza": (212, 204, 188), "Bowl": (182, 180, 174),
          "Podium": (188, 184, 176), "InnerDrum": (54, 56, 62),
          "Pitch": (36, 165, 82),
          "PitchLines": (245, 245, 240), "Diagrid": (220, 225, 232),
          "Louvers": (216, 186, 132), "HexVeil": (216, 186, 132),
          "Roof": (242, 244, 248), "Oculus": (120, 188, 228), "Steel": (220, 225, 232)}
# bucket -> (r, g, b, opacity, roughness, metalness, material name) for material.pbr
PBR = {
    # translucent sky-blue kinetic oculus roof (opacity=0.48)
    "Oculus": (120, 188, 228, 0.48, 0.08, 0.12, "KineticOculusRoof"),
    # anodized champagne palm-bole louvers + exterior hexagonal veil
    "Louvers": (216, 186, 132, 1.0, 0.28, 0.58, "ChampagneLouvers"),
    "HexVeil": (216, 186, 132, 1.0, 0.28, 0.58, "ChampagneHexVeil"),
    # dark charcoal opaque inner concourse drum behind the facade layers
    "InnerDrum": (54, 56, 62, 1.0, 0.85, 0.05, "DarkCharcoalInnerDrum"),
    # structural steel diagrid + oculus rim ring
    "Diagrid": (220, 225, 232, 1.0, 0.24, 0.72, "SteelDiagrid"),
    "Steel": (220, 225, 232, 1.0, 0.24, 0.72, "SteelDiagridRim"),
}
for name, geos in BUCKETS.items():
    if not geos:
        continue
    g = merge_tree(geos)
    if name in PBR:
        g = pbr_wrap(g, *PBR[name])
    r, gg, b = COLORS[name]
    vp = add("output.viewport", {"name": S(name), "layer": S("HazzaKinetic"),
                                 "r": I(r), "g": I(gg), "b": I(b)})
    wire(g[0], g[1], vp, "geometry")

# ================================================================ run engine =
doc = {"version": "1.0", "name": "hazza-bin-zayed-kinetic-r3",
       "description": ("Hazza Bin Zayed Stadium R3 kinetic: kinetic_t slider drives "
                       "panel.louvers open_angle lerp(12,82) and retractable oculus "
                       "scale_xyz lerp(1,0.32); material.pbr wires translucent "
                       "sky-blue oculus (120,188,228 op0.48 rough0.08 metal0.12), "
                       "anodized champagne louvers/hex veil (216,186,132 op1.0 "
                       "rough0.28 metal0.58) and steel diagrid (220,225,232 op1.0 "
                       "rough0.24 metal0.72); panel.diagrid drum, hex veil, "
                       "ghutra panel.shell roof 52W->40E, stepped bowl + emerald pitch"),
       "nodes": nodes, "wires": wires}
OUT_DIR.mkdir(parents=True, exist_ok=True)
bp = OUT_DIR / "hazza.blueprint.json"
bp.write_text(json.dumps(doc), encoding="utf-8")
print(f"blueprint: {bp} nodes={len(nodes)} wires={len(wires)} parts={ {k: len(v) for k, v in BUCKETS.items()} }", flush=True)

def run(args, label):
    t = time.time()
    p = subprocess.run([str(EXE)] + args, capture_output=True, text=True)
    print(f"--- {label} rc={p.returncode} {time.time()-t:.1f}s", flush=True)
    print((p.stdout or "")[:2000], flush=True)
    if p.returncode != 0:
        print((p.stderr or "")[:3000], flush=True)
        raise SystemExit(f"{label} failed rc={p.returncode}")
    return p.stdout or ""

obj = OUT_DIR / "hazza.obj"; step = OUT_DIR / "hazza.step"; png = OUT_DIR / "hazza_render.png"
r3_closed = OUT_DIR / "hazza_r3_closed.png"; r3_open = OUT_DIR / "hazza_r3_open.png"
r3_hero = OUT_DIR / "hazza_r3_hero.png"; gif = OUT_DIR / "hazza_r3_kinetic.gif"
kf_dir = OUT_DIR / "keyframes_r3"
# Canonical static export (kinetic_t=0.45, as in R2) — OBJ/MTL round-trips the
# PBR fields (Kd + d/Pr/Pm), so renders below read opacity/metalness from MTL.
run(["eval", str(bp), "--param", "kinetic_t=0.45", "--out-obj", str(obj), "--out-step", str(step), "--json"], "eval")
run(["render", str(obj), "--out", str(png), "--width", "1400", "--height", "1050",
     "--views", "4view", "--bg", "dark", "--json"], "render")
# R3 keyframe renders. The CLI takes --views (not --view) and render has no
# --param, so each kinetic state is eval'd to its own OBJ first, then rendered:
# spec `persp` -> perspective, `quad` -> 4view, --bg light --mode shaded.
for label, t, views, out_png in [
        ("closed", "0.0", "perspective", r3_closed),
        ("open", "1.0", "perspective", r3_open),
        ("hero", "0.55", "4view", r3_hero)]:
    o = OUT_DIR / f"hazza_r3_{label}.obj"
    run(["eval", str(bp), "--param", f"kinetic_t={t}", "--out-obj", str(o), "--json"],
        f"eval r3 {label}")
    run(["render", str(o), "--out", str(out_png), "--width", "1280", "--height", "960",
         "--views", views, "--bg", "light", "--mode", "shaded", "--json"],
        f"render r3 {label}")
# Fresh looping GIF89a: spec `--orbit 36` is a 36-degree total sweep, i.e.
# -18..18 (animate ping-pong eases azimuth  start->end->start with the param).
run(["animate", str(bp), "--param", "kinetic_t=0.0..1.0", "--orbit", "-18..18",
     "--frames", "20", "--fps", "10", "--ping-pong", "--width", "720", "--height", "540",
     "--views", "perspective", "--bg", "light", "--save-keyframes", str(kf_dir),
     "--out", str(gif), "--json"], "animate r3")

kf = sorted(kf_dir.glob("*.png")) if kf_dir.exists() else []
r3_objs = [OUT_DIR / f"hazza_r3_{s}.obj" for s in ("closed", "open", "hero")]
r3_mtls = [OUT_DIR / f"hazza_r3_{s}.mtl" for s in ("closed", "open", "hero")]
all_files = [obj, OUT_DIR / "hazza.mtl", step, png, r3_closed, r3_open, r3_hero, gif] + r3_objs + r3_mtls
sizes = {f.name: f.stat().st_size for f in all_files if f.exists()}
print(f"keyframes={[f.name for f in kf]} sizes={sizes}", flush=True)
gif_bytes = gif.read_bytes() if gif.exists() else b""
gif_ok = gif_bytes[:6] == b"GIF89a" and b"NETSCAPE2.0" in gif_bytes  # after 768B global palette
png_ok = all(p.exists() and p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n" and p.stat().st_size > 10_000
             for p in (r3_closed, r3_open, r3_hero))
ok = (all(sizes.get(p.name, 0) > 0 for p in all_files) and gif_ok and png_ok
      and sizes.get("hazza_r3_kinetic.gif", 0) > 10_000 and len(kf) >= 3)
for f in all_files + kf:
    print(f"{'OK ' if f.exists() and f.stat().st_size > 0 else 'MISSING '}{f} {f.stat().st_size if f.exists() else 0}")
print(f"gif_ok={gif_ok} png_ok={png_ok}", flush=True)

report = f"""# Gap Report R3 — Hazza Bin Zayed Stadium: Translucent Kinetic Oculus + Champagne Veil

Build: `py examples/hazza-stadium/build_hazza.py` (exit {0 if ok else 1}, {time.time()-T0:.0f}s total).
Blueprint {len(nodes)} nodes / {len(wires)} wires; buckets { {k: len(v) for k, v in BUCKETS.items()} }.
PBR (material.pbr after bucket merge): {PBR}.
Artifacts: {sizes}; keyframes_r3 {[f.name for f in kf]}; gif_ok={gif_ok} png_ok={png_ok}.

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
- **`openrhino animate`** produced a real looping GIF ({sizes.get('hazza_r3_kinetic.gif',0)} bytes,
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
"""
(OUT_DIR / "gap_report_r3.md").write_text(report, encoding="utf-8")
print(f"wrote gap_report_r3.md; kinetic_ok={ok}")
if not ok:
    sys.exit(1)
print(f"DONE hazza kinetic in {time.time()-T0:.1f}s")

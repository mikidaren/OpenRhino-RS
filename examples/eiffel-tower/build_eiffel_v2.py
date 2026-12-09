"""Parametric architectural Eiffel Tower v2 (1:10, total height 32.4 m default).

Round 2 uses ONLY the upgraded nodes in target\\debug\\openrhino.exe:
curve.arc_plane (true semicircular arches on input.plane), curve.nurbs_points
+ solid.sweep_rect (smooth rectangular chords / arch bands / cornices /
flat-bar railings), solid.beam (crisp tapered girders, X-bracing, balusters,
corbels), solid.loft_sections (masonry piers, cupola dome), and
input.float_slider nodes tower_scale / spire_scale wired into
transform.scale, so `openrhino eval --param spire_scale=1.3` also works
natively on the generated blueprint.

Every triangle is produced by openrhino.exe `eval` from the generated
Blueprint JSON. This script never writes OBJ geometry itself.

Usage (from repo root):
  py.exe examples/eiffel-tower/build_eiffel_v2.py
  py.exe examples/eiffel-tower/build_eiffel_v2.py --height 40 --base-span 15 --out-prefix eiffel_v2_tall

--height     total height, finial-sphere centre (default 32.4)
--base-span  full span between opposing leg/pier centres (default 12.5)
--out-prefix output prefix inside examples/eiffel-tower/ (default eiffel_v2)
"""
import argparse
import json
import math
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "examples" / "eiffel-tower"
EXE = ROOT / "target" / "debug" / "openrhino.exe"

ap = argparse.ArgumentParser(description=__doc__)
ap.add_argument("--height", type=float, default=32.4)
ap.add_argument("--base-span", type=float, default=12.5)
ap.add_argument("--out-prefix", default="eiffel_v2")
A = ap.parse_args()

H = A.height
BH = A.base_span / 2.0
U = BH / 6.25            # horizontal scale vs round-1 datum
V = H / 32.4             # vertical scale vs round-1 datum

D1, D2, D3 = 5.75 * V, 11.50 * V, 27.60 * V
D1_TOP, D1_T = D1 + 0.40 * V, 0.50 * V
D2_TOP, D2_T = D2 + 0.40 * V, 0.45 * V
D1_BOT, D2_BOT = D1_TOP - D1_T, D2_TOP - D2_T
D1_HALF, D1_IN = 3.95 * U, 2.05 * U
D2_HALF, D2_IN = 2.95 * U, 1.45 * U
D3_HALF = 1.25 * U

W_CTRL = [(0.0, BH), (D1, 0.568 * BH), (D2, 0.376 * BH),
          (0.5 * (D2 + D3), 0.248 * BH), (D3, 0.144 * BH)]
A_CTRL = [(0.0, 0.62 * U), (D1, 0.42 * U), (D2, 0.30 * U), (D3, 0.16 * U)]

def interp(ctrl, z):
    if z <= ctrl[0][0]:
        return ctrl[0][1]
    if z >= ctrl[-1][0]:
        return ctrl[-1][1]
    for (z0, v0), (z1, v1) in zip(ctrl, ctrl[1:]):
        if z0 <= z <= z1:
            t = (z - z0) / (z1 - z0)
            return v0 + (v1 - v0) * (0.5 - 0.5 * math.cos(math.pi * t))
    return ctrl[-1][1]

def w_at(z):
    return interp(W_CTRL, z)

def a_at(z):
    return interp(A_CTRL, z)

def taper(z):
    return max(0.55, 1.0 - 0.45 * (z / D3))

# ---------------- blueprint helpers ----------------
nodes, wires = [], []
BUCKETS = {k: [] for k in ["Foundations", "LowerLegs", "GrandArches",
                           "Deck1", "Deck2", "UpperShaft", "SummitAndSpire"]}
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

def F(v):
    return {"kind": "Float", "value": float(v)}

def I(v):
    return {"kind": "Int", "value": int(v)}

def S(v):
    return {"kind": "String", "value": v}

def B(v):
    return {"kind": "Bool", "value": bool(v)}

def V3(p):
    return {"kind": "Vec3", "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}

def pts_json(pts):
    return S(json.dumps([[round(float(c), 4) for c in p] for p in pts]))

def emit(bucket, geo):
    BUCKETS[bucket].append(geo)
    return geo

def beam(bucket, p, q, w, d, ew=0.0, ed=0.0):
    n = add("solid.beam", {"start": V3(p), "end": V3(q), "width": F(w), "depth": F(d),
                           "end_width": F(ew), "end_depth": F(ed)})
    return emit(bucket, n)

def box(bucket, wd, dp, ht, c):
    n = add("solid.box", {"width": F(wd), "depth": F(dp), "height": F(ht), "center": V3(c)})
    return emit(bucket, n)

def sweep(bucket, curve_id, width, depth, up):
    n = add("solid.sweep_rect", {"width": F(width), "depth": F(depth), "up": V3(up)})
    wire(curve_id, "curve", n, "curve")
    return emit(bucket, n)

def nurbs_sweep(bucket, pts, width, depth, up, samples=20):
    c = add("curve.nurbs_points", {"points_json": pts_json(pts), "closed": B(False),
                                   "samples": I(samples)})
    return sweep(bucket, c, width, depth, up)

def rect_curve_pts(half, spacing=None):
    step = spacing or 1.1 * U
    corners = [(-half, -half), (half, -half), (half, half), (-half, half)]
    pts = []
    for i in range(4):
        (x0, y0), (x1, y1) = corners[i], corners[(i + 1) % 4]
        n = max(1, math.ceil(math.hypot(x1 - x0, y1 - y0) / step))
        for k in range(n):
            t = k / n
            pts.append((x0 + (x1 - x0) * t, y0 + (y1 - y0) * t))
    return pts

def perimeter_sweep(bucket, z, half, width, depth):
    pts = [(x, y, z) for (x, y) in rect_curve_pts(half)]
    c = add("curve.polyline", {"points_json": pts_json(pts), "closed": B(True)})
    return sweep(bucket, c, width, depth, (0, 0, 1))

def cylinder(bucket, r, base_z, h, seg=16):
    n = add("solid.cylinder", {"radius": F(r), "height": F(h), "segments": I(seg),
                               "base": V3((0, 0, base_z))})
    return emit(bucket, n)

def torus(bucket, major, minor, z, u=24, v=10):
    n = add("solid.torus", {"major_radius": F(major), "minor_radius": F(minor),
                            "u_segments": I(u), "v_segments": I(v), "center": V3((0, 0, z))})
    return emit(bucket, n)

FACADES = ["south", "north", "east", "west"]
CORNERS = [(1, 1), (1, -1), (-1, 1), (-1, -1)]
LEG_FACE_CORNERS = [(1, 1), (1, -1), (-1, -1), (-1, 1)]

def facade_pt(facade, s, face_abs, z):
    return {"south": (s, -face_abs, z), "north": (s, face_abs, z),
            "east": (face_abs, s, z), "west": (-face_abs, s, z)}[facade]

def leg_pt(sx, sy, ox, oy, z):
    return (sx * w_at(z) + ox * a_at(z), sy * w_at(z) + oy * a_at(z), z)

def profile_pts(z0, z1, n=7):
    return [z0 + (z1 - z0) * i / (n - 1) for i in range(n)]

# ============ 1) Foundations: sloped lofted piers + ground step ============
PIER_TOP_Z = 1.35 * V
for (sx, sy) in CORNERS:
    cx, cy = sx * BH, sy * BH
    rb = add("curve.rectangle", {"center": V3((cx, cy, 0.0)),
                                 "width": F(3.30 * U), "depth": F(3.30 * U)})
    rt = add("curve.rectangle", {"center": V3((cx, cy, PIER_TOP_Z)),
                                 "width": F(2.10 * U), "depth": F(2.10 * U)})
    lf = add("solid.loft_sections", {"cap": B(True)})
    wire(rb, "curve", lf, "a")
    wire(rt, "curve", lf, "b")
    emit("Foundations", lf)
    box("Foundations", 3.80 * U, 3.80 * U, 0.18 * V, (cx, cy, 0.09 * V))

# ============ 2) Lower legs: 16 smooth swept chords + lattice ==============
# Spine ends bury inside pier / deck slabs (sweep end caps can dip ~0.1 m
# past the spine end along the tilted frame, so runs never end in free air).
RUNS = [(0.45 * V, D1_BOT + 0.18 * V, 0.36 * U, 0.38 * U),
        (D1_BOT + 0.20 * V, D2_BOT + 0.18 * V, 0.29 * U, 0.31 * U)]
for (sx, sy) in CORNERS:
    radial = (sx / math.sqrt(2), sy / math.sqrt(2), 0)
    for (ox, oy) in LEG_FACE_CORNERS:
        for (z0, z1, bw, bd) in RUNS:
            pts = [leg_pt(sx, sy, ox, oy, z) for z in profile_pts(z0, z1)]
            nurbs_sweep("LowerLegs", pts, bw, bd, radial, samples=20)

ZONES = [("A", [PIER_TOP_Z + i * (D1 - 0.12 * V - PIER_TOP_Z) / 4 for i in range(5)]),
         ("B", [D1 + 0.45 * V + i * (D2 - 0.12 * V - D1 - 0.45 * V) / 3 for i in range(4)])]
for (sx, sy) in CORNERS:
    for (_zone, levels) in ZONES:
        for li, z in enumerate(levels):
            ring = [leg_pt(sx, sy, ox, oy, z) for (ox, oy) in LEG_FACE_CORNERS]
            tf = taper(z)
            for i in range(4):
                beam("LowerLegs", ring[i], ring[(i + 1) % 4],
                     0.10 * U * tf, 0.17 * U * tf)
            if li == 0:
                continue
            z0 = levels[li - 1]
            for i in range(4):
                (ox0, oy0) = LEG_FACE_CORNERS[i]
                (ox1, oy1) = LEG_FACE_CORNERS[(i + 1) % 4]
                beam("LowerLegs", leg_pt(sx, sy, ox0, oy0, z0), leg_pt(sx, sy, ox1, oy1, z),
                     0.09 * U * tf, 0.15 * U * tf)
                beam("LowerLegs", leg_pt(sx, sy, ox1, oy1, z0), leg_pt(sx, sy, ox0, oy1, z),
                     0.09 * U * tf, 0.15 * U * tf)

def facade_bays(levels, bucket, wdt, dep):
    for li in range(1, len(levels)):
        z0, z1 = levels[li - 1], levels[li]
        tf = taper(z1)
        for fc in FACADES:
            w0, w1 = w_at(z0), w_at(z1)
            beam(bucket, facade_pt(fc, -w1, w1, z1), facade_pt(fc, w1, w1, z1),
                 wdt * U * tf, dep * U * tf)
            beam(bucket, facade_pt(fc, -w0, w0, z0), facade_pt(fc, w1, w1, z1),
                 wdt * 0.85 * U * tf, dep * 0.85 * U * tf)
            beam(bucket, facade_pt(fc, w0, w0, z0), facade_pt(fc, -w1, w1, z1),
                 wdt * 0.85 * U * tf, dep * 0.85 * U * tf)

facade_bays(ZONES[1][1], "LowerLegs", 0.13, 0.19)
facade_bays(ZONES[0][1][3:], "LowerLegs", 0.13, 0.19)  # top bay only: arch opening stays clear

# ============ 3) Grand semicircular arches (arc_plane + sweep_rect) =========
SPRING_Z = 0.55 * V
BAND_W, BAND_D = 0.50 * U, 0.85 * U
R_OUT = min(5.15 * U, D1_BOT - SPRING_Z - BAND_W / 2 - 0.08 * V)
R_IN = R_OUT - 1.10 * U
Y_FACE = BH - 0.55 * U
print(f"arch: spring_z={SPRING_Z:.3f} R_out={R_OUT:.3f} R_in={R_IN:.3f} "
      f"apex_top={SPRING_Z + R_OUT + BAND_W/2:.3f} (deck1 underside {D1_BOT:.3f}) "
      f"foot_outer={R_OUT + BAND_W/2:.3f} pier_inner@spring~{BH - (1.65 - 0.60*SPRING_Z/PIER_TOP_Z)*U:.3f} "
      f"y_face={Y_FACE:.3f}")

def arch_sweep(facade, radius, band_w, band_d, plane_off):
    # Plane::from_origin_normal basis: normal (0,1,0) -> 0deg = +Z (top),
    # 90deg = +X; normal (1,0,0) -> 180deg = +Z (top), 90deg = +Y.
    if facade in ("south", "north"):
        origin = (0, plane_off, SPRING_Z)
        normal = (0, 1, 0)
        start, end = 90.0, -90.0
    else:
        origin = (plane_off, 0, SPRING_Z)
        normal = (1, 0, 0)
        start, end = 90.0, 270.0
    pl = add("input.plane", {"origin": V3(origin), "normal": V3(normal)})
    arc = add("curve.arc_plane", {"radius": F(radius), "start_deg": F(start),
                                  "end_deg": F(end), "segments": I(24)})
    wire(pl, "plane", arc, "plane")
    # up = facade normal: sweep depth lies across the facade, width is radial
    return sweep("GrandArches", arc, band_w, band_d, normal)

def arch_pt(facade, r, phi_deg, plane_off):
    phi = math.radians(phi_deg)
    return facade_pt(facade, r * math.sin(phi), plane_off, SPRING_Z + r * math.cos(phi))

for fc in FACADES:
    sgn = -1 if fc in ("south", "west") else 1
    arch_sweep(fc, R_OUT, BAND_W, BAND_D, sgn * Y_FACE)
    arch_sweep(fc, R_IN, 0.42 * U, 0.70 * U, sgn * Y_FACE)
    arch_sweep(fc, R_OUT, 0.34 * U, 0.30 * U, sgn * (Y_FACE - 0.95 * U))
    # NOTE: arch_pt() goes through facade_pt(), which already negates the
    # face offset for south/west -- always pass POSITIVE face magnitudes
    # here. The signed plane_off is only for arch_sweep() origins above.
    for phi in range(-75, 76, 15):  # radial web struts between the rings
        beam("GrandArches", arch_pt(fc, R_IN, phi, Y_FACE),
             arch_pt(fc, R_OUT, phi, Y_FACE), 0.16 * U, 0.18 * U)
    for phi in (-80, 0, 80):  # depth-pair connectors
        beam("GrandArches", arch_pt(fc, R_OUT, phi, Y_FACE),
             arch_pt(fc, R_OUT, phi, Y_FACE - 0.95 * U), 0.15 * U, 0.15 * U)
    # spandrel lace: extrados -> deck1 edge underside. Angles capped at 60deg
    # and tops pulled to 0.80*tangential so every strut stays inside the
    # deck1 silhouette (|tangential| <= D1_HALF - 0.35U at the deck edge) --
    # no protruding vertical posts outside the inclined legs.
    for phi in (0, 18, 34, 48, 60):
        for s in ((phi,) if phi == 0 else (phi, -phi)):
            p = arch_pt(fc, R_OUT + 0.20 * U, s, Y_FACE)
            tang = p[0] if fc in ("south", "north") else p[1]
            q = facade_pt(fc, tang * 0.80, D1_HALF + 0.10 * U, D1_BOT + 0.12 * V)
            beam("GrandArches", p, q, 0.10 * U, 0.15 * U)
    for s in (1, -1):  # springers: arch feet tied into pier + leg inner chord
        foot_in = arch_pt(fc, R_IN, 90 * s, Y_FACE)
        pier_pt = facade_pt(fc, s * (BH - 0.95 * U), BH - 0.40 * U, 0.45 * V)
        beam("GrandArches", foot_in, pier_pt, 0.30 * U, 0.36 * U, 0.22 * U, 0.28 * U)
        foot_out = arch_pt(fc, R_OUT, 90 * s, Y_FACE)
        z_leg = 1.70 * V
        leg_c = facade_pt(fc, s * (w_at(z_leg) - a_at(z_leg)), w_at(z_leg) - a_at(z_leg), z_leg)
        p_in = facade_pt(fc, s * (R_OUT - 0.10 * U), Y_FACE - 0.30 * U, SPRING_Z + 0.05 * V)
        beam("GrandArches", p_in, leg_c, 0.34 * U, 0.42 * U, 0.26 * U, 0.32 * U)
        beam("GrandArches", foot_out, p_in, 0.30 * U, 0.36 * U)

# ============ 4) Decks 1 & 2: courtyard slab, cornices, pilasters, rails ===
def deck_corbels(bucket, slab_bottom, half_out, z_from, sec_w, sec_d):
    for (sx, sy) in CORNERS:
        p = (sx * (w_at(z_from) + a_at(z_from)), sy * (w_at(z_from) + a_at(z_from)), z_from)
        beam(bucket, p, (sx * (half_out - 0.15 * U), sy * (half_out - 0.15 * U),
                         slab_bottom + 0.10 * V), sec_w, sec_d, sec_w * 0.7, sec_d * 0.7)
    for fc in FACADES:
        p = facade_pt(fc, 0.0, w_at(z_from), z_from)
        q = facade_pt(fc, 0.0, half_out - 0.10 * U, slab_bottom + 0.08 * V)
        beam(bucket, p, q, sec_w, sec_d, sec_w * 0.7, sec_d * 0.7)

def railing(bucket, z_top, half, spacing):
    perimeter_sweep(bucket, z_top + 0.92 * V, half, 0.10 * U, 0.08 * V)
    perimeter_sweep(bucket, z_top + 0.50 * V, half, 0.08 * U, 0.06 * V)
    for (x, y) in rect_curve_pts(half, spacing=spacing):
        beam(bucket, (x, y, z_top), (x, y, z_top + 0.92 * V), 0.055 * U, 0.055 * U)

def deck(bucket, slab_top, slab_t, half_out, half_in, bal_spacing):
    d = half_out - half_in
    cy = half_in + d / 2
    zc = slab_top - slab_t / 2
    box(bucket, 2 * half_out, d, slab_t, (0, -cy, zc))
    box(bucket, 2 * half_out, d, slab_t, (0, cy, zc))
    box(bucket, d, 2 * half_in, slab_t, (-cy, 0, zc))
    box(bucket, d, 2 * half_in, slab_t, (cy, 0, zc))
    perimeter_sweep(bucket, slab_top - 0.10 * V, half_out + 0.17 * U, 0.36 * U, 0.20 * V)
    perimeter_sweep(bucket, slab_top - slab_t + 0.02 * V, half_out + 0.10 * U, 0.24 * U, 0.16 * V)
    n = max(2, round(2 * half_out / (0.95 * U)))
    ss = [-half_out + 2 * half_out * i / n for i in range(1, n)]
    zb, zt = slab_top - slab_t - 0.04 * V, slab_top + 0.04 * V
    for fc in FACADES:
        for s in ss:
            p = facade_pt(fc, s, half_out + 0.04 * U, zb)
            q = facade_pt(fc, s, half_out + 0.04 * U, zt)
            if fc in ("south", "north"):  # vertical beam: width=Y protrusion, depth=X breadth
                beam(bucket, p, q, 0.10 * U, 0.20 * U)
            else:
                beam(bucket, p, q, 0.20 * U, 0.10 * U)
    for (sx, sy) in CORNERS:
        beam(bucket, (sx * (half_out + 0.04 * U), sy * (half_out + 0.04 * U), zb),
             (sx * (half_out + 0.04 * U), sy * (half_out + 0.04 * U), zt), 0.14 * U, 0.14 * U)
    railing(bucket, slab_top, half_out - 0.14 * U, bal_spacing)

deck("Deck1", D1_TOP, D1_T, D1_HALF, D1_IN, 0.55 * U)
deck_corbels("Deck1", D1_BOT, D1_HALF, D1 - 1.70 * V, 0.16 * U, 0.22 * U)
deck("Deck2", D2_TOP, D2_T, D2_HALF, D2_IN, 0.55 * U)
deck_corbels("Deck2", D2_BOT, D2_HALF, D2 - 1.30 * V, 0.14 * U, 0.20 * U)

# ============ 5) Upper shaft: curved chords + 12-bay X lattice =============
SHAFT_RUNS = [(D2_BOT + 0.20 * V, 0.5 * (D2 + D3), 0.26 * U, 0.28 * U),
              (0.5 * (D2 + D3) - 0.10 * V, D3 - 0.02 * V, 0.21 * U, 0.23 * U)]
for (sx, sy) in CORNERS:
    radial = (sx / math.sqrt(2), sy / math.sqrt(2), 0)
    for (z0, z1, bw, bd) in SHAFT_RUNS:
        pts = [(sx * w_at(z), sy * w_at(z), z) for z in profile_pts(z0, z1)]
        nurbs_sweep("UpperShaft", pts, bw, bd, radial, samples=20)
for fc in FACADES:
    sgn = -1 if fc in ("south", "west") else 1
    nvec = (0, sgn, 0) if fc in ("south", "north") else (sgn, 0, 0)
    for (z0, z1, bw, bd) in SHAFT_RUNS:
        pts = [facade_pt(fc, 0.0, w_at(z) - 0.20 * U, z) for z in profile_pts(z0, z1)]
        nurbs_sweep("UpperShaft", pts, bw, bd, nvec, samples=20)

BAYS = 12
levels = [D2 + 0.45 * V + i * (D3 - 0.10 * V - D2 - 0.45 * V) / BAYS for i in range(BAYS + 1)]
for li, z in enumerate(levels):
    w = w_at(z)
    tf = taper(z)
    inset = w - 0.20 * U
    for fc in FACADES:
        beam("UpperShaft", facade_pt(fc, -w, w, z), facade_pt(fc, w, w, z),
             0.11 * U * tf, 0.16 * U * tf)
    secs = [(inset, 0), (0, inset), (-inset, 0), (0, -inset)]
    for (cx, cy) in [(w, w), (w, -w), (-w, -w), (-w, w)]:
        for (px, py) in secs:
            if (abs(px - cx) < 1e-9 and abs(py) < 1e-9) or (abs(py - cy) < 1e-9 and abs(px) < 1e-9):
                beam("UpperShaft", (cx, cy, z), (px, py, z), 0.08 * U * tf, 0.11 * U * tf)
    if li == 0:
        continue
    z0 = levels[li - 1]
    w0 = w_at(z0)
    for fc in FACADES:
        beam("UpperShaft", facade_pt(fc, -w0, w0, z0), facade_pt(fc, w, w, z),
             0.09 * U * tf, 0.13 * U * tf)
        beam("UpperShaft", facade_pt(fc, w0, w0, z0), facade_pt(fc, -w, w, z),
             0.09 * U * tf, 0.13 * U * tf)

ZM = levels[6]
perimeter_sweep("UpperShaft", ZM, w_at(ZM) + 0.20 * U, 0.42 * U, 0.18 * V)
perimeter_sweep("UpperShaft", ZM + 0.30 * V, w_at(ZM) + 0.10 * U, 0.26 * U, 0.13 * V)

# ============ 6) Summit deck, cupola dome, lantern, spire ==================
SUM = "SummitAndSpire"
box(SUM, 2 * (D3_HALF + 0.18 * U), 2 * (D3_HALF + 0.18 * U), 0.30 * V, (0, 0, D3 - 0.15 * V))
box(SUM, 2 * (D3_HALF + 0.10 * U), 2 * (D3_HALF + 0.10 * U), 0.45 * V, (0, 0, D3 + 0.225 * V))
perimeter_sweep(SUM, D3 - 0.22 * V, D3_HALF + 0.24 * U, 0.40 * U, 0.16 * V)
SLAB3_TOP = D3 + 0.45 * V
GAL_TOP = SLAB3_TOP + 0.95 * V
box(SUM, 2.14 * U, 2.14 * U, 0.95 * V, (0, 0, SLAB3_TOP + 0.475 * V))
for fc in FACADES:
    c = facade_pt(fc, 0.0, 1.08 * U, SLAB3_TOP + 0.48 * V)
    if fc in ("south", "north"):
        box(SUM, 1.50 * U, 0.06 * U, 0.50 * V, c)
    else:
        box(SUM, 0.06 * U, 1.50 * U, 0.50 * V, c)
for (sx, sy) in CORNERS:
    beam(SUM, (sx * 1.07 * U, sy * 1.07 * U, SLAB3_TOP - 0.02 * V),
         (sx * 1.07 * U, sy * 1.07 * U, GAL_TOP + 0.02 * V), 0.16 * U, 0.16 * U)
# recessed pilaster bays: intermediate pilaster strips per facade with
# bay panels set back behind their fronts (gallery face at 1.07U)
for fc in FACADES:
    for s_pil in (-0.55 * U, 0.0, 0.55 * U):
        p0 = facade_pt(fc, s_pil, 1.10 * U, SLAB3_TOP - 0.02 * V)
        p1 = facade_pt(fc, s_pil, 1.10 * U, GAL_TOP + 0.02 * V)
        if fc in ("south", "north"):  # vertical beam: width=Y protrusion, depth=X breadth
            beam(SUM, p0, p1, 0.10 * U, 0.16 * U)
        else:
            beam(SUM, p0, p1, 0.16 * U, 0.10 * U)
    for s_bay in (-0.275 * U, 0.275 * U):
        c = facade_pt(fc, s_bay, 1.065 * U, SLAB3_TOP + 0.48 * V)
        if fc in ("south", "north"):
            box(SUM, 0.36 * U, 0.05 * U, 0.55 * V, c)
        else:
            box(SUM, 0.05 * U, 0.36 * U, 0.55 * V, c)
perimeter_sweep(SUM, GAL_TOP, 1.20 * U, 0.28 * U, 0.16 * V)
TERR_TOP = GAL_TOP + 0.16 * V
box(SUM, 2.64 * U, 2.64 * U, 0.16 * V, (0, 0, GAL_TOP + 0.08 * V))
railing(SUM, TERR_TOP, 1.22 * U, 0.45 * U)
DOME = [(0.80, 0.02), (0.74, 0.20), (0.56, 0.57), (0.30, 0.97), (0.13, 1.29)]
sec_ids = []
for (r, dz) in DOME:
    sec_ids.append(add("curve.circle", {"center": V3((0, 0, TERR_TOP + dz * V)),
                                        "radius": F(r * U), "segments": I(16)}))
lf = add("solid.loft_sections", {"cap": B(True)})
for pid, sid in zip(["a", "b", "c", "d"], sec_ids):
    wire(sid, "curve", lf, pid)
emit(SUM, lf)
torus(SUM, 0.82 * U, 0.07 * U, TERR_TOP + 0.02 * V)
DOME_TOP = TERR_TOP + 1.29 * V
torus(SUM, 0.20 * U, 0.05 * U, DOME_TOP)
LANT_BOT, LANT_H = DOME_TOP - 0.12 * V, 0.72 * V
cylinder(SUM, 0.30 * U, LANT_BOT, LANT_H, seg=16)
for k in range(8):
    a = math.radians(45 * k + 22.5)
    px, py = 0.33 * U * math.cos(a), 0.33 * U * math.sin(a)
    beam(SUM, (px, py, DOME_TOP - 0.05 * V), (px, py, LANT_BOT + LANT_H + 0.02 * V),
         0.07 * U, 0.07 * U)
LANT_TOP = LANT_BOT + LANT_H
torus(SUM, 0.34 * U, 0.055 * U, LANT_TOP)
# sleeker broadcast mast: tiers ~20% taller and ~15% slimmer than round-1
# proportions (tier3 still terminates just below the finial centre at H)
cylinder(SUM, 0.128 * U, LANT_TOP, 0.62 * V, seg=12)
cylinder(SUM, 0.072 * U, LANT_TOP + 0.62 * V, 0.50 * V, seg=10)
MAST3_BOT = LANT_TOP + 1.12 * V
cylinder(SUM, 0.034 * U, MAST3_BOT, max(0.10 * V, (H - 0.08 * V) - MAST3_BOT), seg=8)
beam(SUM, (-0.48 * U, 0, LANT_TOP + 0.74 * V), (0.48 * U, 0, LANT_TOP + 0.74 * V), 0.045 * U, 0.045 * U)
beam(SUM, (0, -0.36 * U, LANT_TOP + 0.96 * V), (0, 0.36 * U, LANT_TOP + 0.96 * V), 0.045 * U, 0.045 * U)
emit(SUM, add("solid.sphere", {"radius": F(0.11 * U), "segments": I(12), "center": V3((0, 0, H))}))

# ============ parametric sliders (eval --param native) ======================
spire = add("input.float_slider", {"value": F(1.0)}, label="spire_scale", nid="spire_scale")
tower = add("input.float_slider", {"value": F(1.0)}, label="tower_scale", nid="tower_scale")

def scale_chain(geo, slider, center):
    mk = add("math.make_vec3", {})
    for pin in ("x", "y", "z"):
        wire(slider, "value", mk, pin)
    sc = add("transform.scale", {"factor": V3((1, 1, 1)), "center": V3(center)})
    wire(geo, "geometry", sc, "geometry")
    wire(mk, "vec", sc, "factor")
    return sc

def merge_tree(geos):
    level = list(geos)
    while len(level) > 1:
        nxt = []
        for i in range(0, len(level) - 1, 2):
            m = add("transform.merge")
            wire(level[i], "geometry", m, "a")
            wire(level[i + 1], "geometry", m, "b")
            nxt.append(m)
        if len(level) % 2:
            nxt.append(level[-1])
        level = nxt
    return level[0]

COLORS = {"Foundations": (150, 140, 125), "LowerLegs": (122, 88, 62),
          "GrandArches": (138, 98, 66), "Deck1": (165, 152, 132),
          "Deck2": (155, 144, 128), "UpperShaft": (122, 88, 62),
          "SummitAndSpire": (175, 165, 148)}
for name, geos in BUCKETS.items():
    g = merge_tree(geos)
    if name == "SummitAndSpire":
        g = scale_chain(g, spire, (0, 0, D3))
    g = scale_chain(g, tower, (0, 0, 0))
    r, gg, b = COLORS[name]
    vp = add("output.viewport", {"name": S(name), "layer": S("EiffelTowerV2"),
                                 "r": I(r), "g": I(gg), "b": I(b)})
    wire(g, "geometry", vp, "geometry")

# ============ write blueprint + eval OBJ/STEP via openrhino.exe =============
doc = {"version": "1.0", "name": "eiffel-tower-v2",
       "description": (f"Architectural parametric Eiffel Tower v2: height={H} "
                       f"base_span={A.base_span} spire_scale/tower_scale sliders wired"),
       "nodes": nodes, "wires": wires}
pfx = pathlib.Path(A.out_prefix)
if pfx.parent == pathlib.Path("."):
    pfx = OUT_DIR / pfx.name
bp = pathlib.Path(str(pfx) + ".blueprint.json")
bp.parent.mkdir(parents=True, exist_ok=True)
bp.write_text(json.dumps(doc), encoding="utf-8")
print(f"blueprint: {bp} nodes={len(nodes)} wires={len(wires)} parts={ {k: len(v) for k, v in BUCKETS.items()} }")

for fmt, out in [("--out-obj", str(pfx) + ".obj"), ("--out-step", str(pfx) + ".step")]:
    p = subprocess.run([str(EXE), "eval", str(bp), fmt, out, "--json"],
                       capture_output=True, text=True)
    print(f"--- eval {fmt} {out} rc={p.returncode}")
    print((p.stdout or "")[:1200])
    if p.returncode != 0:
        print((p.stderr or "")[:2000])

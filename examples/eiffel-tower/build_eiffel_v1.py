"""Parametric Eiffel Tower (1:10, total height 32.4 m) generator.

PARAMS below are the explicit parametric inputs. This script ONLY builds a
Blueprint JSON (nodes/wires) and invokes target\\debug\\openrhino.exe eval to
export OBJ/STEP. Every triangle in the output is produced by openrhino.exe;
this script never writes OBJ geometry itself.

Edit PARAMS and rerun:  py.exe examples/eiffel-tower/build_eiffel_v1.py
"""
import json, math, pathlib, subprocess

# ---------------- parametric inputs (1 unit = 1 m at 1:10) ----------------
PARAMS = {
    "total_height": 32.4,          # 324 m prototype / 10, incl. spire
    "base_half_span": 6.25,        # leg centres at (+-6.25, +-6.25, 0)
    "deck1_z": 5.75,               # 1st floor level (57.5 m prototype)
    "deck1_half": 3.95,            # deck1 platform half-width (overhangs legs)
    "deck2_z": 11.5,               # 2nd floor level (115 m prototype)
    "deck2_half": 2.95,            # deck2 platform half-width
    "deck3_z": 27.6,               # summit deck level (276 m prototype)
    "deck3_half": 1.25,
    "cupola_top_z": 29.8,
    "arch_span": 12.5,             # grand arch span between leg centres
    "arch_height": 5.35,           # grand arch rise (apex just below deck1)
    "arch_tube_r": 0.20,
    "leg_chord_r_base": 0.17,      # corner chord pipe radius at ground
    "lattice_levels_zoneA": 5, "lattice_levels_zoneB": 5,
    "lattice_levels_zoneC": 8, "lattice_levels_zoneD": 2,
}
P = PARAMS
OUT_DIR = pathlib.Path("examples/eiffel-tower")
EXE = r"target\debug\openrhino.exe"

# Tower silhouette: leg-centre half-width w(z), leg half-thickness a(z),
# chord radius r(z) -- cosine interpolation between control points.
W_CTRL = [(0.0, P["base_half_span"]), (P["deck1_z"], 3.55), (P["deck2_z"], 2.35),
          (P["deck3_z"], 0.90), (P["cupola_top_z"], 0.48)]
A_CTRL = [(0.0, 0.62), (P["deck1_z"], 0.42), (P["deck2_z"], 0.30),
          (P["deck3_z"], 0.16), (P["cupola_top_z"], 0.12)]
R_CTRL = [(0.0, P["leg_chord_r_base"]), (P["deck1_z"], 0.13), (P["deck2_z"], 0.10),
          (P["deck3_z"], 0.055), (P["cupola_top_z"], 0.04)]

def interp(ctrl, z):
    if z <= ctrl[0][0]: return ctrl[0][1]
    if z >= ctrl[-1][0]: return ctrl[-1][1]
    for (z0, v0), (z1, v1) in zip(ctrl, ctrl[1:]):
        if z0 <= z <= z1:
            t = (z - z0) / (z1 - z0)
            return v0 + (v1 - v0) * (0.5 - 0.5 * math.cos(math.pi * t))
    return ctrl[-1][1]

def w_at(z): return interp(W_CTRL, z)
def a_at(z): return interp(A_CTRL, z)
def r_at(z): return interp(R_CTRL, z)

# ---------------- blueprint builder helpers ----------------
nodes, wires, geos = [], [], []
_counter = [0]
def add(kind, params=None):
    _counter[0] += 1
    nid = f"n{_counter[0]}"
    nodes.append({"id": nid, "kind": kind, "position": [0, 0],
                  "params": params or {}, "label": None})
    return nid
def wire(fn, fp, tn, tp):
    wires.append({"id": f"w{len(wires)+1}", "from_node": fn, "from_pin": fp,
                  "to_node": tn, "to_pin": tp})
def F(v): return {"kind": "Float", "value": float(v)}
def I(v): return {"kind": "Int", "value": int(v)}
def S(v): return {"kind": "String", "value": v}
def V(p): return {"kind": "Vec3", "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}

def pipe_between(p, q, r, seg=6):
    ln = add("curve.line", {"start": V(p), "end": V(q)})
    pp = add("solid.pipe", {"radius": F(r), "segments": I(seg)})
    wire(ln, "curve", pp, "curve")
    return pp

def box(wd, dp, ht, c):
    b = add("solid.box", {"width": F(wd), "depth": F(dp), "height": F(ht), "center": V(c)})
    geos.append(b); return b

def moved(geo, off):
    mv = add("transform.move", {"offset": V(off)})
    wire(geo, "geometry", mv, "geometry"); return mv

def rotated_z(geo, deg):
    rz = add("transform.rotate_z", {"angle_deg": F(deg), "center": V((0, 0, 0))})
    wire(geo, "geometry", rz, "geometry"); return rz

# ---------------- level sampling ----------------
zs = [0.0]
for (z0, z1, k) in [(0.0, P["deck1_z"], P["lattice_levels_zoneA"]),
                    (P["deck1_z"], P["deck2_z"], P["lattice_levels_zoneB"]),
                    (P["deck2_z"], P["deck3_z"], P["lattice_levels_zoneC"]),
                    (P["deck3_z"], P["cupola_top_z"], P["lattice_levels_zoneD"])]:
    for i in range(1, k + 1):
        zs.append(z0 + (z1 - z0) * i / k)
pts = [(z, w_at(z), a_at(z), r_at(z)) for z in zs]   # (z, w, a, r)

CORNERS = [(1, 1), (1, -1), (-1, 1), (-1, -1)]

# ---------------- 1) curved tapered legs: 4 chords x 4 legs ----------------
# Leg centreline follows w(z) (curving inward); each leg is a small square
# lattice column with 4 corner chords sampled along the curve.
for (sx, sy) in CORNERS:
    for (oxs, oys) in [(1, 1), (1, -1), (-1, 1), (-1, -1)]:
        for i in range(len(pts) - 1):
            z0, w0, a0, r0 = pts[i]; z1, w1, a1, r1 = pts[i + 1]
            p = (sx * w0 + oxs * a0, sy * w0 + oys * a0, z0)
            q = (sx * w1 + oxs * a1, sy * w1 + oys * a1, z1)
            geos.append(pipe_between(p, q, 0.5 * (r0 + r1)))

# horizontal square rings tying each leg's 4 chords (every 2nd level)
for (z, w, a, r) in pts[2::2]:
    for (sx, sy) in CORNERS:
        c = [(sx * w + ox * a, sy * w + oy * a, z)
             for (ox, oy) in [(1, 1), (1, -1), (-1, -1), (-1, 1)]]
        for i in range(4):
            geos.append(pipe_between(c[i], c[(i + 1) % 4], r * 0.72))

# ---------------- 2) facade lattice: horizontals + X diagonals ----------------
def facade_point(facade, s, w, z):
    return {"south": (s, -w, z), "north": (s, w, z),
            "east": (w, s, z), "west": (-w, s, z)}[facade]

for facade in ["south", "north", "east", "west"]:
    for i in range(len(pts) - 1):
        z0, w0, _, _ = pts[i]; z1, w1, _, _ = pts[i + 1]
        if 0.5 * (z0 + z1) < 2.0 or z0 >= P["deck3_z"]:
            continue  # keep grand-arch opening clear; stop lattice at summit deck
        rh = 0.075 if z1 <= P["deck2_z"] else 0.055
        rd = 0.060 if z1 <= P["deck2_z"] else 0.045
        geos.append(pipe_between(facade_point(facade, -w1, w1, z1),
                                 facade_point(facade, w1, w1, z1), rh))
        geos.append(pipe_between(facade_point(facade, -w0, w0, z0),
                                 facade_point(facade, w1, w1, z1), rd))
        geos.append(pipe_between(facade_point(facade, w0, w0, z0),
                                 facade_point(facade, -w1, w1, z1), rd))

# ---------------- 3) grand arches on 4 facades ----------------
# curve.nurbs_wave lives in the XZ plane (span X, rise Z, y=0) -> pipe tube.
# South/north: translate in Y. East/west: rotate_z 90 (XZ -> YZ) then translate.
def arch_tube(span, height, r, facade, normal_off):
    nw = add("curve.nurbs_wave", {"span": F(span), "height": F(height),
                                  "amplitude": F(0.0), "samples": I(32)})
    pp = add("solid.pipe", {"radius": F(r), "segments": I(8)})
    wire(nw, "curve", pp, "curve")
    half = P["base_half_span"]
    if facade == "south":
        return moved(pp, (0, -half + normal_off, 0))
    if facade == "north":
        return moved(pp, (0, half - normal_off, 0))
    rz = rotated_z(pp, 90.0)
    if facade == "east":
        return moved(rz, (half - normal_off, 0, 0))
    return moved(rz, (-half + normal_off, 0, 0))

for facade in ["south", "north", "east", "west"]:
    geos.append(arch_tube(P["arch_span"], P["arch_height"], P["arch_tube_r"], facade, 0.0))
    geos.append(arch_tube(P["arch_span"], P["arch_height"], P["arch_tube_r"] * 0.7, facade, 0.5))
    geos.append(arch_tube(P["arch_span"] * 0.84, P["arch_height"] * 0.80, 0.12, facade, 0.0))
    # radial connectors between the depth pair at foot / apex / foot
    def fp(s, noff, z):
        h = P["base_half_span"]
        return {"south": (s, -h + noff, z), "north": (s, h - noff, z),
                "east": (h - noff, s, z), "west": (-h + noff, s, z)}[facade]
    for (s, z) in [(-P["base_half_span"], 0.0), (0.0, P["arch_height"]), (P["base_half_span"], 0.0)]:
        geos.append(pipe_between(fp(s, 0.0, z), fp(s, 0.5, z), 0.10, seg=6))

# ---------------- 4) decks: frame slabs (courtyard opening), cornices, railings ----------------
def deck_frame(z_top, half_out, half_in, slab_t, cornice=True):
    d = half_out - half_in
    cy = half_in + d / 2; zc = z_top - slab_t / 2
    box(2 * half_out, d, slab_t, (0, -cy, zc)); box(2 * half_out, d, slab_t, (0, cy, zc))
    box(d, 2 * half_in, slab_t, (-cx if False else -(half_in + d / 2), 0, zc))
    box(d, 2 * half_in, slab_t, (half_in + d / 2, 0, zc))
    if cornice:
        for (ho, zz, ht) in [(half_out + 0.18, z_top - 0.02, 0.16), (half_out + 0.10, z_top - slab_t - 0.06, 0.14)]:
            dd = ho - half_in; cc = half_in + dd / 2
            box(2 * ho, dd, ht, (0, -cc, zz)); box(2 * ho, dd, ht, (0, cc, zz))
            box(dd, 2 * half_in, ht, (-cc, 0, zz)); box(dd, 2 * half_in, ht, (cc, 0, zz))

def railing(z_top, half, bal_spacing=0.85):
    for dz, r in [(0.92, 0.045), (0.50, 0.030)]:
        rc = add("curve.rectangle", {"center": V((0, 0, z_top + dz)),
                                     "width": F(2 * half), "depth": F(2 * half)})
        pp = add("solid.pipe", {"radius": F(r), "segments": I(6)})
        wire(rc, "curve", pp, "curve"); geos.append(pp)
    n = max(3, int(2 * half / bal_spacing))
    for i in range(n + 1):
        s = -half + 2 * half * i / n
        for (x, y) in [(s, -half), (s, half), (-half, s), (half, s)]:
            box(0.07, 0.07, 0.92, (x, y, z_top + 0.46))

deck_frame(P["deck1_z"] + 0.40, P["deck1_half"], 2.05, 0.50)
railing(P["deck1_z"] + 0.40, P["deck1_half"] - 0.12)
deck_frame(P["deck2_z"] + 0.40, P["deck2_half"], 1.45, 0.45)
railing(P["deck2_z"] + 0.40, P["deck2_half"] - 0.12)

# diagonal brackets carrying each deck overhang from the legs
for (sx, sy) in CORNERS:
    geos.append(pipe_between((sx * w_at(4.0), sy * w_at(4.0), 4.0),
                             (sx * 3.80, sy * 3.80, P["deck1_z"]), 0.09))
    geos.append(pipe_between((sx * w_at(10.2), sy * w_at(10.2), 10.2),
                             (sx * 2.80, sy * 2.80, P["deck2_z"]), 0.08))

# ---------------- 5) summit deck, cupola, lantern, spire ----------------
box(2 * P["deck3_half"], 2 * P["deck3_half"], 0.40, (0, 0, P["deck3_z"] + 0.20))
box(2 * P["deck3_half"] + 0.30, 2 * P["deck3_half"] + 0.30, 0.16, (0, 0, P["deck3_z"] + 0.38))
railing(P["deck3_z"] + 0.40, P["deck3_half"] - 0.10, bal_spacing=0.55)

def solid(kind, params):
    nd = add(kind, params); geos.append(nd); return nd

solid("solid.cylinder", {"radius": F(0.45), "height": F(1.00), "segments": I(16), "base": V((0, 0, 28.0))})
solid("solid.torus", {"major_radius": F(0.52), "minor_radius": F(0.07),
                      "u_segments": I(20), "v_segments": I(8), "center": V((0, 0, 29.0))})
solid("solid.cone", {"radius": F(0.62), "height": F(0.75), "segments": I(16), "base": V((0, 0, 29.0))})
solid("solid.cylinder", {"radius": F(0.20), "height": F(0.45), "segments": I(12), "base": V((0, 0, 29.75))})
spire_top = P["total_height"]
solid("solid.cylinder", {"radius": F(0.045), "height": F(spire_top - 30.2), "segments": I(8), "base": V((0, 0, 30.2))})
solid("solid.sphere", {"radius": F(0.11), "segments": I(12), "center": V((0, 0, spire_top))})

# ---------------- 6) foundation piers ----------------
for (sx, sy) in CORNERS:
    box(1.7, 1.7, 0.9, (sx * P["base_half_span"], sy * P["base_half_span"], 0.45))
    box(1.3, 1.3, 0.5, (sx * P["base_half_span"], sy * P["base_half_span"], 1.05))

# ---------------- merge everything (balanced tree) + viewport ----------------
level = list(geos)
while len(level) > 1:
    nxt = []
    for i in range(0, len(level) - 1, 2):
        m = add("transform.merge")
        wire(level[i], "geometry", m, "a"); wire(level[i + 1], "geometry", m, "b")
        nxt.append(m)
    if len(level) % 2:
        nxt.append(level[-1])
    level = nxt

vp = add("output.viewport", {"name": S("EiffelTower_v1"), "layer": S("Tower")})
wire(level[0], "geometry", vp, "geometry")

doc = {"version": "1.0", "name": "eiffel-tower-v1",
       "description": "Parametric Eiffel Tower 1:10 via openrhino.exe; params in build_eiffel_v1.py",
       "nodes": nodes, "wires": wires}
bp_path = OUT_DIR / "eiffel_v1.blueprint.json"
bp_path.write_text(json.dumps(doc), encoding="utf-8")
print(f"blueprint: {bp_path} nodes={len(nodes)} wires={len(wires)} merged_geometries={len(geos)}")

for fmt, out in [("--out-obj", OUT_DIR / "eiffel_v1.obj"), ("--out-step", OUT_DIR / "eiffel_v1.step")]:
    p = subprocess.run([EXE, "eval", str(bp_path), fmt, str(out), "--json"],
                       capture_output=True, text=True)
    print(f"--- eval {fmt} rc={p.returncode}")
    print((p.stdout or "")[:2000]); print((p.stderr or "")[:1000])

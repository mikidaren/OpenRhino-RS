"""哈尔滨大剧院 Harbin Opera House (MAD) Round 4 — 100% NURBS B-Rep.

R4 rebuilds the model as exact NURBS B-Rep solids only (no mesh-only
fallback): every bucket is wired through `output.nurbs_brep` so the
evaluation carries true B-Spline solids into `harbin_r4.step`
(ISO-10303-21 AP214, `B_SPLINE_SURFACE_WITH_KNOTS` faces, trimmed
`FACE_BOUND` inner loops, zero `FACETED_BREP`).

Geometric recipe (metres, X east, Y north, Z up):
  * Grand Theatre swooping shell: a single asymmetric NURBS loft whose
    sections ride a curving spline spine (a crescent in plan), southern
    apron 57% of the span and northern flank 43%, crisp ridge crest
    36 m, both tails diving to the plaza. The loft is trimmed by its own
    natural boundary as the outer loop and by the teardrop skylight as
    the inner loop (`nurbs.trim_srf` -> FACE_OUTER_BOUND + FACE_BOUND),
    then offset into an exact shell: the glazed almond is a genuine
    opening cut through the white shell, not a separate object.
  * Teardrop glazed diagrid skylight: laid out in the shell's own (t, s)
    surface coordinates so it follows the ridge exactly, then trimmed
    with a circular oculus (`nurbs.trim_srf`); the exact NURBS diagrid
    mullion ribs + inset panes ride the same face
    (`panel.diagrid_brep`).
  * Small Theatre shell: a second, much smaller crescent loft to the
    south-west with its own trimmed circular skylight
    (`nurbs.trim_srf` on the shell's north skin) + diagrid mullions.
  * Plaza & waterfront context: a curving plaza deck swept as an exact
    planar trimmed face (`nurbs.planar_trimmed`, outer closed swept
    outline + sunken-courtyard and water-garden holes, thickness 0.9),
    sunken drums + floors, white pedestrian ramp swept between two
    rails (`nurbs.sweep2`, thickness 0.45) on `nurbs.cylinder` piers,
    dark reflection pools (`nurbs.planar_trimmed`) along the plaza
    edge, the Songhua river band + wetland patches beyond, and a warm
    wooden auditorium core glowing through the skylight glass.

Materials ride the `output.nurbs_brep` pins themselves (r/g/b +
opacity/roughness/metalness): snow-white aluminium shells
(242,245,248; Pr=0.35, Pm=0.22), brushed silver diagrid frames
(225,232,240; Pr=0.25, Pm=0.72), translucent sky-blue glass
(148,204,236; d=0.40, Pr=0.08, Pm=0.08), Manchurian ash wood core
(188,122,62), pale stone plaza (204,206,210) and Songhua water
(62,96,128; d=0.85, Pr=0.06, Pm=0.15).

Run (repo root):  py examples/harbin-opera/build_harbin_r4.py
Outputs: harbin_r4.blueprint.json / harbin_r4.obj(+mtl) / harbin_r4.step /
         harbin_r4_aerial.png (perspective, elev 40) /
         harbin_r4_quad.png (4view shaded) / harbin_r4_arctic.png
         (perspective arctic).
"""
import json
import math
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "examples" / "harbin-opera"
EXE = ROOT / "target" / "debug" / "openrhino.exe"
BASE_Z = 0.9            # plaza deck top
SHELL_EXP_S = 0.45      # southern apron exponent (<1 = broad flat crown)
SHELL_EXP_N = 0.50      # northern flank exponent
SOUTH_SHARE = 0.57      # southern apron share of the shell span
NORTH_SHARE = 0.43      # northern flank share of the shell span

# ------------------------------------------------------------ blueprint ----
nodes, wires = [], []
_counter = [0]


def add(kind, params=None, label=None, nid=None):
    if nid is None:
        _counter[0] += 1
        nid = f"n{_counter[0]}"
    nodes.append({"id": nid, "kind": kind, "position": [0, 0],
                  "params": params or {}, "label": label})
    return nid


def wire(fn, fp, tn, tp):
    wires.append({"id": f"w{len(wires) + 1}", "from_node": fn, "from_pin": fp,
                  "to_node": tn, "to_pin": tp})


def F(v):  return {"kind": "Float", "value": float(v)}
def I(v):  return {"kind": "Int", "value": int(v)}
def S(v):  return {"kind": "String", "value": v}
def B(v):  return {"kind": "Bool", "value": bool(v)}
def V3(p): return {"kind": "Vec3", "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}


def pts_json(pts):
    return S(json.dumps([[round(float(c), 4) for c in p] for p in pts]))


# ------------------------------------------------------------- geometry ----
def nurbs_curve(pts, samples=32, closed=False):
    return add("curve.nurbs_points",
               {"points_json": pts_json(pts), "closed": B(closed),
                "samples": I(samples)})


def collect_curves(curve_ids):
    """Concatenate any number of curves into one CurveList. `list.collect_curves`
    has only c0..c11 plus list_a/list_b, so >12 curves are chained through the
    list_a pin across multiple collect nodes."""
    assert len(curve_ids) >= 2, f"collect_curves needs >=2 curves, got {len(curve_ids)}"
    curves = list(curve_ids)
    acc = None
    while curves:
        chunk, curves = curves[:12], curves[12:]
        c = add("list.collect_curves", {})
        if acc is not None:
            wire(acc, "curves", c, "list_a")
        for i, cid in enumerate(chunk):
            wire(cid, "curve", c, f"c{i}")
        acc = c
    return acc


class Spine:
    """A curving plan spine plus a section law.

    Each spine station is (x, y, ridge_z, width, base_z).  Sections are
    taken normal to the spine tangent, so the lofted shell sweeps like a
    crescent instead of extruding a straight tube.  `point(t, s)` maps
    normalised spine parameter t in [0,1] and lateral parameter s in
    [-1,1] (negative = southern apron) onto the shell surface.
    """

    def __init__(self, stations, exp_s=SHELL_EXP_S, exp_n=SHELL_EXP_N):
        self.st = stations
        self.exp_s = exp_s
        self.exp_n = exp_n
        self.n = len(stations)

    # --- station interpolation ---
    def station(self, t):
        t = max(0.0, min(1.0, t))
        i = t * (self.n - 1)
        i0 = min(int(math.floor(i)), self.n - 2)
        f = i - i0
        a, b = self.st[i0], self.st[i0 + 1]
        return tuple(a[k] + (b[k] - a[k]) * f for k in range(5))

    def normal(self, t):
        t = max(0.0, min(1.0, t))
        d = 1e-3
        x0, y0 = self.station(max(0.0, t - d))[0:2]
        x1, y1 = self.station(min(1.0, t + d))[0:2]
        tx, ty = x1 - x0, y1 - y0
        L = math.hypot(tx, ty) or 1.0
        return (-ty / L, tx / L)

    def point(self, t, s):
        x, y, ridge, width, base = self.station(t)
        nx, ny = self.normal(t)
        share = SOUTH_SHARE if s < 0 else NORTH_SHARE
        off = s * share * width
        env = max(0.0, 1.0 - s * s)
        exp = self.exp_n if s > 0 else self.exp_s
        z = base + (ridge - base) * (env ** exp)
        return (x + nx * off, y + ny * off, z)

    def section(self, t, n=17):
        return [self.point(t, -1.0 + 2.0 * i / (n - 1)) for i in range(n)]

    def boundary(self, n=17):
        """Closed curve along the loft's natural boundary."""
        ts = [i / (self.n - 1) for i in range(self.n)]
        south = [self.point(t, -1.0) for t in ts]
        north = [self.point(t, +1.0) for t in ts]
        east = self.section(1.0, n)
        west = self.section(0.0, n)
        return south + east[1:-1] + list(reversed(north)) + list(reversed(west))[1:-1]

    def section_count(self):
        return self.n


def loft_shell(spine, n=17, u_samples=52, v_samples=36):
    """One exact NURBS loft over the spine's normal sections."""
    curves = [nurbs_curve(spine.section(ts, n), samples=48)
              for ts in [i / (spine.section_count() - 1)
                         for i in range(spine.section_count())]]
    coll = collect_curves(curves)
    lo = add("nurbs.loft", {"u_samples": I(u_samples), "v_samples": I(v_samples)})
    wire(coll, "curves", lo, "curves")
    return lo


def ribbon_shell(sections, thickness=1.5, u_divs=44, v_divs=22):
    """sections: [(x, ridge_z, width_south, width_north, cy, base_z)] ->
    two exact NURBS lofted+shelled ribbons (south apron, north flank)."""
    def half_pts(st, north, n=9):
        x, ridge, ws, wn, cy, base = st
        w = wn if north else ws
        exp = SHELL_EXP_N if north else SHELL_EXP_S
        pts = []
        for i in range(n):
            s = (1.0 if north else -1.0) * i / (n - 1)
            y = cy + s * w * 0.5
            z = base + (ridge - base) * (max(0.0, 1.0 - s * s) ** exp)
            pts.append((x, y, z))
        return pts

    outs = []
    for north in (False, True):
        curves = [nurbs_curve(half_pts(st, north), samples=40) for st in sections]
        coll = collect_curves(curves)
        sh = add("panel.shell",
                 {"thickness": F(thickness), "u_divs": I(u_divs), "v_divs": I(v_divs)})
        wire(coll, "curves", sh, "curves")
        outs.append(sh)
    return outs


def trim_srf(surface_node, outer_pts, hole_pts, thickness, name, u=36, v=32):
    """Trim an exact surface (brep pin of `surface_node`) by a closed outer
    curve + closed hole curves, then offset into an exact shell."""
    outer = nurbs_curve(outer_pts, samples=64, closed=True)
    tr = add("nurbs.trim_srf",
             {"thickness": F(thickness), "u_samples": I(u), "v_samples": I(v)})
    wire(surface_node, "brep", tr, "surface")
    wire(outer, "curve", tr, "outer_curve")
    if len(hole_pts) > 1:
        holes = [nurbs_curve(hp, samples=52, closed=True) for hp in hole_pts]
        wire(collect_curves(holes), "curves", tr, "holes")
    elif hole_pts:
        wire(nurbs_curve(hole_pts[0], samples=52, closed=True), "curve", tr, "holes")
    return tr


def diagrid_brep(face_node, u_divs, v_divs, strut_w=0.30, strut_d=0.45, inset=0.05):
    dg = add("panel.diagrid_brep",
             {"u_divs": I(u_divs), "v_divs": I(v_divs),
              "strut_w": F(strut_w), "strut_d": F(strut_d),
              "inset_glass": F(inset)})
    wire(face_node, "brep", dg, "brep")
    return dg


def planar_shell(outer_pts, hole_pts, thickness, u=32, v=32):
    """Exact planar trimmed face (outer closed curve + holes) -> offset shell."""
    outer = nurbs_curve(outer_pts, samples=64, closed=True)
    tr = add("nurbs.planar_trimmed",
             {"thickness": F(thickness), "u_samples": I(u), "v_samples": I(v)})
    wire(outer, "curve", tr, "outer_curve")
    if len(hole_pts) > 1:
        holes = [nurbs_curve(hp, samples=48, closed=True) for hp in hole_pts]
        wire(collect_curves(holes), "curves", tr, "holes")
    elif hole_pts:
        wire(nurbs_curve(hole_pts[0], samples=48, closed=True), "curve", tr, "holes")
    return tr


def cyl(r, base, h, u=20, v=6):
    return add("nurbs.cylinder",
               {"base": V3(base), "radius": F(r), "height": F(h),
                "u_steps": I(u), "v_steps": I(v)})


def out_brep(src, pin, name, rgb, opacity=1.0, rough=0.35, metal=0.2):
    """Wire an exact B-Rep (or BrepList) bucket through output.nurbs_brep
    with its own name/layer/RGB/PBR pins — no mesh-only fallback."""
    o = add("output.nurbs_brep",
            {"name": S(name), "layer": S("HarbinOperaR4"),
             "r": I(rgb[0]), "g": I(rgb[1]), "b": I(rgb[2]),
             "opacity": F(opacity), "roughness": F(rough), "metalness": F(metal)})
    wire(src, pin, o, "brep")
    return o


def ellipse_pts(cx, cy, cz, rx, ry, n=40, rot=0.0):
    pts = []
    for i in range(n):
        t = 2.0 * math.pi * i / n
        ex, ey = rx * math.cos(t), ry * math.sin(t)
        if rot:
            ex, ey = ex * math.cos(rot) - ey * math.sin(rot), ex * math.sin(rot) + ey * math.cos(rot)
        pts.append((cx + ex, cy + ey, cz))
    return pts


def lens_loop(spine, t0, t1, s_wide, n=56, glass_offset=0.0):
    """Teardrop (almond) loop in the shell's own (t, s) coordinates:
    pointed tail at t0, round head at t1, widest a third of the way in."""
    pts = []
    for i in range(n):
        a = 2.0 * math.pi * i / n
        u = 0.5 * (1.0 - math.cos(a))          # 0 at tail, 1 at head
        t = t0 + (t1 - t0) * u
        # almond taper: zero at both ends, widest near u = 0.62
        w = math.sin(math.pi * min(1.0, max(0.0, u))) ** 0.7
        w *= 1.0 - 0.35 * u
        s = s_wide * w * math.sin(a)
        x, y, z = spine.point(t, s)
        pts.append((x, y, z + glass_offset))
    return pts


# --- 1) Grand Theatre swooping shell --------------------------------------
GRAND = [  # (x, y, ridge_z, width, base_z) — curving spine, 13 stations
    (-98, -34, 2.4, 24, 0.0),      # west tail dives to the plaza
    (-92, -26, 8, 34, 0.9),
    (-84, -17, 16, 42, 0.9),
    (-73, -8, 24, 50, 0.9),
    (-60, 0, 30, 56, 0.9),
    (-45, 6, 34, 58, 0.9),
    (-29, 9, 36, 58, 0.9),         # crisp ridge crest 36 m
    (-13, 8, 35, 54, 0.9),
    (3, 3, 30, 48, 0.9),
    (17, -5, 23, 40, 0.9),
    (29, -15, 15, 30, 0.9),
    (38, -26, 6, 20, 0.9),
    (42, -36, 2.6, 12, 0.0),       # east tail dives to the plaza
]
grand_spine = Spine(GRAND)
grand = loft_shell(grand_spine, n=19, u_samples=56, v_samples=40)

# Teardrop glazed lens laid out directly in shell (t, s) coordinates so it
# follows the crest; the shell is trimmed by its own boundary + this loop,
# making the almond a genuine opening through the white shell.
LENS_T0, LENS_T1, LENS_S = 0.16, 0.78, 0.46
lens_pts = lens_loop(grand_spine, LENS_T0, LENS_T1, LENS_S, n=58)
oculus_pts = lens_loop(grand_spine, 0.62, 0.74, 0.10, n=36)

grand_shell = trim_srf(grand, grand_spine.boundary(19), [lens_pts],
                       thickness=1.7, name="GrandShell", u=72, v=52)
# The glazing rides a hair above the shell so the mullions read on top of
# the white skin instead of sinking into the trimmed opening.
lens_glass_pts = lens_loop(grand_spine, LENS_T0, LENS_T1, LENS_S, n=58,
                           glass_offset=0.22)
oculus_glass_pts = lens_loop(grand_spine, 0.62, 0.74, 0.10, n=36,
                             glass_offset=0.22)
grand_glass = trim_srf(grand, lens_glass_pts, [oculus_glass_pts],
                       thickness=0.44, name="LensGlass", u=48, v=40)
grand_grid = diagrid_brep(grand_glass, u_divs=12, v_divs=8,
                          strut_w=0.30, strut_d=0.54, inset=0.05)

# Warm wooden auditorium core, hung under the lens so it glows through the
# diagrid glazing.
lx, ly, lz = grand_spine.point((LENS_T0 + LENS_T1) * 0.5, 0.0)
wood = add("nurbs.sphere",
           {"center": V3((lx, ly, 7.4)), "radius": F(9.4),
            "u_steps": I(28), "v_steps": I(20)})

# --- 2) Small Theatre shell (smaller crescent loft, south-west) -----------
SMALL = [  # (x, y, ridge_z, width, base_z)
    (-116, -52, 1.2, 14, 0.0),
    (-110, -48, 5, 24, 0.9),
    (-101, -44, 9, 32, 0.9),
    (-90, -42, 13, 36, 0.9),
    (-78, -43, 15, 36, 0.9),       # wave peak 15 m
    (-66, -47, 13, 32, 0.9),
    (-56, -53, 8, 24, 0.9),
    (-48, -60, 2.2, 13, 0.0),      # ground-touching tail
]
small_spine = Spine(SMALL)
small = loft_shell(small_spine, n=17, u_samples=44, v_samples=30)
small_shell = trim_srf(small, small_spine.boundary(17), [],
                       thickness=1.3, name="SmallShell", u=52, v=40)

# Circular skylight trimmed on the small shell's north crown.
sk_pts = [small_spine.point(0.42 + 0.17 * math.cos(2 * math.pi * i / 40),
                            0.10 + 0.17 * math.sin(2 * math.pi * i / 40))
          for i in range(40)]
sk_hole = [small_spine.point(0.42 + 0.070 * math.cos(2 * math.pi * i / 28),
                             0.10 + 0.070 * math.sin(2 * math.pi * i / 28))
           for i in range(28)]
small_skylight = trim_srf(small, sk_pts, [sk_hole], thickness=0.35, name="skylight")
small_grid = diagrid_brep(small_skylight, u_divs=6, v_divs=5,
                          strut_w=0.24, strut_d=0.36, inset=0.04)

# --- 3) Sweeping plaza deck (curving band, sunken holes) ------------------
PLAZA_SPINE = [(-146, -62), (-124, -46), (-98, -30), (-68, -16), (-34, -6),
               (2, 0), (38, -2), (72, -12), (100, -28), (122, -50)]
PLAZA_HALF = [16, 30, 40, 46, 50, 52, 50, 44, 36, 22]


def deck_outline(spine_xy, half_w, lift=BASE_Z, n=64):
    """Closed outline of a curving deck band: outer rail then inner rail."""
    m = len(spine_xy)
    outer, inner = [], []
    for i in range(m):
        x, y = spine_xy[i]
        j0, j1 = max(0, i - 1), min(m - 1, i + 1)
        tx, ty = spine_xy[j1][0] - spine_xy[j0][0], spine_xy[j1][1] - spine_xy[j0][1]
        L = math.hypot(tx, ty) or 1.0
        nx, ny = -ty / L, tx / L
        w = half_w[i]
        outer.append((x + nx * w, y + ny * w, lift))
        inner.append((x - nx * w, y - ny * w, lift))
    return outer + list(reversed(inner))


plaza_outline = deck_outline(PLAZA_SPINE, PLAZA_HALF)
COURT = (42.0, -26.0)
courtyard = ellipse_pts(COURT[0], COURT[1], BASE_Z, 11.0, 7.8, n=44, rot=0.22)
GARDEN = (104.0, -40.0)
garden = ellipse_pts(GARDEN[0], GARDEN[1], BASE_Z, 14.0, 8.6, n=48, rot=0.62)
plaza = planar_shell(plaza_outline, [courtyard, garden], thickness=0.9, u=48, v=44)

court_drum = cyl(10.6, (COURT[0], COURT[1], -2.6), 3.0, u=36, v=4)
court_floor = planar_shell(ellipse_pts(COURT[0], COURT[1], -2.2, 10.2, 7.2, n=40, rot=0.22),
                           [], 0.25)
garden_drum = cyl(13.6, (GARDEN[0], GARDEN[1], -2.2), 2.6, u=40, v=4)
garden_floor = planar_shell(ellipse_pts(GARDEN[0], GARDEN[1], -1.9, 13.2, 8.1, n=44, rot=0.62),
                            [], 0.22)

# --- 4) Pedestrian ramp bridge + piers ------------------------------------
RAMP = [  # sweeping white ramp leaving the plaza's east point for the bank
    (112, -54, 2.6), (128, -40, 3.3), (144, -24, 4.0), (160, -8, 4.6),
    (176, 8, 5.0), (190, 22, 5.2),
]


def ramp_pts(side):
    return [(x, y + side * 2.3, z) for (x, y, z) in RAMP]


rail1 = nurbs_curve(ramp_pts(+1.0), samples=56)
rail2 = nurbs_curve(ramp_pts(-1.0), samples=56)
profiles = collect_curves([nurbs_curve([(RAMP[i][0], RAMP[i][1] - 2.3, RAMP[i][2]),
                                        (RAMP[i][0], RAMP[i][1], RAMP[i][2] + 0.12),
                                        (RAMP[i][0], RAMP[i][1] + 2.3, RAMP[i][2])],
                                       samples=6)
                           for i in (0, 2, 4, 5)])
bridge = add("nurbs.sweep2",
             {"thickness": F(0.45), "u_samples": I(36), "v_samples": I(14)})
wire(rail1, "curve", bridge, "rail1")
wire(rail2, "curve", bridge, "rail2")
wire(profiles, "curves", bridge, "profiles")

piers = [cyl(0.42, (RAMP[i][0], RAMP[i][1], 0.0), RAMP[i][2] - 0.35, u=12, v=4)
         for i in (1, 3)]


# --- 5) Dark reflection pools along the plaza's south edge ----------------
def rotated_rect(cx, cy, cz, half_len, half_wid, rot, n=32):
    """Rounded-rectangle pond outline (superellipse with exponent 0.55)."""
    out = []
    for i in range(n):
        t = 2.0 * math.pi * i / n
        c, s = math.cos(t), math.sin(t)
        k = 0.55
        ex = half_len * (abs(c) ** k) * (1 if c >= 0 else -1)
        ey = half_wid * (abs(s) ** k) * (1 if s >= 0 else -1)
        rx = ex * math.cos(rot) - ey * math.sin(rot)
        ry = ex * math.sin(rot) + ey * math.cos(rot)
        out.append((cx + rx, cy + ry, cz))
    return out


# Dark angular reflection pools lie on the wetland plain in front of
# the plaza (as in the aerial photo), just clear of the terrace's top face.
pool_west = planar_shell(rotated_rect(-76.0, -104.0, 0.26, 24.0, 6.4, 0.22, n=36),
                         [], 0.10)
pool_east = planar_shell(rotated_rect(4.0, -98.0, 0.26, 18.0, 5.0, 0.10, n=36),
                         [], 0.10)

# --- 6) Songhua river band + wetland patches beyond the plaza -------------
# The river plane starts just past the plaza's north edge so the site reads as
# one continuous wetland shoreline (as in the aerial reference).
RIVER = [(-120, 62, 0.10), (60, 58, 0.10), (124, 74, 0.10), (146, 100, 0.10),
         (134, 126, 0.10), (44, 136, 0.10), (-52, 130, 0.10), (-112, 112, 0.10),
         (-132, 84, 0.10)]
river = planar_shell(RIVER, [], 0.18, u=12, v=10)
wetland_a = planar_shell(
    [(-112, 34, 0.22), (-70, 30, 0.22), (-54, 50, 0.22), (-88, 58, 0.22),
     (-112, 50, 0.22)], [], 0.12, u=6, v=6)
wetland_b = planar_shell(
    [(94, 26, 0.22), (136, 30, 0.22), (152, 50, 0.22), (114, 58, 0.22),
     (92, 44, 0.22)], [], 0.12, u=6, v=6)

# --- 6b) River plain: a low ground sheet under and around the opera house
# (the wetland flat the plaza is built on). It sits at z = 0, well below the
# 0.9 m plaza slab, so it reads as landscape rather than a plate.
TERRACE = [(-196, -132, 0.0), (200, -128, 0.0), (212, 96, 0.0), (150, 142, 0.0),
           (-40, 152, 0.0), (-164, 132, 0.0), (-200, 88, 0.0), (-206, -40, 0.0)]
terrace = planar_shell(TERRACE, [], 0.14, u=14, v=14)

# Southern wetland shelf: a thin strip set clear of the plaza's south edge
# (plaza outline bottoms out at y ≈ -72) so it never crosses the deck.
FRONT_WETLAND = [(-158, -84, 0.26), (108, -80, 0.26), (126, -108, 0.26),
                 (26, -124, 0.26), (-96, -126, 0.26), (-150, -108, 0.26)]
front_wetland = planar_shell(FRONT_WETLAND, [], 0.10, u=10, v=8)


# --- 7) Output buckets: 100% through output.nurbs_brep --------------------
out_brep(grand_shell, "brep", "GrandShell", (242, 245, 248), 1.0, 0.35, 0.22)
out_brep(small_shell, "brep", "SmallShell", (242, 245, 248), 1.0, 0.35, 0.22)
out_brep(grand_glass, "brep", "SkylightGlass", (148, 204, 236), 0.40, 0.08, 0.08)
out_brep(grand_grid, "frames_brep", "SkylightFrames", (225, 232, 240), 1.0, 0.25, 0.72)
out_brep(grand_grid, "glass_brep", "SkylightPanes", (168, 214, 240), 0.45, 0.06, 0.05)
out_brep(small_skylight, "brep", "SmallSkylightGlass", (148, 204, 236), 0.42, 0.08, 0.08)
out_brep(small_grid, "frames_brep", "SmallSkylightFrames", (225, 232, 240), 1.0, 0.25, 0.72)
out_brep(small_grid, "glass_brep", "SmallSkylightPanes", (168, 214, 240), 0.45, 0.06, 0.05)
out_brep(plaza, "brep", "PlazaDeck", (204, 206, 210), 1.0, 0.60, 0.05)
out_brep(wood, "brep", "WoodCore", (188, 122, 62), 1.0, 0.45, 0.0)
out_brep(court_drum, "brep", "CourtyardDrum", (196, 198, 202), 1.0, 0.62, 0.04)
out_brep(court_floor, "brep", "CourtyardFloor", (188, 190, 196), 1.0, 0.62, 0.04)
out_brep(garden_drum, "brep", "WaterGardenDrum", (196, 198, 202), 1.0, 0.62, 0.04)
out_brep(garden_floor, "brep", "WaterGardenFloor", (96, 128, 156), 0.9, 0.10, 0.10)
out_brep(bridge, "brep", "RampBridge", (240, 242, 246), 1.0, 0.40, 0.20)
for i, p in enumerate(piers):
    out_brep(p, "brep", f"RampPier{i}", (230, 233, 238), 1.0, 0.38, 0.25)
out_brep(pool_west, "brep", "PoolWest", (62, 96, 128), 0.88, 0.06, 0.15)
out_brep(pool_east, "brep", "PoolEast", (62, 96, 128), 0.88, 0.06, 0.15)
out_brep(terrace, "brep", "RiverTerrace", (150, 156, 148), 1.0, 0.85, 0.0)
out_brep(front_wetland, "brep", "FrontWetland", (128, 138, 112), 1.0, 0.80, 0.02)
out_brep(river, "brep", "SonghuaRiver", (70, 104, 136), 0.92, 0.05, 0.18)
out_brep(wetland_a, "brep", "WetlandWest", (120, 132, 104), 1.0, 0.70, 0.02)
out_brep(wetland_b, "brep", "WetlandEast", (120, 132, 104), 1.0, 0.70, 0.02)

# --- 8) Write blueprint, eval, render, verify -------------------------------
doc = {"version": "1.0", "name": "harbin-opera-r4",
       "description": ("Harbin Opera House R4: 100% NURBS B-Rep via "
                       "output.nurbs_brep — crescent-spine lofted Grand "
                       "Theatre shell trimmed by its natural boundary and a "
                       "teardrop glazed skylight opening (nurbs.trim_srf -> "
                       "FACE_OUTER_BOUND + FACE_BOUND) with exact diagrid "
                       "mullion ribs, smaller crescent Small Theatre shell "
                       "with its own trimmed skylight, curving plaza deck with "
                       "sunken courtyard and water-garden holes, swept "
                       "pedestrian ramp on cylinder piers, reflection pools, "
                       "river band and wetland terrace"),
       "nodes": nodes, "wires": wires}
OUT_DIR.mkdir(parents=True, exist_ok=True)
bp = OUT_DIR / "harbin_r4.blueprint.json"
bp.write_text(json.dumps(doc), encoding="utf-8")
kind_counts = {}
for n in nodes:
    kind_counts[n["kind"]] = kind_counts.get(n["kind"], 0) + 1
print(f"blueprint: {bp} nodes={len(nodes)} wires={len(wires)} kinds={kind_counts}")


def run(args, label):
    p = subprocess.run([str(EXE)] + args, capture_output=True, text=True)
    print(f"--- {label} rc={p.returncode}")
    print((p.stdout or "")[:1600])
    if p.returncode != 0:
        print((p.stderr or "")[:2400])
        raise SystemExit(f"{label} failed rc={p.returncode}")
    return p.stdout or ""


if not EXE.exists():
    print(f"ERROR openrhino.exe not found at {EXE}")
    sys.exit(2)

obj = OUT_DIR / "harbin_r4.obj"
step = OUT_DIR / "harbin_r4.step"
eval_out = run(["eval", str(bp), "--out-obj", str(obj), "--out-step", str(step), "--json"], "eval")
info = json.loads(eval_out)
print(f"EVAL ok={info.get('ok')} meshes={info.get('mesh_count')} "
      f"tris={info.get('triangle_count')} nurbs_solids={info.get('nurbs_solid_count')} "
      f"trimmed_faces={info.get('trimmed_face_count')} step_mode={info.get('step_mode')}")

# R4 gates: pure NURBS B-Rep document.
assert info.get("ok") is True, f"eval failed: {info}"
assert info.get("step_mode") == "nurbs_brep", f"step_mode={info.get('step_mode')}"
assert (info.get("nurbs_solid_count") or 0) >= 15, f"nurbs_solid_count={info.get('nurbs_solid_count')}"
assert (info.get("trimmed_face_count") or 0) >= 4, f"trimmed_face_count={info.get('trimmed_face_count')}"
assert (info.get("mesh_count") or 0) >= 6 and (info.get("triangle_count") or 0) > 0

AZIMUTH, ELEVATION = "230", "38"
aerial = OUT_DIR / "harbin_r4_aerial.png"
run(["render", str(obj), "--out", str(aerial), "--width", "1280", "--height", "880",
     "--views", "perspective", "--bg", "light", "--mode", "shaded",
     "--azimuth", AZIMUTH, "--elevation", ELEVATION, "--json"], "render aerial")
quad = OUT_DIR / "harbin_r4_quad.png"
run(["render", str(obj), "--out", str(quad), "--width", "1280", "--height", "960",
     "--views", "4view", "--bg", "light", "--mode", "shaded", "--json"], "render quad")
arctic = OUT_DIR / "harbin_r4_arctic.png"
run(["render", str(obj), "--out", str(arctic), "--width", "1280", "--height", "880",
     "--views", "perspective", "--bg", "light", "--mode", "arctic",
     "--azimuth", AZIMUTH, "--elevation", ELEVATION, "--json"], "render arctic")

# --- verify artifacts -------------------------------------------------------
def measure_obj(path):
    mins, maxs, tris, faces = [1e18] * 3, [-1e18] * 3, 0, 0
    for line in path.read_text(encoding="utf-8", errors="ignore").splitlines():
        if line.startswith("v "):
            for i, t in enumerate(line.split()[1:4]):
                v = float(t)
                mins[i] = min(mins[i], v)
                maxs[i] = max(maxs[i], v)
        elif line.startswith("f "):
            faces += 1
            tris += max(0, len(line.split()) - 3)
    size = [round(maxs[i] - mins[i], 2) for i in range(3)]
    return size, [round((mins[i] + maxs[i]) / 2, 2) for i in range(3)], tris, faces


ok = True
for f in (bp, obj, step, aerial, quad, arctic, OUT_DIR / "harbin_r4.mtl"):
    if f.exists() and f.stat().st_size > 0:
        print(f"OK {f.name} {f.stat().st_size} bytes")
    else:
        print(f"MISSING/EMPTY {f.name}")
        ok = False

step_text = step.read_text(encoding="utf-8", errors="ignore")
bsp = step_text.count("B_SPLINE_SURFACE_WITH_KNOTS")
face_bound = step_text.count("FACE_BOUND(")          # exact inner bounds
facet = step_text.count("FACETED_BREP")
print(f"STEP entities: B_SPLINE_SURFACE_WITH_KNOTS={bsp} FACE_BOUND={face_bound} "
      f"FACETED_BREP={facet} ADVANCED_FACE={step_text.count('ADVANCED_FACE')} "
      f"CLOSED_SHELL={step_text.count('CLOSED_SHELL')}")
assert bsp >= 40, f"B_SPLINE_SURFACE_WITH_KNOTS={bsp} < 40"
assert face_bound >= 2, f"FACE_BOUND={face_bound} < 2"
assert facet == 0, f"FACETED_BREP={facet} must be 0"
assert step_text.startswith("ISO-10303-21;")

bbox_size, bbox_center, tri_count, face_count = measure_obj(obj)
print(f"OBJ bbox size={bbox_size} center={bbox_center} faces={face_count} tris={tri_count}")
assert tri_count > 0 and face_count > 0, "OBJ has no triangles"

# MTL carries the PBR buckets (Kd/d/Ns/Pm/Pr); names are positional mat_N.
mtl = (OUT_DIR / "harbin_r4.mtl").read_text(encoding="utf-8", errors="ignore")
kd_rows = [ln for ln in mtl.splitlines() if ln.startswith("Kd ")]
print(f"MTL materials={len(kd_rows)} (expect glass d<0.5 present)")
translucent = [ln for ln in mtl.splitlines()
               if ln.startswith("d ") and float(ln.split()[1]) < 0.5]
assert len(translucent) >= 2, f"expected >=2 translucent glass buckets, got {len(translucent)}"

if not ok:
    sys.exit(1)
print(f"DONE harbin_r4 nodes={len(nodes)} solids={info.get('nurbs_solid_count')} "
      f"trimmed={info.get('trimmed_face_count')} bsp={bsp} face_bound={face_bound} "
      f"tris={tri_count}")

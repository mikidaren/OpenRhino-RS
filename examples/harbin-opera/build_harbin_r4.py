"""哈尔滨大剧院 Harbin Opera House (MAD) Round 4 — 100% NURBS B-Rep.

R4 rebuilds the model as exact NURBS B-Rep solids only (no mesh-only
fallback): every bucket is wired through `output.nurbs_brep` so the
evaluation carries true B-Spline solids into `harbin_r4.step`
(ISO-10303-21 AP214, `B_SPLINE_SURFACE_WITH_KNOTS` faces, trimmed
`FACE_BOUND` inner loops, zero `FACETED_BREP`).

Geometric recipe (metres, X east, Y north, Z up):
  * Grand Theatre swooping shell: one asymmetric NURBS loft
    (`nurbs.loft` over arched sections whose southern apron is 57% of
    the span and northern flank 43%), crisp ridge crest 41 m, both
    tails diving to the plaza (z = 0). The loft is trimmed by its own
    natural boundary as the outer loop and by the teardrop skylight as
    the inner loop (`nurbs.trim_srf` -> FACE_OUTER_BOUND + FACE_BOUND),
    then offset into an exact shell: the glazed lens is a genuine
    opening cut through the white shell, not a separate object.
  * Teardrop/almond glazed diagrid skylight: the same lofted surface is
    trimmed by the teardrop outline plus a circular oculus
    (`nurbs.trim_srf`), so the glass sits exactly in the hole and the
    exact NURBS diagrid mullion ribs + inset panes follow the shell
    curvature (`panel.diagrid_brep`).
  * Small Theatre shell: second, much smaller twin-ribbon shell to the
    south-west with its own trimmed circular skylight (`nurbs.trim_srf`
    directly on the shell's north skin) + diagrid mullions.
  * Plaza & waterfront context: sweeping curved plaza deck as an exact
    planar trimmed face (`nurbs.planar_trimmed`, outer closed swept
    outline + elliptical sunken-courtyard hole, thickness 0.9), sunken
    courtyard drum + floor, white pedestrian ramp bridge swept between
    two rails (`nurbs.sweep2`, thickness 0.45) on `nurbs.cylinder`
    piers, dark reflection pools (`nurbs.planar_trimmed`) along the
    plaza edge, the Songhua river band + wetland patches beyond, and a
    warm wooden auditorium core glowing through the atrium glass.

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
SHELL_EXP_S = 0.60      # southern apron profile exponent (crisper crest)
SHELL_EXP_N = 0.72      # northern flank exponent (steep, crisp ridge)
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


def arch_pts(st, n=15):
    """One full asymmetric arch section [(x, ridge, width, cy, base)]."""
    x, ridge, width, cy, base = st
    pts = []
    for i in range(n):
        s = -1.0 + 2.0 * i / (n - 1)
        half = width * (SOUTH_SHARE if s < 0 else NORTH_SHARE)
        exp = SHELL_EXP_N if s > 0 else SHELL_EXP_S
        y = cy + s * half
        z = base + (ridge - base) * (max(0.0, 1.0 - s * s) ** exp)
        pts.append((x, y, z))
    return pts


def interp_section(sections, x):
    if x <= sections[0][0]:
        return sections[0]
    if x >= sections[-1][0]:
        return sections[-1]
    for a, b in zip(sections, sections[1:]):
        if a[0] <= x <= b[0]:
            t = (x - a[0]) / (b[0] - a[0])
            return tuple(a[i] + (b[i] - a[i]) * t for i in range(5))
    return sections[-1]


def shell_z(sections, x, y):
    """Height of the lofted shell at plan position (x, y)."""
    _, ridge, width, cy, base = interp_section(sections, x)
    half = width * (SOUTH_SHARE if y < cy else NORTH_SHARE)
    s = max(-1.0, min(1.0, (y - cy) / max(half, 1e-6)))
    exp = SHELL_EXP_N if s > 0 else SHELL_EXP_S
    return base + (ridge - base) * (max(0.0, 1.0 - s * s) ** exp)


def loft_vault(sections, n=15, u_samples=48, v_samples=32):
    """Full asymmetric arch sections -> nurbs.loft brep (one exact face)."""
    curves = [nurbs_curve(arch_pts(st, n), samples=48) for st in sections]
    coll = collect_curves(curves)
    lo = add("nurbs.loft", {"u_samples": I(u_samples), "v_samples": I(v_samples)})
    wire(coll, "curves", lo, "curves")
    return lo


def vault_boundary(sections, n=15):
    """Closed curve tracing the loft's natural boundary: southern foot
    line, east arch, northern foot line (reversed), west arch (reversed)."""
    south = [(st[0], st[3] - st[2] * SOUTH_SHARE, st[4]) for st in sections]
    north = [(st[0], st[3] + st[2] * NORTH_SHARE, st[4]) for st in sections]
    east = arch_pts(sections[-1], n)
    west = arch_pts(sections[0], n)
    pts = list(south) + east[1:-1] + list(reversed(north)) + list(reversed(west))[1:-1]
    return pts


def ribbon_shell(sections, thickness=1.5, u_divs=44, v_divs=22):
    """sections: [(x, ridge_z, width_south, width_north, cy, base_z)] ->
    two exact NURBS lofted+shelled ribbons (south apron, north flank)."""
    def half_pts(st, north, n=7):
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
        curves = [nurbs_curve(half_pts(st, north)) for st in sections]
        coll = collect_curves(curves)
        sh = add("panel.shell",
                 {"thickness": F(thickness), "u_divs": I(u_divs), "v_divs": I(v_divs)})
        wire(coll, "curves", sh, "curves")
        outs.append(sh)
    return outs


def trim_srf(surface_node, outer_pts, hole_pts, thickness, name, u=36, v=32):
    """Trim an exact surface (brep pin of `surface_node`) by a closed outer
    curve + closed hole curves, then offset into an exact shell."""
    outer = nurbs_curve(outer_pts, samples=56, closed=True)
    tr = add("nurbs.trim_srf",
             {"thickness": F(thickness), "u_samples": I(u), "v_samples": I(v)})
    wire(surface_node, "brep", tr, "surface")
    wire(outer, "curve", tr, "outer_curve")
    if len(hole_pts) > 1:
        holes = [nurbs_curve(hp, samples=48, closed=True) for hp in hole_pts]
        wire(collect_curves(holes), "curves", tr, "holes")
    elif hole_pts:
        wire(nurbs_curve(hole_pts[0], samples=48, closed=True), "curve", tr, "holes")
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


def teardrop_plan(cx, cy, length, width, n=52, head='+x'):
    """Closed teardrop in plan: round head at +x, pointed tail at -x.
    Returns (x, y, u) with u in [0, 1] from tail to head."""
    out = []
    for i in range(n):
        t = 2.0 * math.pi * i / n
        u = 0.5 * (1.0 - math.cos(t))
        x = cx - length * 0.5 + length * u
        y = cy + width * 0.5 * math.sin(t) * (0.24 + 0.76 * u)
        if head == '-x':
            x = cx + length * 0.5 - length * u
        out.append((x, y, u))
    return out


# --- 1) Grand Theatre sweeping shell (single lofted surface) ---------------
GRAND = [  # (x, ridge_z, width, cy, base_z) — 12 sections (collect_curves cap)
    (-92, 1.8, 18, 2, 0.0),        # west tail dives to the plaza
    (-82, 7, 30, 3, 0.9),
    (-70, 16, 42, 5, 0.9),
    (-56, 25, 52, 7, 0.9),
    (-42, 31, 58, 9, 0.9),
    (-26, 35, 60, 10, 0.9),
    (-10, 36, 58, 10, 0.9),        # crisp ridge crest 36 m
    (6, 33, 52, 8, 0.9),
    (22, 27, 44, 6, 0.9),
    (36, 19, 35, 4, 0.9),
    (48, 10, 26, 2, 0.9),
    (58, 2.2, 14, -1, 0.0),        # east tail dives to the plaza
]
grand = loft_vault(GRAND, u_samples=52, v_samples=36)

# Teardrop glazed lens cut straight through the shell's southern apron.
lens_len, lens_wid = 50.0, 27.0
LENS_CX, LENS_CY = -12.0, -4.5
lens_plan = teardrop_plan(LENS_CX, LENS_CY, lens_len, lens_wid, n=54)
lens_pts = [(x, y, shell_z(GRAND, x, y) + 0.06) for (x, y, _u) in lens_plan]
oculus_cx = LENS_CX + lens_len * 0.26
oculus_cy = LENS_CY + 0.5
oculus_pts = ellipse_pts(oculus_cx, oculus_cy, shell_z(GRAND, oculus_cx, oculus_cy) + 0.30,
                         5.6, 4.2, n=36, rot=0.18)

# The shell itself is trimmed by its natural boundary + the lens opening,
# so the glazed almond is a real hole through the white shell.
grand_shell = trim_srf(grand, vault_boundary(GRAND), [lens_pts],
                       thickness=1.6, name="GrandShell", u=64, v=48)

# Glass lens fills that hole exactly (same surface, same lens outline).
grand_glass = trim_srf(grand, lens_pts, [oculus_pts],
                       thickness=0.42, name="LensGlass", u=40, v=36)
grand_grid = diagrid_brep(grand_glass, u_divs=11, v_divs=8,
                          strut_w=0.30, strut_d=0.52, inset=0.05)

# --- 2) Small Theatre shell (twin ribbon, south-west) ----------------------
SMALL = [  # (x, ridge_z, w_south, w_north, cy, base_z)
    (-112, 1.4, 12, 8, -44, 0.0),
    (-104, 6, 20, 12, -44, 0.9),
    (-94, 11, 28, 17, -43, 0.9),
    (-82, 15, 34, 20, -41, 0.9),
    (-70, 16, 36, 21, -39, 0.9),   # wave peak 16 m
    (-58, 13, 30, 18, -37, 0.9),
    (-48, 8, 22, 13, -36, 0.9),
    (-40, 2.0, 12, 8, -35, 0.0),   # ground-touching east tail
]
small_s, small_n = ribbon_shell(SMALL, thickness=1.2, u_divs=40, v_divs=22)

# Peeling entrance ribbon hugging the Grand shell's south-west foot.
WING = [  # (x, ridge_z, w_south, w_north, cy, base_z)
    (-86, 0.8, 3, 2.4, -30, 0.05),
    (-78, 3.2, 11, 8, -31, 0.05),
    (-68, 5.6, 17, 11, -31, 0.05),
    (-58, 7.0, 19, 12, -30, 0.05),
    (-48, 6.4, 17, 11, -29, 0.05),
    (-39, 4.6, 14, 9, -28, 0.05),
    (-32, 2.2, 8, 5, -27, 0.05),
    (-27, 0.8, 3, 2, -26, 0.05),
]
wing_s, wing_n = ribbon_shell(WING, thickness=0.70, u_divs=40, v_divs=16)

# Circular skylight trimmed directly on the small shell's north ribbon skin.
small_z = lambda x: 11.0 + 5.0 * math.sin(min(1.0, max(0.0, (x + 104.0) / 60.0)) * math.pi)
SKX, SKY = -78.0, -33.4
skylight_outer = ellipse_pts(SKX, SKY, small_z(SKX), 6.4, 4.4, n=40, rot=-0.28)
skylight_hole = ellipse_pts(SKX, SKY, small_z(SKX), 2.2, 1.5, n=28, rot=-0.28)
small_skylight = trim_srf(small_n, skylight_outer, [skylight_hole], thickness=0.35,
                          name="skylight")
small_grid = diagrid_brep(small_skylight, u_divs=6, v_divs=5,
                          strut_w=0.24, strut_d=0.36, inset=0.04)

# --- 3) Wooden auditorium core glowing inside the atrium ------------------
wood = add("nurbs.sphere",
           {"center": V3((LENS_CX, LENS_CY, 7.0)), "radius": F(9.6),
            "u_steps": I(28), "v_steps": I(20)})

# --- 4) Plaza deck with sunken elliptical courtyard opening ----------------
PLAZA_OUTER = [
    (-122, -34, BASE_Z), (-114, -60, BASE_Z), (-96, -80, BASE_Z), (-70, -93, BASE_Z),
    (-38, -100, BASE_Z), (-2, -102, BASE_Z), (34, -99, BASE_Z), (66, -92, BASE_Z),
    (94, -81, BASE_Z), (116, -63, BASE_Z), (129, -39, BASE_Z), (133, -10, BASE_Z),
    (127, 18, BASE_Z), (111, 38, BASE_Z), (86, 49, BASE_Z), (55, 54, BASE_Z),
    (20, 55, BASE_Z), (-14, 52, BASE_Z), (-46, 46, BASE_Z), (-78, 37, BASE_Z),
    (-103, 22, BASE_Z), (-118, 2, BASE_Z),
]
COURT_X, COURT_Y = 36.0, -28.0
courtyard = ellipse_pts(COURT_X, COURT_Y, BASE_Z, 11.0, 8.0, n=44)
plaza = planar_shell(PLAZA_OUTER, [courtyard], thickness=0.9, u=40, v=40)

# Sunken courtyard drum + floor.
court_drum = cyl(10.7, (COURT_X, COURT_Y, -2.6), 3.0, u=36, v=4)
court_floor = planar_shell(ellipse_pts(COURT_X, COURT_Y, -2.2, 10.4, 7.6, n=40), [], 0.25)

# --- 5) Pedestrian ramp bridge + piers -------------------------------------
RAMP = [  # sweeping white ramp from the plaza's east edge to the river bank
    (96, -14, 2.3), (108, 2, 3.1), (120, 18, 3.8), (132, 33, 4.4),
    (146, 45, 4.8), (160, 55, 4.9), (172, 63, 4.6),
]


def ramp_pts(side):
    return [(x, y + side * 2.4, z) for (x, y, z) in RAMP]


rail1 = nurbs_curve(ramp_pts(+1.0), samples=56)
rail2 = nurbs_curve(ramp_pts(-1.0), samples=56)
profiles = collect_curves([nurbs_curve([(RAMP[i][0], RAMP[i][1] - 2.4, RAMP[i][2]),
                                        (RAMP[i][0], RAMP[i][1], RAMP[i][2] + 0.12),
                                        (RAMP[i][0], RAMP[i][1] + 2.4, RAMP[i][2])],
                                       samples=6)
                           for i in (0, 3, 6)])
bridge = add("nurbs.sweep2",
             {"thickness": F(0.45), "u_samples": I(36), "v_samples": I(14)})
wire(rail1, "curve", bridge, "rail1")
wire(rail2, "curve", bridge, "rail2")
wire(profiles, "curves", bridge, "profiles")

piers = [cyl(0.42, (RAMP[i][0], RAMP[i][1], 0.0), RAMP[i][2] - 0.35, u=12, v=4)
         for i in range(1, len(RAMP) - 1, 2)]

# --- 6) Dark reflection pools along the plaza's south edge ----------------
def rotated_rect(cx, cy, cz, half_len, half_wid, rot, n=32):
    out = []
    for i in range(n):
        t = 2.0 * math.pi * i / n
        # superellipse-ish rectangle with rounded corners
        c, s = math.cos(t), math.sin(t)
        k = 0.55
        ex = half_len * (abs(c) ** k) * (1 if c >= 0 else -1)
        ey = half_wid * (abs(s) ** k) * (1 if s >= 0 else -1)
        rx = ex * math.cos(rot) - ey * math.sin(rot)
        ry = ex * math.sin(rot) + ey * math.cos(rot)
        out.append((cx + rx, cy + ry, cz))
    return out


pool_west = planar_shell(rotated_rect(-44.0, -84.0, 0.62, 26.0, 7.0, 0.10), [], 0.28)
pool_east = planar_shell(rotated_rect(34.0, -90.0, 0.62, 20.0, 6.0, -0.12), [], 0.28)

# --- 7) Songhua river band + wetland patches ------------------------------
RIVER = [(-210, 86, 0.10), (260, 86, 0.10), (280, 150, 0.10), (250, 205, 0.10),
         (60, 212, 0.10), (-150, 205, 0.10), (-215, 150, 0.10)]
river = planar_shell(RIVER, [], 0.20, u=8, v=8)
wetland_a = planar_shell(
    [(-150, 62, 0.20), (-92, 58, 0.20), (-70, 74, 0.20), (-104, 84, 0.20),
     (-146, 80, 0.20)], [], 0.12, u=6, v=6)
wetland_b = planar_shell(
    [(150, 52, 0.20), (206, 56, 0.20), (222, 76, 0.20), (176, 84, 0.20),
     (146, 70, 0.20)], [], 0.12, u=6, v=6)

# --- 8) Output buckets: 100% through output.nurbs_brep --------------------
out_brep(grand_shell, "brep", "GrandShell", (242, 245, 248), 1.0, 0.35, 0.22)
out_brep(small_s, "brep", "SmallShellSouth", (242, 245, 248), 1.0, 0.35, 0.22)
out_brep(small_n, "brep", "SmallShellNorth", (242, 245, 248), 1.0, 0.35, 0.22)
out_brep(grand_glass, "brep", "SkylightGlass", (148, 204, 236), 0.40, 0.08, 0.08)
out_brep(grand_grid, "frames_brep", "SkylightFrames", (225, 232, 240), 1.0, 0.25, 0.72)
out_brep(grand_grid, "glass_brep", "SkylightPanes", (168, 214, 240), 0.45, 0.06, 0.05)
out_brep(small_skylight, "brep", "SmallSkylightGlass", (148, 204, 236), 0.42, 0.08, 0.08)
out_brep(small_grid, "frames_brep", "SmallSkylightFrames", (225, 232, 240), 1.0, 0.25, 0.72)
out_brep(small_grid, "glass_brep", "SmallSkylightPanes", (168, 214, 240), 0.45, 0.06, 0.05)
out_brep(wood, "brep", "WoodCore", (188, 122, 62), 1.0, 0.45, 0.0)
out_brep(plaza, "brep", "PlazaDeck", (204, 206, 210), 1.0, 0.60, 0.05)
out_brep(court_drum, "brep", "CourtyardDrum", (196, 198, 202), 1.0, 0.62, 0.04)
out_brep(court_floor, "brep", "CourtyardFloor", (188, 190, 196), 1.0, 0.62, 0.04)
out_brep(bridge, "brep", "RampBridge", (240, 242, 246), 1.0, 0.40, 0.20)
for i, p in enumerate(piers):
    out_brep(p, "brep", f"RampPier{i}", (230, 233, 238), 1.0, 0.38, 0.25)
out_brep(pool_west, "brep", "PoolWest", (62, 96, 128), 0.88, 0.06, 0.15)
out_brep(pool_east, "brep", "PoolEast", (62, 96, 128), 0.88, 0.06, 0.15)
out_brep(river, "brep", "SonghuaRiver", (70, 104, 136), 0.92, 0.05, 0.18)
out_brep(wetland_a, "brep", "WetlandWest", (120, 132, 104), 1.0, 0.70, 0.02)
out_brep(wetland_b, "brep", "WetlandEast", (120, 132, 104), 1.0, 0.70, 0.02)

# --- 9) Write blueprint, eval, render, verify -------------------------------
doc = {"version": "1.0", "name": "harbin-opera-r4",
       "description": ("Harbin Opera House R4: 100% NURBS B-Rep via "
                       "output.nurbs_brep — single asymmetric lofted Grand "
                       "Theatre shell trimmed by its natural boundary and a "
                       "teardrop glazed skylight opening (nurbs.trim_srf -> "
                       "FACE_OUTER_BOUND + FACE_BOUND) with exact diagrid "
                       "mullion ribs, small theatre twin-ribbon shell with its "
                       "own trimmed skylight, curved plaza deck with sunken "
                       "elliptical courtyard hole, swept pedestrian ramp on "
                       "cylinder piers, reflection pools, river band and "
                       "wooden core"),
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

AZIMUTH, ELEVATION = "248", "40"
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

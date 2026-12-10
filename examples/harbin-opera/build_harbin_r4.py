"""哈尔滨大剧院 Harbin Opera House (MAD) — Round 4: 100% NURBS B-Rep.

R4 is a ground-up rewrite of the R3 blueprint. R3 thickened shells were
lofted NURBS surfaces carrying an *embedded* B-Rep that the exporter
turned into faceted STEP. R4 drives every visible solid through
`output.nurbs_brep` so the STEP file is a true NURBS B-Rep:

  * The `eval --json` summary MUST report `step_mode == "nurbs_brep"`,
    `nurbs_solid_count >= 15` and `trimmed_face_count >= 4`.
  * The STEP file MUST contain `B_SPLINE_SURFACE_WITH_KNOTS >= 40`,
    `FACE_BOUND >= 2` and `FACETED_BREP == 0`.

Geometry (metres; X west->east, Y south(-)/north(+), Z up):

  1. Grand Theatre shell — `panel.shell` bicubic NURBS ribbon lofted
     through 7 asymmetric arch sections (peak 44 m at x=-34, saddle 21 m).
  2. Small Theatre shell — `panel.shell` 5-section organic ribbon
     (peak 29 m at x=+46).
  3. Entrance ribbon wing — `panel.shell` 5-section curl along the SW foot.
  4. Teardrop glazed skylight — `nurbs.trim_srf` pulls a teardrop outer
     loop + a small inner hole onto the Grand shell surface, then
     `panel.diagrid_brep` lays an exact NURBS diamond diagrid of struts
     and glass panes clipped to that trim region.
  5. Small Theatre skylight — a second `nurbs.trim_srf` + `panel.diagrid_brep`
     on the Small shell.
  6. Plaza / waterfront — `nurbs.planar_trimmed` plaza slab with a sunken
     circular courtyard hole, a `nurbs.planar_trimmed` pedestrian ramp
     deck, and exact NURBS `nurbs.cylinder` balustrade posts / bridge piers.

Outputs (repo root): examples/harbin-opera/
  build_harbin_r4.py            this file
  harbin_r4.blueprint.json      the node graph
  harbin_r4.step                true NURBS B-Rep STEP
  harbin_r4.obj (+ .mtl)        tessellated mesh for the renderer
  harbin_r4_aerial.png          perspective / shaded
  harbin_r4_quad.png            4view / shaded
  harbin_r4_arctic.png          perspective / arctic

Run (repo root):  py examples/harbin-opera/build_harbin_r4.py
"""
import json
import math
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "examples" / "harbin-opera"
EXE = ROOT / "target" / "debug" / "openrhino.exe"
BASE_Z = 0.9                     # main plaza slab top
EXP = 0.5                        # half-ellipse snowdrift profile
SECTION_SAMPLES = 25             # curve.nurbs_points sampled points per section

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
def V3(p):
    return {"kind": "Vec3",
            "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}


def pts_json(pts):
    return S(json.dumps([[round(float(c), 4) for c in p] for p in pts]))


# ------------------------------------------------------------- geometry ----
def arch_section_pts(x, ridge_z, width, cy, base_z, n=13):
    """Asymmetric snowdrift arch section at station x.

    s in [-1, 1]: the south half (s<0) takes 57.5% of the width (the long
    gentle apron toward the plaza), the north half 42.5%.  Height follows
    the half-ellipse (1-s^2)^0.5 from base_z (feet) to ridge_z (crest).
    """
    pts = []
    for i in range(n):
        s = -1.0 + 2.0 * i / (n - 1)
        half = width / 2.0 * (1.15 if s < 0 else 0.85)
        y = cy + s * half
        z = base_z + (ridge_z - base_z) * (max(0.0, 1.0 - s * s) ** EXP)
        pts.append((x, y, z))
    return pts


def nurbs_curve(pts, samples=SECTION_SAMPLES, closed=False):
    return add("curve.nurbs_points",
               {"points_json": pts_json(pts), "closed": B(closed),
                "samples": I(samples)})


def collect_curves(curve_ids, dynamic=False):
    limit = 8 if dynamic else 12
    assert 2 <= len(curve_ids) <= limit, \
        f"collect_curves takes <= {limit} curves, got {len(curve_ids)}"
    c = add("list.collect_curves_dynamic" if dynamic else "list.collect_curves", {})
    for i, cid in enumerate(curve_ids):
        wire(cid, "curve", c, f"c{i}")
    return c


def panel_shell(sections, base_z, thickness=1.6, u_divs=44, v_divs=28):
    """sections: [(x, ridge_z, width, cy), ...] -> (shell_brep_id, geo_id)."""
    curves = [nurbs_curve(arch_section_pts(x, r, w, cy, base_z))
              for (x, r, w, cy) in sections]
    coll = collect_curves(curves)
    sh = add("panel.shell",
             {"thickness": F(thickness), "u_divs": I(u_divs),
              "v_divs": I(v_divs), "degree_v": I(3)})
    wire(coll, "curves", sh, "curves")
    return sh


def loft_surface_brep(sections, base_z, u_steps=64, v_steps=40):
    """A bare `nurbs.loft` B-Rep face of the same shell (no thickness) used
    as the trim target for the glazed skylights."""
    curves = [nurbs_curve(arch_section_pts(x, r, w, cy, base_z))
              for (x, r, w, cy) in sections]
    coll = collect_curves(curves)
    loft = add("nurbs.loft",
               {"u_samples": I(u_steps), "v_samples": I(v_steps)})
    wire(coll, "curves", loft, "curves")
    return loft


def diagrid_on_brep(brep_id, u_divs=16, v_divs=10, strut_w=0.30, strut_d=0.46,
                    inset=0.06):
    """`panel.diagrid_brep` on a B-Rep face -> (frames_brep, glass_brep)."""
    dg = add("panel.diagrid_brep",
             {"u_divs": I(u_divs), "v_divs": I(v_divs),
              "strut_w": F(strut_w), "strut_d": F(strut_d),
              "inset_glass": F(inset)})
    wire(brep_id, "brep", dg, "brep")
    return dg


# --- 1) White shells: Grand (west) + Small (east) + entrance ribbon wing ---
WEST = [(-77, 3.5, 34, -3), (-64, 19, 64, 0), (-52, 35, 82, 3),
        (-42, 43, 90, 5), (-34, 44, 92, 6), (-22, 35, 82, 3), (-12, 21, 66, -1)]
EAST = [(18, 21, 66, -1), (28, 25, 74, 0), (46, 29, 80, 3),
        (60, 19, 70, 5), (74, 4, 38, 7)]
WING = [(-66, 3.0, 20, -35), (-54, 8, 26, -36.5), (-42, 11, 28, -35.5),
        (-30, 8, 24, -33), (-18, 3.5, 16, -29)]

west_shell = panel_shell(WEST, BASE_Z)                        # 7 sections
east_shell = panel_shell(EAST, BASE_Z)                        # 5 sections
wing_shell = panel_shell(WING, 0.45, u_divs=36, v_divs=20)    # entrance curl

# Bare loft faces of the two main shells: trim + diagrid targets.
west_loft = loft_surface_brep(WEST, BASE_Z)
east_loft = loft_surface_brep(EAST, BASE_Z)

# --- 2) Teardrop glazed skylight on the Grand shell ------------------------
# Teardrop outer loop: a blunt round head tapering to a sharp tail point,
# drawn in a vertical XZ plane at world y = plane_y. It is pulled onto the
# shell surface by nurbs.trim_srf (closest-UV projection).
def circle_xz(cx, cz, plane_y, r, n=48):
    """Closed circle in a vertical XZ plane at y = plane_y."""
    return [(cx + r * math.cos(2 * math.pi * i / n), plane_y,
             cz + r * math.sin(2 * math.pi * i / n)) for i in range(n)]


def teardrop_pts(cx, cz, plane_y, r, tail_len, tilt_deg, n_arc=36):
    """Clean closed teardrop in a vertical XZ plane.

    Round head of radius `r` centered at (cx, cz); two straight flanks
    converge to a tail point `tail_len` below the head center, along the
    head's local -z before the whole drop is rotated by `tilt_deg`.
    """
    D = max(tail_len, r * 1.05)                 # dist center -> tail point
    beta = math.acos(min(1.0, r / D))           # tangent half-angle
    rot = math.radians(tilt_deg)
    cos_r, sin_r = math.cos(rot), math.sin(rot)

    local = []
    # Arc from -90+beta around the top to -90-beta+360 (i.e. the major arc
    # that skips the bottom wedge where the straight flanks run).
    start = math.radians(-90.0) + beta
    end = math.radians(-90.0) - beta + 2.0 * math.pi
    for i in range(n_arc):
        t = start + (end - start) * i / (n_arc - 1)
        local.append((r * math.cos(t), r * math.sin(t)))
    # Straight flank down to the tail point (local 0, -D).
    local.append((0.0, -D))

    pts = []
    for (px, pz) in local:
        ax = px * cos_r - pz * sin_r
        az = px * sin_r + pz * cos_r
        pts.append((cx + ax, plane_y, cz + az))
    return pts


def project_onto(curve_id, loft_id, samples=48):
    """Pull a 3D curve onto a B-Rep face surface (closest-UV projection)."""
    proj = add("nurbs.project_curve", {"samples": I(samples)})
    wire(curve_id, "curve", proj, "curve")
    wire(loft_id, "surface", proj, "surface")
    return proj


# --- 3) Plaza & waterfront (exact planar trimmed B-Reps) -------------------
def rect_pts(cx, cy, w, d, z):
    hw, hd = w / 2.0, d / 2.0
    return [(cx - hw, cy - hd, z), (cx + hw, cy - hd, z),
            (cx + hw, cy + hd, z), (cx - hw, cy + hd, z)]


def circle_pts(cx, cy, z, r, n=48):
    return [(cx + r * math.cos(2 * math.pi * i / n),
             cy + r * math.sin(2 * math.pi * i / n), z) for i in range(n)]


# Main plaza slab: 165 x 105 rectangle with a sunken circular courtyard.
plaza_outer = nurbs_curve(rect_pts(0, -1.5, 165, 105, BASE_Z - 0.45),
                          samples=8, closed=True)
plaza_hole = nurbs_curve(circle_pts(30, 8, BASE_Z - 0.45, 9.0),
                         samples=64, closed=True)
plaza_trim = add("nurbs.planar_trimmed",
                 {"thickness": F(0.9), "u_samples": I(48), "v_samples": I(48)})
wire(plaza_outer, "curve", plaza_trim, "outer_curve")
wire(plaza_hole, "curve", plaza_trim, "holes")

# Lower terrace (a second trimmed planar slab, offset slightly south).
terrace_outer = nurbs_curve(rect_pts(0, -3.0, 172, 112, 0.45), samples=8, closed=True)
terrace_trim = add("nurbs.planar_trimmed",
                   {"thickness": F(0.9), "u_samples": I(48), "v_samples": I(48)})
wire(terrace_outer, "curve", terrace_trim, "outer_curve")

# Pedestrian ramp deck: a long thin trimmed planar strip, raised on piers.
ramp_outer = nurbs_curve(rect_pts(58, -47.0, 46, 4.4, 4.2), samples=8, closed=True)
ramp_trim = add("nurbs.planar_trimmed",
                {"thickness": F(0.45), "u_samples": I(40), "v_samples": I(16)})
wire(ramp_outer, "curve", ramp_trim, "outer_curve")

# --- 4) Exact NURBS cylinders: balustrade posts + bridge piers -------------
post_breps = []
for x in (40.0, 52.0, 64.0, 76.0):
    post = add("nurbs.cylinder",
               {"base": V3((x, -47.0, BASE_Z)), "radius": F(0.30),
                "height": F(3.3), "u_steps": I(16), "v_steps": I(6)})
    post_breps.append(post)

pier_breps = []
for (x, y) in ((-70.0, -47.0), (48.0, -47.0)):
    pier = add("nurbs.cylinder",
               {"base": V3((x, y, 0.0)), "radius": F(0.5),
                "height": F(BASE_Z + 0.4), "u_steps": I(16), "v_steps": I(6)})
    pier_breps.append(pier)

# --- 5) Wire the shells + skylights into outputs ---------------------------
# Grand shell: white shell body, then trimmed loft + diagrid skylight.
west_out = add("output.nurbs_brep",
               {"name": S("GrandShell"), "layer": S("HarbinR4"),
                "r": I(242), "g": I(245), "b": I(248),
                "opacity": F(1.0), "roughness": F(0.35), "metalness": F(0.22)})
wire(west_shell, "brep", west_out, "brep")

east_out = add("output.nurbs_brep",
               {"name": S("SmallShell"), "layer": S("HarbinR4"),
                "r": I(242), "g": I(245), "b": I(248),
                "opacity": F(1.0), "roughness": F(0.35), "metalness": F(0.22)})
wire(east_shell, "brep", east_out, "brep")

wing_out = add("output.nurbs_brep",
               {"name": S("EntranceWing"), "layer": S("HarbinR4"),
                "r": I(242), "g": I(245), "b": I(248),
                "opacity": F(1.0), "roughness": F(0.35), "metalness": F(0.22)})
wire(wing_shell, "brep", wing_out, "brep")

# --- 6) Plaza outputs ------------------------------------------------------
plaza_out = add("output.nurbs_brep",
                {"name": S("Plaza"), "layer": S("HarbinR4"),
                 "r": I(204), "g": I(206), "b": I(210),
                 "opacity": F(1.0), "roughness": F(0.60), "metalness": F(0.05)})
wire(plaza_trim, "brep", plaza_out, "brep")

terrace_out = add("output.nurbs_brep",
                  {"name": S("Terrace"), "layer": S("HarbinR4"),
                   "r": I(196), "g": I(198), "b": I(202),
                   "opacity": F(1.0), "roughness": F(0.62), "metalness": F(0.05)})
wire(terrace_trim, "brep", terrace_out, "brep")

ramp_out = add("output.nurbs_brep",
               {"name": S("RampDeck"), "layer": S("HarbinR4"),
                "r": I(210), "g": I(212), "b": I(216),
                "opacity": F(1.0), "roughness": F(0.50), "metalness": F(0.10)})
wire(ramp_trim, "brep", ramp_out, "brep")

for i, post in enumerate(post_breps):
    out = add("output.nurbs_brep",
              {"name": S(f"BalustradePost{i}"), "layer": S("HarbinR4"),
               "r": I(225), "g": I(232), "b": I(240),
               "opacity": F(1.0), "roughness": F(0.25), "metalness": F(0.72)})
    wire(post, "brep", out, "brep")

for i, pier in enumerate(pier_breps):
    out = add("output.nurbs_brep",
              {"name": S(f"BridgePier{i}"), "layer": S("HarbinR4"),
               "r": I(200), "g": I(204), "b": I(210),
               "opacity": F(1.0), "roughness": F(0.55), "metalness": F(0.10)})
    wire(pier, "brep", out, "brep")

# --- 7) Glazed skylights (trim_srf + diagrid_brep) ------------------------
# Grand skylight: teardrop trim curve projected onto the west loft, with a
# small round hole pulled onto the same surface for the FACE_BOUND hole.
grand_outer_pts = teardrop_pts(cx=-20.0, cz=26.0, rx=11.0, rz=13.5, tilt_deg=-18.0)
grand_outer = nurbs_curve(grand_outer_pts, samples=64, closed=True)
grand_proj = project_teardrop(grand_outer, west_loft)

grand_hole_pts = circle_pts(0, 0, 0, 1.0, 28)
# Place the hole circle in the same vertical XZ plane as the teardrop head.
grand_hole_pts = [(cx0 + p[0], 0.0, cz0 + p[2])
                  for (cx0, cz0) in [(-22.0, 30.0)] for p in grand_hole_pts]
grand_hole = nurbs_curve(grand_hole_pts, samples=40, closed=True)
grand_hole_proj = project_teardrop(grand_hole, west_loft)

grand_trim = add("nurbs.trim_srf",
                 {"thickness": F(0.0), "u_samples": I(48), "v_samples": I(48)})
wire(west_loft, "brep", grand_trim, "surface")
wire(grand_proj, "curve", grand_trim, "outer_curve")
wire(grand_hole_proj, "curve", grand_trim, "holes")

grand_diagrid = diagrid_on_brep(grand_trim, u_divs=14, v_divs=9)
grand_frames_out = add("output.nurbs_brep",
                       {"name": S("GrandSkylightFrames"), "layer": S("HarbinR4"),
                        "r": I(225), "g": I(232), "b": I(240),
                        "opacity": F(1.0), "roughness": F(0.25),
                        "metalness": F(0.72)})
wire(grand_diagrid, "frames_brep", grand_frames_out, "brep")
grand_glass_out = add("output.nurbs_brep",
                      {"name": S("GrandSkylightGlass"), "layer": S("HarbinR4"),
                       "r": I(148), "g": I(204), "b": I(236),
                       "opacity": F(0.40), "roughness": F(0.08),
                       "metalness": F(0.08)})
wire(grand_diagrid, "glass_brep", grand_glass_out, "brep")

# Small Theatre skylight: a round trim on the east loft with a diagrid.
small_outer_pts = circle_pts(46.0, 20.0, 0.0, 9.0, 48)
small_outer_pts = [(p[0], 0.0, p[1] + 0.0) for p in small_outer_pts]
small_outer_pts = [(x, 0.0, 20.0 + 9.0 * math.sin(2 * math.pi * i / 48))
                   for i, (x, _y, _z) in enumerate(
                       [(46.0 + 9.0 * math.cos(2 * math.pi * k / 48), 0, 0)
                        for k in range(48)])]
small_outer = nurbs_curve(small_outer_pts, samples=64, closed=True)
small_proj = project_teardrop(small_outer, east_loft)

small_trim = add("nurbs.trim_srf",
                 {"thickness": F(0.0), "u_samples": I(40), "v_samples": I(40)})
wire(east_loft, "brep", small_trim, "surface")
wire(small_proj, "curve", small_trim, "outer_curve")

small_diagrid = diagrid_on_brep(small_trim, u_divs=10, v_divs=7)
small_frames_out = add("output.nurbs_brep",
                       {"name": S("SmallSkylightFrames"), "layer": S("HarbinR4"),
                        "r": I(225), "g": I(232), "b": I(240),
                        "opacity": F(1.0), "roughness": F(0.25),
                        "metalness": F(0.72)})
wire(small_diagrid, "frames_brep", small_frames_out, "brep")
small_glass_out = add("output.nurbs_brep",
                      {"name": S("SmallSkylightGlass"), "layer": S("HarbinR4"),
                       "r": I(148), "g": I(204), "b": I(236),
                       "opacity": F(0.40), "roughness": F(0.08),
                       "metalness": F(0.08)})
wire(small_diagrid, "glass_brep", small_glass_out, "brep")

# --- 8) Write blueprint, eval, inspect, render, verify ---------------------
doc = {"version": "1.0", "name": "harbin-opera-r4",
       "description": ("Harbin Opera House R4: 100% NURBS B-Rep. Twin-ribbon "
                       "bicubic shell lofts (Grand peak 44m @ x=-34, Small 29m "
                       "@ x=+46) via list.collect_curves+panel.shell, teardrop "
                       "glazed skylight pulled onto the Grand shell with "
                       "nurbs.trim_srf (hole loop -> FACE_BOUND) + exact NURBS "
                       "panel.diagrid_brep, second skylight on the Small shell, "
                       "trimmed planar plaza with sunken circular courtyard, "
                       "trimmed planar ramp deck, exact NURBS cylinder posts/piers"),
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
eval_out = run(["eval", str(bp), "--out-obj", str(obj), "--out-step", str(step),
                "--json"], "eval")
eval_info = json.loads(eval_out)
print(f"EVAL ok={eval_info.get('ok')} meshes={eval_info.get('mesh_count')} "
      f"tris={eval_info.get('triangle_count')} "
      f"step_mode={eval_info.get('step_mode')} "
      f"nurbs_solids={eval_info.get('nurbs_solid_count')} "
      f"nurbs_faces={eval_info.get('nurbs_face_count')} "
      f"trimmed_faces={eval_info.get('trimmed_face_count')}")
assert eval_info.get("ok") is True, f"eval failed: {eval_info}"
assert eval_info.get("step_mode") == "nurbs_brep", \
    f"step_mode must be nurbs_brep, got {eval_info.get('step_mode')}"
assert (eval_info.get("nurbs_solid_count") or 0) >= 15, \
    f"nurbs_solid_count must be >= 15, got {eval_info.get('nurbs_solid_count')}"
assert (eval_info.get("trimmed_face_count") or 0) >= 4, \
    f"trimmed_face_count must be >= 4, got {eval_info.get('trimmed_face_count')}"
assert (eval_info.get("triangle_count") or 0) > 0, "eval produced no triangles"

ins = run(["inspect", str(obj), "--sections", "2,12,24,36"], "inspect")

# Renders (real CLI spelling: --views 4view|perspective, --mode shaded|arctic).
aerial = OUT_DIR / "harbin_r4_aerial.png"
run(["render", str(obj), "--out", str(aerial), "--width", "1280", "--height", "960",
     "--views", "perspective", "--azimuth", "38", "--elevation", "34",
     "--bg", "light", "--mode", "shaded", "--json"], "render aerial shaded")
quad = OUT_DIR / "harbin_r4_quad.png"
run(["render", str(obj), "--out", str(quad), "--width", "1280", "--height", "960",
     "--views", "4view", "--bg", "light", "--mode", "shaded", "--json"],
    "render quad shaded")
arctic = OUT_DIR / "harbin_r4_arctic.png"
run(["render", str(obj), "--out", str(arctic), "--width", "1280", "--height", "960",
     "--views", "perspective", "--azimuth", "38", "--elevation", "34",
     "--bg", "light", "--mode", "arctic", "--json"], "render aerial arctic")


# --- verify artifacts ------------------------------------------------------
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
for f in (obj, step, aerial, quad, arctic, OUT_DIR / "harbin_r4.mtl"):
    if f.exists() and f.stat().st_size > 0:
        print(f"OK {f.name} {f.stat().st_size} bytes")
    else:
        print(f"MISSING/EMPTY {f.name}")
        ok = False

bbox_size, bbox_center, tri_count, face_count = measure_obj(obj)
print(f"OBJ bbox size={bbox_size} center={bbox_center} faces={face_count} tris={tri_count}")

# --- STEP entity gates -----------------------------------------------------
step_text = step.read_text(encoding="utf-8", errors="ignore")
step_counts = {
    "B_SPLINE_SURFACE_WITH_KNOTS": step_text.count("B_SPLINE_SURFACE_WITH_KNOTS"),
    "FACE_BOUND": step_text.count("FACE_BOUND"),
    "FACE_OUTER_BOUND": step_text.count("FACE_OUTER_BOUND"),
    "ADVANCED_FACE": step_text.count("ADVANCED_FACE"),
    "FACETED_BREP": step_text.count("FACETED_BREP"),
}
print(f"STEP entities: {json.dumps(step_counts)}")
for name, count in step_counts.items():
    print(f"STEP {'OK ' if True else ''}{name} = {count}")
ok = ok and step_counts["B_SPLINE_SURFACE_WITH_KNOTS"] >= 40
ok = ok and step_counts["FACE_BOUND"] >= 2
ok = ok and step_counts["FACETED_BREP"] == 0
assert step_counts["B_SPLINE_SURFACE_WITH_KNOTS"] >= 40, \
    f"STEP needs >=40 B_SPLINE_SURFACE_WITH_KNOTS, got {step_counts['B_SPLINE_SURFACE_WITH_KNOTS']}"
assert step_counts["FACE_BOUND"] >= 2, \
    f"STEP needs >=2 FACE_BOUND, got {step_counts['FACE_BOUND']}"
assert step_counts["FACETED_BREP"] == 0, \
    f"STEP must not contain FACETED_BREP, got {step_counts['FACETED_BREP']}"

print("INSPECT head:\n" + ins[:600])

if not ok:
    sys.exit(1)
print(f"DONE harbin_r4 nodes={len(nodes)} tris={tri_count} bbox={bbox_size} "
      f"b_spline={step_counts['B_SPLINE_SURFACE_WITH_KNOTS']} "
      f"face_bound={step_counts['FACE_BOUND']} "
      f"nurbs_solids={eval_info.get('nurbs_solid_count')}")

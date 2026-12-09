"""哈尔滨大剧院 Harbin Opera House (MAD) Round 1 — parametric Blueprint build.

使用 ONLY `py.exe` + `target/debug/openrhino.exe eval/inspect/render`。
每个三角面都由 openrhino.exe 从生成的 Blueprint JSON 产生；本脚本从不直接写 OBJ。

形态 (米, 建筑本体约 140 x 90 x 56, 松花江湿地广场):
  * Grand Theatre 白色铝板飘带壳: 沿 X 由 -70 到 -2 的 S 形平面雪丘,
    峰值在 x=-38, 总高 56.0 m, 最大宽 54 m。
  * Small Theatre 白色飘带壳: x=18..73, 峰值 x=50, 总高 34.0 m, 最大宽 40 m,
    平面中心向北偏置, 与大剧院形成对角呼应。
  * Crystalline Glass Atrium: x=-18..30 的对角桥接玻璃雪丘 (高 30.9 m),
    表面覆深铝 diagrid/mullion beam 网格。
  * Wooden Auditorium Core: 玻璃以南偏置 13 m 的曼彻斯特白蜡木雕塑壳
    (高 19.9 m) + SubD 球面木穹顶鼓包, 从玻璃南坡下部透出。
  * Plaza / Pool / Ramp: 石材广场 + 反射水池 + 南侧台地步道 +
    由东南广场螺旋上升、嵌人大剧院壳体的屋顶观景坡道 (带栏杆与支撑柱)。

关键实现取舍 (详见 gap_report_r1.md):
  * `nurbs.loft` / `list.loft_curve_list` 需要 CurveList 输入, 而全部 83 个
    节点中唯一产出 CurveList 的是 `solid.loft_tower` (规则正多边形),
    没有 collect/make-curve-list 节点可把任意截面曲线组装成列表。
    因此飘带壳用链式 `solid.loft_sections` (每段 <=4 截面, 相邻段共享
    端截面, cap 只加在整壳两端) 实现, 截面为闭合雪丘轮廓
    (13 点拱顶 + 3 点底边), 全部截面同点数同绕向。
  * `nurbs.sweep1` 探针显示其 rail/profile 坐标框架不可预测
    (探针 bbox 与输入无关地偏移), 故坡道改用已验证的
    `curve.nurbs_points` + `solid.sweep_rect`。

运行 (仓库根目录):
  py examples/harbin-opera/build_harbin.py
产物:
  examples/harbin-opera/harbin.blueprint.json
  examples/harbin-opera/harbin_r1.obj (+ .mtl) / .step
  examples/harbin-opera/harbin_r1_render.png
"""
import json
import math
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "examples" / "harbin-opera"
EXE = ROOT / "target" / "debug" / "openrhino.exe"
BASE_Z = 0.9          # plaza slab top
EXP = 0.42            # snowdrift profile exponent: flat crest, steep flanks

# ---------------------------------------------------------------- interp ----
def interp(ctrl, x):
    """Cosine-smoothed interpolation over [(x, value), ...] control table."""
    if x <= ctrl[0][0]:
        return ctrl[0][1]
    if x >= ctrl[-1][0]:
        return ctrl[-1][1]
    for (x0, v0), (x1, v1) in zip(ctrl, ctrl[1:]):
        if x0 <= x <= x1:
            t = (x - x0) / (x1 - x0)
            return v0 + (v1 - v0) * (0.5 - 0.5 * math.cos(math.pi * t))
    return ctrl[-1][1]

def profile(u, h):
    """Snowdrift arch height at normalised across-position u in [-1, 1]."""
    return h * (max(0.0, 1.0 - u * u) ** EXP)

# Shell parameter tables: (x_ctrl, hf, wf, cy) with H / W maxima.
GRAND = dict(
    xs=[-70, -62, -54, -46, -38, -30, -22, -15, -8, -2], H=55.1, W=54.0,
    hf=[(-70, .05), (-58, .62), (-46, .95), (-38, 1.0), (-28, .86), (-16, .48), (-2, .06)],
    wf=[(-70, .24), (-58, .72), (-46, .97), (-38, 1.0), (-28, .94), (-16, .70), (-2, .26)],
    cy=[(-70, -2), (-58, 2), (-46, 10), (-38, 14), (-28, 13), (-16, 5), (-2, -1)],
)
SMALL = dict(
    xs=[18, 26, 34, 42, 50, 58, 66, 73], H=33.1, W=40.0,
    hf=[(18, .06), (30, .45), (42, .85), (50, 1.0), (60, .72), (73, .08)],
    wf=[(18, .30), (30, .70), (42, .95), (50, 1.0), (60, .80), (73, .35)],
    cy=[(18, 16), (30, 20), (42, 22), (50, 20), (60, 15), (73, 10)],
)
GLASS = dict(
    xs=[-18, -10, -2, 6, 14, 22, 30], H=30.0, W=38.0,
    hf=[(-18, .08), (-6, .55), (4, 1.0), (14, .88), (24, .45), (30, .10)],
    wf=[(-18, .30), (-6, .75), (4, 1.0), (14, .95), (24, .65), (30, .30)],
    cy=[(-18, -2), (-6, 1), (4, 4), (14, 8), (24, 12), (30, 14)],
)
WOOD = dict(
    xs=[-14, -6, 2, 10, 18, 24], H=19.0, W=30.0,
    hf=[(-14, .10), (-4, .60), (6, 1.0), (16, .70), (24, .15)],
    wf=[(-14, .35), (-4, .80), (6, 1.0), (16, .85), (24, .40)],
    cy=None,  # derived: glass cy_at(x) - 13 (south offset)
)

def shell_at(spec, x):
    h = spec["H"] * interp(spec["hf"], x)
    w = spec["W"] * interp(spec["wf"], x)
    cy = interp(spec["cy"], x) if spec["cy"] else interp(GLASS["cy"], x) - 13.0
    return h, w, cy

def surf_pt(spec, x, u, lift=0.0):
    h, w, cy = shell_at(spec, x)
    return (x, cy + u * w / 2.0, BASE_Z + profile(u, h) + lift)

def section_pts(spec, x):
    """Closed snowdrift section: 13 arch points + 3 bottom points = 16."""
    h, w, cy = shell_at(spec, x)
    pts = []
    for i in range(13):
        u = -1.0 + i * (2.0 / 12.0)
        pts.append((x, cy + u * w / 2.0, BASE_Z + profile(u, h)))
    for u in (0.5, 0.0, -0.5):
        pts.append((x, cy + u * w / 2.0, BASE_Z))
    return pts

# ------------------------------------------------------------ blueprint ----
nodes, wires = [], []
BUCKETS = {k: [] for k in ["Plaza", "Water", "WhiteShells", "Glass",
                           "Diagrid", "ShellSeams", "WoodCore"]}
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

def emit(bucket, geo):
    BUCKETS[bucket].append(geo)
    return geo

def box(bucket, wd, dp, ht, c):
    n = add("solid.box", {"width": F(wd), "depth": F(dp), "height": F(ht), "center": V3(c)})
    return emit(bucket, n)

def beam(bucket, p, q, w, d, ew=0.0, ed=0.0):
    n = add("solid.beam", {"start": V3(p), "end": V3(q), "width": F(w),
                           "depth": F(d), "end_width": F(ew), "end_depth": F(ed)})
    return emit(bucket, n)

def cylinder(bucket, r, base, h, seg=14):
    n = add("solid.cylinder", {"radius": F(r), "height": F(h), "segments": I(seg),
                               "base": V3(base)})
    return emit(bucket, n)

def loft_hill(bucket, spec):
    """Chain solid.loft_sections segments (<=4 sections, shared endpoints)."""
    sec_ids = []
    for x in spec["xs"]:
        sec_ids.append(add("curve.polyline",
                           {"points_json": pts_json(section_pts(spec, x)),
                            "closed": B(True)}))
    starts, i = [], 0
    while i < len(sec_ids) - 1:
        j = min(i + 3, len(sec_ids) - 1)
        starts.append((i, j))
        i = j
    for si, (a, b) in enumerate(starts):
        cap = (si == 0 or si == len(starts) - 1)
        lf = add("solid.loft_sections", {"cap": B(cap)})
        for pin, sid in zip(["a", "b", "c", "d"], sec_ids[a:b + 1]):
            wire(sid, "curve", lf, pin)
        emit(bucket, lf)

def rot_x(geo, centre, deg):
    n = add("transform.rotate_axis", {"origin": V3(centre), "axis": V3((1, 0, 0)),
                                      "angle_deg": F(deg)})
    wire(geo, "geometry", n, "geometry")
    return n

# ============ 1) Plaza, wetland steps, reflection pool ======================
box("Plaza", 160, 108, 0.45, (0, 0, 0.22))          # lower terrace slab
box("Plaza", 152, 100, 0.90, (0, 0, 0.45))          # main plaza slab (top z=0.9)
for i in range(6):                                   # south terraced steps
    top = BASE_Z + (6 - i) * 0.42
    box("Plaza", 30, 2.4, top - 0.45, (-38, -24 - i * 2.3, (top + 0.45) / 2))
box("Water", 46, 13, 0.35, (-40, -38, BASE_Z + 0.18))  # reflection pool SW
box("Water", 30, 10, 0.35, (48, -38, BASE_Z + 0.18))   # secondary pool SE

# ============ 2) Twin white ribbon shells + panel seams =====================
loft_hill("WhiteShells", GRAND)
loft_hill("WhiteShells", SMALL)
for spec in (GRAND, SMALL):
    for u in (-0.55, 0.0, 0.55):                     # longitudinal panel seams
        pts = [surf_pt(spec, x, u, lift=0.22) for x in spec["xs"]]
        for p, q in zip(pts, pts[1:]):
            beam("ShellSeams", p, q, 0.28, 0.28)
    for x in spec["xs"][::2]:                        # transverse seams
        pts = [surf_pt(spec, x, u, lift=0.22)
               for u in (-0.8, -0.4, 0.0, 0.4, 0.8)]
        for p, q in zip(pts, pts[1:]):
            beam("ShellSeams", p, q, 0.24, 0.24)

# ============ 3) Glass atrium hill + entrances + diagrid ====================
loft_hill("Glass", GLASS)
# South entrance glass bands at the foot of each white shell.
box("Glass", 34, 1.4, 10, (-38, -18.5, BASE_Z + 5))   # grand theatre entry
box("Glass", 22, 1.4, 8, (50, -1.5, BASE_Z + 4))      # small theatre entry
# Entrance canopy: sloped white slab over grand entry (rotated box).
canopy = box("WhiteShells", 36, 11, 0.8, (-38, -21, BASE_Z + 12.5))
BUCKETS["WhiteShells"][-1] = rot_x(canopy, (-38, -21, BASE_Z + 12.5), -28)

# Diagrid on glass surface: longitudinals, transverses, alternating diagonals.
gx = [-14 + 3.6 * i for i in range(12)]               # -14 .. 25.6
gu = [-0.85, -0.6, -0.35, -0.12, 0.12, 0.35, 0.6, 0.85]
grid = [[surf_pt(GLASS, x, u, lift=0.20) for u in gu] for x in gx]
for r in range(len(grid) - 1):
    for c in range(len(gu)):
        beam("Diagrid", grid[r][c], grid[r + 1][c], 0.34, 0.34)
        if c < len(gu) - 1:
            beam("Diagrid", grid[r][c], grid[r][c + 1], 0.30, 0.30)
            if (r + c) % 2 == 0:
                beam("Diagrid", grid[r][c], grid[r + 1][c + 1], 0.26, 0.26)
            else:
                beam("Diagrid", grid[r][c + 1], grid[r + 1][c], 0.26, 0.26)

# ============ 4) Wooden auditorium core (visible south of glass) ============
loft_hill("WoodCore", WOOD)
# SubD smooth dome bulge: sphere scaled non-uniformly, south of glass centre.
dome = add("subd.sphere", {"center": V3((4, -11, 9)), "radius": F(11),
                           "level": I(2), "smooth": B(True)})
sc = add("transform.scale", {"factor": V3((1.5, 0.95, 0.85)), "center": V3((4, -11, 9))})
wire(dome, "geometry", sc, "geometry")
emit("WoodCore", sc)

# ============ 5) Spiral rooftop viewing ramp + railings + supports ==========
RAMP = [(74, -46, 1.5), (56, -42, 5.0), (38, -36, 10.0), (22, -29, 15.5),
        (6, -22, 21.0), (-8, -14, 26.0), (-20, -4, 31.0)]   # last pt buried in Grand shell
rc = add("curve.nurbs_points", {"points_json": pts_json(RAMP),
                                "closed": B(False), "samples": I(28)})
sw = add("solid.sweep_rect", {"width": F(7), "depth": F(0.7), "up": V3((0, 0, 1))})
wire(rc, "curve", sw, "curve")
emit("Plaza", sw)
for (x, y, z) in RAMP[1:-1]:                          # support columns to plaza
    cylinder("Plaza", 1.1, (x, y, BASE_Z), max(1.0, z - BASE_Z - 0.3))
for side in (-3.3, 3.3):                              # railings both edges
    pts = [(x + side * 0.55, y + side * 0.85, z + 1.15) for (x, y, z) in RAMP]
    for p, q in zip(pts, pts[1:]):
        beam("Diagrid", p, q, 0.22, 0.22)
    for (x, y, z) in RAMP[1:-1]:
        beam("Diagrid", (x + side * 0.55, y + side * 0.85, z),
             (x + side * 0.55, y + side * 0.85, z + 1.15), 0.16, 0.16)

# ============ 6) Parametric slider + merges + viewport outputs ==============
slider = add("input.float_slider", {"value": F(1.0)}, label="overall_scale",
             nid="overall_scale")

def scale_chain(geo):
    mk = add("math.make_vec3", {})
    for pin in ("x", "y", "z"):
        wire(slider, "value", mk, pin)
    scn = add("transform.scale", {"factor": V3((1, 1, 1)), "center": V3((0, 0, 0))})
    wire(geo, "geometry", scn, "geometry")
    wire(mk, "vec", scn, "factor")
    return scn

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

COLORS = {"Plaza": (195, 198, 204), "Water": (70, 92, 115),
          "WhiteShells": (238, 240, 245), "Glass": (135, 190, 225),
          "Diagrid": (55, 65, 78), "ShellSeams": (175, 182, 195),
          "WoodCore": (188, 132, 82)}
for name, geos in BUCKETS.items():
    g = scale_chain(merge_tree(geos))
    r, gg, b = COLORS[name]
    vp = add("output.viewport", {"name": S(name), "layer": S("HarbinOperaR1"),
                                 "r": I(r), "g": I(gg), "b": I(b)})
    wire(g, "geometry", vp, "geometry")

# ============ 7) Write blueprint, eval OBJ/STEP, inspect, render ============
doc = {"version": "1.0", "name": "harbin-opera-r1",
       "description": ("Harbin Opera House parametric R1: twin white NURBS-ribbon "
                       "shells (Grand 56m / Small 34m), crystalline glass atrium "
                       "with diagrid, wooden auditorium core, plaza/pool/rooftop ramp; "
                       "overall_scale slider wired"),
       "nodes": nodes, "wires": wires}
OUT_DIR.mkdir(parents=True, exist_ok=True)
bp = OUT_DIR / "harbin.blueprint.json"
bp.write_text(json.dumps(doc), encoding="utf-8")
print(f"blueprint: {bp} nodes={len(nodes)} wires={len(wires)} "
      f"parts={ {k: len(v) for k, v in BUCKETS.items()} }")

def run(args, label):
    p = subprocess.run([str(EXE)] + args, capture_output=True, text=True)
    print(f"--- {label} rc={p.returncode}")
    print((p.stdout or "")[:1600])
    if p.returncode != 0:
        print((p.stderr or "")[:2400])
        raise SystemExit(f"{label} failed rc={p.returncode}")
    return p.stdout or ""

obj = OUT_DIR / "harbin_r1.obj"
step = OUT_DIR / "harbin_r1.step"
run(["eval", str(bp), "--out-obj", str(obj), "--out-step", str(step), "--json"],
    "eval")

ins = run(["inspect", str(obj), "--sections", "2,12,24,36,48"], "inspect")
try:
    d = json.loads(ins)
    bb = d.get("bbox") or {}
    print(f"INSPECT bbox size={bb.get('size')} center={bb.get('center')} "
          f"meshes={d.get('mesh_count')} tris={d.get('triangle_count')}")
except Exception as e:  # inspect --json not passed; bbox line above is best-effort
    print(f"inspect parse note: {e}")

png = OUT_DIR / "harbin_r1_render.png"
run(["render", str(obj), "--out", str(png), "--width", "1200", "--height", "900",
     "--views", "4view", "--bg", "dark", "--json"], "render")

for f in (obj, step, png, OUT_DIR / "harbin_r1.mtl"):
    if f.exists() and f.stat().st_size > 0:
        print(f"OK {f.name} {f.stat().st_size} bytes")
    else:
        print(f"MISSING/EMPTY {f.name}")
        sys.exit(1)
print("DONE harbin_r1")

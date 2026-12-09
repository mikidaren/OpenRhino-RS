"""哈尔滨大剧院 Harbin Opera House (MAD) Round 2 — true NURBS thickened shells.

Round 2 upgrades the Round 1 chain-loft workaround to the general-purpose
capabilities added afterwards:

  * `curve.nurbs_points` arch sections (13 control points, clamped cubic,
    sampled=25) -> `list.collect_curves` (c0..c11) -> `panel.shell`
    (thickness=1.6, u_divs=44, v_divs=28): butter-smooth thickened shells.
  * central saddle glass vault: 7 NURBS sections -> `list.collect_curves`
    -> `panel.diagrid` (u=18, v=12, strut 0.28x0.42, inset glass).
  * `transform.set_color` on every output bucket (snow-white shells,
    steel frames, icy glass, warm ash wood, stone, water) — viewport nodes
    carry r=g=b=0 so mesh colors survive into OBJ/MTL.
  * `transform.scale_xyz` shapes the SubD wooden auditorium core.
  * `list.collect_geometry` (merge=true) replaces the R1 binary
    `transform.merge` trees.

Morphology (metres, X west->east, Y south(-)/north(+), Z up):
  * Grand Theatre shell: x -77..-12, ridge peak 44 m at x=-34, dipping to
    a 21 m saddle tip at the atrium. South flank is the long apron
    (57.5% of width), north flank 42.5% — asymmetric snowdrift section.
  * Small Theatre shell: x 18..74, wave peak 29 m at x=+46.
  * Glass atrium vault bridging the saddle gap x -18..30, ridge 26 m.
  * Curling entrance ribbon wing along the south-west foot (x -66..-18).
  * Manchurian ash wood core (SubD sphere scaled 1.26/0.966/0.672,
    R2.1: x0.84 tighter, shifted Y+3.5/Z-1.8 to sit inside the atrium),
    stone plinth 165x105 m, monumental `arch.stair_flight`, two reflection
    pools, and a low perimeter ramp (R2.1: sleeker 9-station arc with
    white glass-balustrade edge curbs) hugging the east-south shell foot.

Run (repo root):  py examples/harbin-opera/build_harbin.py
Outputs: harbin_r2.blueprint.json / harbin_r2.obj(+mtl) / harbin_r2.step /
         harbin_r2_render.png / harbin_r2_hero.png / gap_report_r2.md
"""
import json
import math
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "examples" / "harbin-opera"
EXE = ROOT / "target" / "debug" / "openrhino.exe"
BASE_Z = 0.9            # main plaza slab top
EXP = 0.5               # half-ellipse snowdrift profile: low-slung, steep feet
SECTION_SAMPLES = 25    # curve.nurbs_points sampled points per arch section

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
    wires.append({"id": f"w{len(wires)+1}", "from_node": fn, "from_pin": fp,
                  "to_node": tn, "to_pin": tp})

def F(v):  return {"kind": "Float", "value": float(v)}
def I(v):  return {"kind": "Int", "value": int(v)}
def S(v):  return {"kind": "String", "value": v}
def B(v):  return {"kind": "Bool", "value": bool(v)}
def V3(p): return {"kind": "Vec3", "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}

def pts_json(pts):
    return S(json.dumps([[round(float(c), 4) for c in p] for p in pts]))

# ------------------------------------------------------------- geometry ----
def arch_section_pts(x, ridge_z, width, cy, base_z, n=13):
    """Asymmetric arch section at station x.

    s in [-1, 1]: south half (s<0) takes 57.5% of the width (long gentle
    apron toward the plaza), north half 42.5%. Height follows the
    half-ellipse (1-s^2)^0.5 from base_z (feet) to ridge_z (crest).
    """
    pts = []
    for i in range(n):
        s = -1.0 + 2.0 * i / (n - 1)
        half = width / 2.0 * (1.15 if s < 0 else 0.85)
        y = cy + s * half
        z = base_z + (ridge_z - base_z) * (max(0.0, 1.0 - s * s) ** EXP)
        pts.append((x, y, z))
    return pts

def nurbs_curve(pts, samples=SECTION_SAMPLES):
    return add("curve.nurbs_points",
               {"points_json": pts_json(pts), "closed": B(False),
                "samples": I(samples)})

def collect_curves(curve_ids):
    assert 2 <= len(curve_ids) <= 12, f"collect_curves takes <=12 curves, got {len(curve_ids)}"
    c = add("list.collect_curves", {})
    for i, cid in enumerate(curve_ids):
        wire(cid, "curve", c, f"c{i}")
    return c

def panel_shell(sections, base_z, thickness=1.6, u_divs=44, v_divs=28):
    """sections: [(x, ridge_z, width, cy), ...] -> panel.shell node id."""
    curves = [nurbs_curve(arch_section_pts(x, r, w, cy, base_z))
              for (x, r, w, cy) in sections]
    coll = collect_curves(curves)
    sh = add("panel.shell",
             {"thickness": F(thickness), "u_divs": I(u_divs),
              "v_divs": I(v_divs), "degree_v": I(3)})
    wire(coll, "curves", sh, "curves")
    return sh

def panel_diagrid(sections, base_z, u_divs=18, v_divs=12,
                  strut_w=0.28, strut_d=0.42, inset_glass=True):
    curves = [nurbs_curve(arch_section_pts(x, r, w, cy, base_z))
              for (x, r, w, cy) in sections]
    coll = collect_curves(curves)
    dg = add("panel.diagrid",
             {"u_divs": I(u_divs), "v_divs": I(v_divs),
              "strut_w": F(strut_w), "strut_d": F(strut_d),
              "inset_glass": B(inset_glass)})
    wire(coll, "curves", dg, "curves")
    return dg

def box(wd, dp, ht, c):
    return add("solid.box", {"width": F(wd), "depth": F(dp), "height": F(ht),
                             "center": V3(c)})

def cylinder(r, base, h, seg=14):
    return add("solid.cylinder", {"radius": F(r), "height": F(h),
                                  "segments": I(seg), "base": V3(base)})

def collect_geos(items):
    """items: [(node_id, pin)] -> single (node_id, 'geometry') merged item.

    Uses list.collect_geometry in chunks of <=9 (list_a + g0..g7),
    merge=true, replacing R1's transform.merge binary trees.
    """
    level = list(items)
    while len(level) > 1:
        nxt = []
        for i in range(0, len(level), 9):
            grp = level[i:i + 9]
            if len(grp) == 1:
                nxt.append(grp[0])
                continue
            c = add("list.collect_geometry", {"merge": B(True)})
            wire(grp[0][0], grp[0][1], c, "list_a")
            for k, (nid, pin) in enumerate(grp[1:]):
                wire(nid, pin, c, f"g{k}")
            nxt.append((c, "geometry"))
        level = nxt
    return level[0]

def tinted_viewport(item, rgb, name):
    """transform.set_color then output.viewport with r=g=b=0 so the
    viewport does not override the mesh color (OBJ/MTL round-trip)."""
    sc = add("transform.set_color",
             {"r": F(rgb[0]), "g": F(rgb[1]), "b": F(rgb[2]), "name": S(name)})
    wire(item[0], item[1], sc, "geometry")
    vp = add("output.viewport",
             {"name": S(name), "layer": S("HarbinOperaR2"),
              "r": I(0), "g": I(0), "b": I(0)})
    wire(sc, "geometry", vp, "geometry")
    return vp

# --- 1) White shells: Grand (west) + Small (east) + entrance ribbon wing ---
WEST = [(-77, 3.5, 34, -3), (-64, 19, 64, 0), (-52, 35, 82, 3),
        (-42, 43, 90, 5), (-34, 44, 92, 6), (-22, 35, 82, 3), (-12, 21, 66, -1)]
EAST = [(18, 21, 66, -1), (28, 25, 74, 0), (46, 29, 80, 3),
        (60, 19, 70, 5), (74, 4, 38, 7)]
WING = [(-66, 3.0, 20, -35), (-54, 8, 26, -36.5), (-42, 11, 28, -35.5),
        (-30, 8, 24, -33), (-18, 3.5, 16, -29)]

west_shell = panel_shell(WEST, BASE_Z)                    # 7 sections
east_shell = panel_shell(EAST, BASE_Z)                    # 5 sections (12 total)
wing_shell = panel_shell(WING, 0.45, u_divs=36, v_divs=20)  # entrance curl

# --- 2) Crystalline glass atrium vault over the saddle ---------------------
GLASS = [(-18, 13, 40, -2), (-10, 20, 52, -2), (-2, 24, 58, -2),
         (6, 26, 60, -2), (14, 24, 58, -1), (22, 20, 52, -1), (30, 13, 40, 0)]
diagrid = panel_diagrid(GLASS, BASE_Z)                    # 7 sections

# --- 3) Sculpted Manchurian ash wood auditorium core -----------------------
# R2.1 QA fix: tuck cleanly inside the diagrid atrium — scale x0.84
# (1.5/1.15/0.8 -> 1.26/0.966/0.672) and shift north/low (Y+3.5, Z-1.8:
# center (2,-21,8.8) -> (2,-17.5,7.0)) so the warm core no longer pokes
# through the south face of the blue glass dome in harbin_r2_hero.png.
WOOD_CENTER = (2, -17.5, 7.0)
sphere = add("subd.sphere", {"center": V3(WOOD_CENTER), "radius": F(11),
                             "level": I(2), "smooth": B(True)})
wood_scaled = add("transform.scale_xyz",
                  {"sx": F(1.26), "sy": F(0.966), "sz": F(0.672),
                   "center": V3(WOOD_CENTER)})
wire(sphere, "geometry", wood_scaled, "geometry")

# --- 4) Stone plinth, monumental stair, perimeter ramp ---------------------
plaza_items = [
    (box(165, 105, 0.45, (0, -1.5, 0.225)), "geometry"),   # lower terrace
    (box(158, 100, 0.90, (0, -1.5, 0.45)), "geometry"),    # main plaza (top=BASE_Z)
]
stair = add("arch.stair_flight",
            {"width": F(40), "rise": F(0.19), "run": F(0.65), "steps": I(12),
             "origin": V3((-10, -53.5, 0.45))})            # rises +Y/+Z to plaza
plaza_items.append((stair, "geometry"))

# Low ramp hugging the east-south contour (parallel to, and just south of,
# the Small Theatre foot; columns land on the plaza / in the east pool).
# R2.1 QA fix: sleeker continuous curved profile (9-station gentle arc,
# narrower/thinner deck, 56-sample sweep) with subtle low white
# glass-balustrade edge curbs swept along both deck edges, replacing the
# raw chunky gray posts (r=0.55 at every station -> slim r=0.30 supports
# at every other station + white curbs merged into the SnowShells bucket).
RAMP = [(80, -47.5, 1.6), (70, -45.8, 3.0), (60, -44.6, 4.9), (50, -44.8, 6.5),
        (40, -44.6, 7.3), (30, -43.4, 7.2), (20, -41.8, 6.0), (10, -40.0, 4.5),
        (4, -38.5, 3.6)]
ramp_curve = nurbs_curve(RAMP, samples=56)
ramp = add("solid.sweep_rect", {"width": F(4.4), "depth": F(0.45), "up": V3((0, 0, 1))})
wire(ramp_curve, "curve", ramp, "curve")
plaza_items.append((ramp, "geometry"))
for (x, y, z) in RAMP[2:-2:2]:
    plaza_items.append((cylinder(0.30, (x, y, BASE_Z), max(1.0, z - BASE_Z - 0.25)), "geometry"))
# Low white glass-balustrade edge curbs: continuous swept strips offset
# +/-2.05 m from the deck centreline (deck half-width 2.2 m), rising
# ~0.65 m above the deck surface; tinted snow-white with the shells.
balustrade_items = []
for side in (-2.05, 2.05):
    curb_pts = [(x, y + side, z + 0.42) for (x, y, z) in RAMP]
    curb_curve = nurbs_curve(curb_pts, samples=56)
    curb = add("solid.sweep_rect",
               {"width": F(0.22), "depth": F(0.8), "up": V3((0, 0, 1))})
    wire(curb_curve, "curve", curb, "curve")
    balustrade_items.append((curb, "geometry"))

# --- 5) Wetland reflection pools -------------------------------------------
pool_items = [
    (box(13, 9, 0.35, (-72.5, -47, BASE_Z + 0.175)), "geometry"),  # west pool
    (box(40, 9, 0.35, (52, -47, BASE_Z + 0.175)), "geometry"),     # east pool
]

# --- 6) Merge buckets, tint, viewport outputs ------------------------------
tinted_viewport(collect_geos(plaza_items), (204, 206, 210), "StonePlinth")
tinted_viewport(collect_geos(pool_items), (62, 96, 128), "ReflectionPools")
tinted_viewport(collect_geos([(west_shell, "geometry"), (east_shell, "geometry"),
                              (wing_shell, "geometry")] + balustrade_items),
                (240, 242, 246), "SnowShells")
tinted_viewport((diagrid, "frames"), (52, 62, 74), "AtriumFrames")
tinted_viewport((diagrid, "glass"), (142, 198, 232), "AtriumGlass")
tinted_viewport((wood_scaled, "geometry"), (192, 134, 78), "WoodCore")

# --- 7) Write blueprint, eval, inspect, render, verify ---------------------
doc = {"version": "1.0", "name": "harbin-opera-r2",
       "description": ("Harbin Opera House R2: continuous snow-white NURBS ribbon "
                       "shells (Grand peak 44m at x=-34, saddle 21m, Small wave 29m "
                       "at x=+46) via list.collect_curves+panel.shell, crystalline "
                       "diagrid glass atrium, scale_xyz wooden core, stone plinth, "
                       "stair flight, reflection pools, contour ramp"),
       "nodes": nodes, "wires": wires}
OUT_DIR.mkdir(parents=True, exist_ok=True)
bp = OUT_DIR / "harbin_r2.blueprint.json"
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

obj = OUT_DIR / "harbin_r2.obj"
step = OUT_DIR / "harbin_r2.step"
run(["eval", str(bp), "--out-obj", str(obj), "--out-step", str(step), "--json"], "eval")

ins = run(["inspect", str(obj), "--sections", "2,12,24,36"], "inspect")

png = OUT_DIR / "harbin_r2_render.png"
run(["render", str(obj), "--out", str(png), "--width", "1400", "--height", "1050",
     "--views", "4view", "--bg", "dark", "--json"], "render 4view")
hero = OUT_DIR / "harbin_r2_hero.png"
run(["render", str(obj), "--out", str(hero), "--width", "1200", "--height", "800",
     "--views", "perspective", "--bg", "light", "--json"], "render hero")

# --- verify artifacts, measure OBJ bbox/triangles, read MTL colors --------
def measure_obj(path):
    mins, maxs, tris, faces = [1e18] * 3, [-1e18] * 3, 0, 0
    for line in path.read_text(encoding="utf-8", errors="ignore").splitlines():
        if line.startswith("v "):
            for i, t in enumerate(line.split()[1:4]):
                v = float(t)
                mins[i] = min(mins[i], v); maxs[i] = max(maxs[i], v)
        elif line.startswith("f "):
            faces += 1
            tris += max(0, len(line.split()) - 3)  # tokens minus 'f' minus 2
    size = [round(maxs[i] - mins[i], 2) for i in range(3)]
    return size, [round((mins[i] + maxs[i]) / 2, 2) for i in range(3)], tris, faces

def measure_mtl(path):
    kd = []
    if path.exists():
        for line in path.read_text(encoding="utf-8", errors="ignore").splitlines():
            if line.startswith("Kd "):
                kd.append([round(float(t) * 255) for t in line.split()[1:4]])
    return kd

ok = True
for f in (obj, step, png, hero, OUT_DIR / "harbin_r2.mtl"):
    if f.exists() and f.stat().st_size > 0:
        print(f"OK {f.name} {f.stat().st_size} bytes")
    else:
        print(f"MISSING/EMPTY {f.name}"); ok = False

bbox_size, bbox_center, tri_count, face_count = measure_obj(obj)
kd_list = measure_mtl(OUT_DIR / "harbin_r2.mtl")
print(f"OBJ bbox size={bbox_size} center={bbox_center} faces={face_count} tris={tri_count}")
print(f"MTL Kd colors: {kd_list}")
print("INSPECT head:\n" + ins[:600])

# --- gap report -------------------------------------------------------------
expected_kd = {(240, 242, 246), (52, 62, 74), (142, 198, 232),
               (192, 134, 78), (204, 206, 210), (62, 96, 128)}
kd_hit = sorted({tuple(k) for k in kd_list} & expected_kd)
report = f"""# 哈尔滨大剧院 Round 2 — 与 Round 1 对比差距报告

构建产物：`build_harbin.py`（Round 2）、`harbin_r2.blueprint.json`、
`harbin_r2.obj` / `.mtl` / `.step`、`harbin_r2_render.png`（4view/dark）、
`harbin_r2_hero.png`（perspective/light）、本文件 `gap_report_r2.md`。

## 实测规模（Round 2）

| 指标 | Round 1 | Round 2 |
|---|---|---|
| Blueprint 节点 | 805 | {len(nodes)} |
| Wire | 824 | {len(wires)} |
| 三角面 | 7 680 | {tri_count} |
| Mesh / 输出对象 | 7 | 6（StonePlinth / ReflectionPools / SnowShells / AtriumFrames / AtriumGlass / WoodCore）|
| 总 bbox (m) | 160 × 108 × 56.36 | {bbox_size[0]:g} × {bbox_size[1]:g} × {bbox_size[2]:g}（中心 {bbox_center}）|
| 大剧院峰高 | 56 m（陡峭帐篷感）| 44 m（低伏雪丘带，截面脊点 x=-34）|
| 小剧院峰高 | 34 m | 29 m（x=+46 波峰）|
| 中庭 | 31 m 玻璃山丘 + 手工 beam 网格 | 26 m diagrid 穿晶玻璃拱（x=-18..30）|

节点类型分布（R2）：{json.dumps(kind_counts, ensure_ascii=False, sort_keys=True)}

MTL 中命中的目标 Kd 颜色（共 {len(kd_list)} 条 Kd 行）：{kd_list}
目标色命中：{sorted(kd_hit)}
（雪白 [240,242,246] / 钢框 [52,62,74] / 冰蓝玻璃 [142,198,232] /
曼彻斯特白蜡木 [192,134,78] / 石材 [204,206,210] / 水面 [62,96,128]）

## Round 2 相对 Round 1 的改进

1. **真连续 NURBS 增厚壳**：12 条不对称拱截面 `curve.nurbs_points`
   （南坡占宽 57.5%、北坡 42.5%，半椭圆 (1-s²)^0.5 雪丘剖面）经
   `list.collect_curves` 汇入 `panel.shell`（thickness=1.6、u=44、v=28），
   取代 R1 的链式 `solid.loft_sections` 分段放样——无段间接缝、无折面感，
   壳体为带裙边的闭合增厚实体。西壳（7 截面，峰 44 m 于 x=-34）与东壳
   （5 截面，波峰 29 m 于 x=+46）在中央 21 m 鞍部以玻璃拱桥接。
2. **雨篷式卷曲入口翼带**：新增第三条 `panel.shell` 飘带（x -66..-18，
   峰 11 m）沿西南脚卷曲，抱住大剧院正立面入口广场，形成前景层叠。
3. **参数化网格玻璃中庭**：7 条 NURBS 截面 → `panel.diagrid`
   （18×12、strut 0.28×0.42、inset_glass），取代 R1 约 300 根 Python
   采样 beam；框架与玻璃分输出上色。
4. **颜色真回路**：全部 6 个输出桶用 `transform.set_color` 上色后接
   r=g=b=0 的 `output.viewport`（不覆盖 mesh.color），OBJ/MTL 保留
   精确 Kd——修复 R1「渲染成鼠尾草绿」问题。
5. **木核雕塑体**：`subd.sphere` 经 `transform.scale_xyz`
   (1.26, 0.966, 0.672) 非均匀拉伸为流线型木质大厅体量，取代 R1 的
   `transform.scale` 链。R2.1 起 ×0.84 收紧并北移下沉（见下「R2.1」节）。
6. **节点经济性**：`list.collect_geometry`（merge=true）分块收集取代
   R1 的 transform.merge 二叉树与整体 scale slider 链；节点 805 → {len(nodes)}，
   wire 824 → {len(wires)}，蓝图可读性大幅提升。
7. **地景与坡道**：165×105 m 石基、中央 `arch.stair_flight` 大台阶、
   东西两处反射水池；沿东-南壳脚等高线的低伏坡道为 9 站连续缓弧
   `solid.sweep_rect` 扫掠带（宽 4.4 m、厚 0.45 m、56 采样）加双侧
   白色玻璃栏杆 curb 与细落地柱，不再中悬挑出。

## 仍存的差距 / 边角案例

- **无布尔/修剪**：壳与玻璃拱仍靠互相嵌入衔接（玻璃端部没入西/东壳
  鞍口），交线为非流形相交；STEP 为镶嵌实体拼合而非单一修剪 B-Rep。
  R2.1 后木核已整体收于玻璃拱内，不再穿出南坡面。
- **玻璃不透明**：`transform.set_color` 无 alpha/折射，render 中玻璃
  面板为不透明冰蓝，木核在玻璃后为遮挡而非透视可见。
- **放样参数化**：`NurbsSurface::loft` 按截面序号等距插值而非弧长，
  截面间距不均处（东端 x 60→74）曲面参数速度变化，仍可接受；
  `panel.shell` 的 degree_v 输入实际被忽略（内部按截面数定次）。
- **壳脚收口**：增厚壳裙边在坡脚没入广场板 0.9 m 处，属视觉收口；
  入口翼带北缘钻入西壳南坡下部（设计意图为卷曲交叠），近景可见
  相交线。
- **坡道栏杆**：R2.1 已加双侧低矮白色栏杆 curb（连续扫掠、无竖杆），
  细柱 r=0.30 隔站支撑；如需通透玻璃栏板可把 curb 改为带 alpha 的
  独立玻璃桶。
- **阴影/材质**：render 仍为 Studio Crease-Edge 着色，金属度/粗糙度
  无输入；铝板与钢材仅靠 Kd 区分。

## R2.1 Visual QA Note

Round 2 hero 渲染（`harbin_r2_hero.png`）目检后两处手术式修正：

1. **木核收紧入庭**：暖色曼彻斯特白蜡木核不再刺穿南侧蓝色 diagrid
   玻璃面——`transform.scale_xyz` ×0.84（1.5/1.15/0.8 → 1.26/0.966/0.672），
   中心北移下沉 Y+3.5 m、Z−1.8 m（(2,−21,8.8) → (2,−17.5,7.0)），
   完整收于高耸的中庭拱内。
2. **南向坡道精修**：9 站连续缓弧 NURBS 扫掠（56 采样）窄薄甲板
   （宽 4.4 m、厚 0.45 m）；双侧新增低矮白色玻璃栏杆 curb（沿甲板
   边缘连续扫掠条、随雪白壳桶上色），原粗灰柱（r=0.55、每站一根）
   改为细柱（r=0.30、隔站支撑），与 MAD 雪丘语言衔接。
3. 重跑 `py examples/harbin-opera/build_harbin.py`（退出码 0），
   更新 `harbin_r2_render.png` 与 `harbin_r2_hero.png`。

## 复现

```
py examples/harbin-opera/build_harbin.py
```
脚本内依次调用 `target\\debug\\openrhino.exe eval / inspect / render`
并自检产物、OBJ bbox/面数与 MTL 颜色，退出码 0 为成功。
"""
(OUT_DIR / "gap_report_r2.md").write_text(report, encoding="utf-8")
print(f"OK gap_report_r2.md written ({len(report)} chars)")

if not ok:
    sys.exit(1)
print(f"DONE harbin_r2 nodes={len(nodes)} tris={tri_count} bbox={bbox_size}")

"""Parametric Unité d'Habitation, Marseille (Le Corbusier, 1952) — ~135x24x56 m. R2.

Built exclusively with OpenRhino Blueprint nodes via target\\debug\\openrhino.exe:
arch.tapered_piloti, arch.box_frame, arch.window_bay, arch.wall_openings,
arch.stair_flight, list.array_2d, list.collect_geometry, transform.set_color,
transform.color_pattern, material.pbr
(+ solid.box/cylinder/sphere, solid.loft_sections, panel.shell for the roof).

R2 upgrades over R1:
- Translucent glazed 7th-8th floor Rue Intérieure (shopping street) AND duplex
  apartment glazing behind the recessed brise-soleil loggias through
  material.pbr (r=132, g=182, b=208, opacity=0.46, roughness=0.08,
  metalness=0.10), so interior slabs/corridor depth show through.
- Béton brut PBR on the raw-concrete families (pilotis, loggia frames, decks,
  roof terrace/vault/chimneys): roughness=0.85, metalness=0.0, opacity=1.0.
- Glossy rooftop reflection/wading pool through material.pbr
  (opacity=0.82, roughness=0.06, metalness=0.0).
- Polychrome loggia panels via ONE panel array + transform.color_pattern per
  facade band (4-color Le Corbusier palette) instead of R1's 16 offset arrays.

Every replicated element (36 pilotis, 980 loggia bays, 980 interior windows,
980 polychrome panels, ...) is ONE source node + ONE list.array_2d node.
This script never writes OBJ geometry itself; it writes the blueprint JSON
and shells out to openrhino.exe eval / inspect / render.

Key evaluator facts this relies on (crates/openrhino-blueprint):
- list.array_2d translates by (ix*step_x, iy*step_y, iy*step_z): a vertical
  facade stack is count_y + step_z (step_y=0); a plan grid is step_z=0.
- output.viewport overrides mesh color only when r/g/b are non-zero, so its
  r/g/b params are omitted here to preserve transform.set_color tints.
- Merged geometry keeps the first mesh's color (merge_two), so each color
  gets its own array -> set_color -> viewport chain.
- arch.box_frame's back wall sits on the +Y face: correct for the south
  (-Y) facade; the north facade uses back_wall=False against the inner core.
- arch.wall_openings builds along +X only; end gables are rotated with
  transform.rotate_z (+90 deg east, -90 deg west) about the wall origin.

Usage (repo root):  py examples/unite-habitation/build_unite.py
Outputs in examples/unite-habitation/: unite.blueprint.json, unite.obj/.mtl,
unite.step, unite_render.png (1400x1050 4view dark), unite_hero.png
(1200x800 perspective light), unite_r2_hero.png (1280x960 4view light shaded),
unite_r2_persp.png (1280x960 perspective light shaded), unite_r2_arctic.png
(1280x960 perspective light arctic), gap_report.md.
"""
import collections
import json
import math
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "examples" / "unite-habitation"
EXE = ROOT / "target" / "debug" / "openrhino.exe"

# ---------------------------------------------------------------- constants
CONCRETE = (196, 193, 186)
CONCRETE_DARK = (178, 175, 168)
CONCRETE_PALE = (208, 205, 198)
CORE_SHADOW = (88, 86, 82)
FRAME = (62, 66, 72)
# R2 PBR glazing (material.pbr): street + duplex loggia glass
GLASS_PBR_RGB = (132, 182, 208)
GLASS_OPACITY = 0.46
GLASS_ROUGHNESS = 0.08
GLASS_METALNESS = 0.10
GLASS = GLASS_PBR_RGB
GLASS_STREET = GLASS_PBR_RGB
# R2 glossy rooftop reflection / wading pool water (material.pbr)
POOL_OPACITY = 0.82
POOL_ROUGHNESS = 0.06
POOL_METALNESS = 0.0
# R2 béton brut (material.pbr): matte raw concrete
CONCRETE_OPACITY = 1.0
CONCRETE_ROUGHNESS = 0.85
CONCRETE_METALNESS = 0.0
LAWN = (120, 144, 110)
FORECOURT = (178, 180, 176)
POOL_BLUE = (84, 146, 188)
TRACK = (168, 102, 86)
HEDGE = (86, 110, 92)
TRUNK = (110, 92, 74)
CANOPY = (96, 128, 98)
POLYCHROME = [
    ("Vermilion", (204, 62, 52)),
    ("Cadmium", (226, 182, 52)),
    ("Ultramarine", (46, 98, 168)),
    ("Emerald", (58, 138, 88)),
]

LENGTH = 135.0
BAY_X0 = -63.75          # first bay centre
BAY_DX = 3.75            # bay pitch
BAY_N = 35
FLOOR_PITCH = 2.7
BAY_H = 2.6
LOWER_Z, UPPER_Z = 8.5, 32.7
BAND_FLOORS = 7
PILOTI_X0, PILOTI_DX, PILOTI_N = -62.05, 7.3, 18

# ---------------------------------------------------------------- blueprint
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


def F(v): return {"kind": "Float", "value": float(v)}
def I(v): return {"kind": "Int", "value": int(v)}
def S(v): return {"kind": "String", "value": v}
def B(v): return {"kind": "Bool", "value": bool(v)}
def V3(p): return {"kind": "Vec3", "value": {"x": float(p[0]), "y": float(p[1]), "z": float(p[2])}}


def pts_json(pts):
    return S(json.dumps([[round(float(c), 4) for c in p] for p in pts]))


def set_color(geo, rgb, name, from_pin="geometry"):
    n = add("transform.set_color",
            {"r": F(rgb[0]), "g": F(rgb[1]), "b": F(rgb[2]), "name": S(name)})
    wire(geo, from_pin, n, "geometry")
    return n


def pbr(geo, rgb, name, opacity=1.0, roughness=0.85, metalness=0.0,
        from_pin="geometry"):
    """material.pbr: sets RGB (all >= 0) plus opacity/roughness/metalness."""
    n = add("material.pbr",
            {"r": F(rgb[0]), "g": F(rgb[1]), "b": F(rgb[2]),
             "opacity": F(opacity), "roughness": F(roughness),
             "metalness": F(metalness), "name": S(name)})
    wire(geo, from_pin, n, "geometry")
    return n


def color_pattern(list_geo, palette, stride=1):
    """transform.color_pattern over an array_2d `list` output."""
    csv = ";".join(f"{r},{g},{b}" for (r, g, b) in palette)
    n = add("transform.color_pattern",
            {"palette_csv": S(csv), "stride": I(stride)})
    wire(list_geo, "list", n, "list")
    return n


def viewport(name, geo, from_pin="geometry"):
    """No r/g/b params: viewport only overrides color when non-zero, which
    would clobber the transform.set_color tint upstream."""
    n = add("output.viewport", {"name": S(name), "layer": S("UniteHabitation")})
    wire(geo, from_pin, n, "geometry")
    return n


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
    return level[0] if level else add("solid.box", {"width": F(0.1), "depth": F(0.1),
                                                     "height": F(0.1),
                                                     "center": V3((0, 0, -10))})


def emit(name, geos, rgb, opacity=None, roughness=None, metalness=0.0):
    """Merge a uniform-color bucket, tint it, send it to its own viewport.

    With `roughness` given, the tint goes through material.pbr (with the
    given opacity/metalness) instead of transform.set_color, so the PBR
    fields land on the final merged mesh and survive output.viewport.
    """
    g = merge_tree(list(geos)) if isinstance(geos, (list, tuple)) else geos
    if roughness is None:
        viewport(name, set_color(g, rgb, name))
    else:
        viewport(name, pbr(g, rgb, name,
                           opacity=1.0 if opacity is None else opacity,
                           roughness=roughness, metalness=metalness))


def emit_concrete(name, geos, rgb):
    """Béton brut PBR bucket: matte raw concrete."""
    emit(name, geos, rgb, opacity=CONCRETE_OPACITY,
         roughness=CONCRETE_ROUGHNESS, metalness=CONCRETE_METALNESS)


def emit_glass(name, geos):
    """Translucent glazing PBR bucket (street + duplex loggia glass)."""
    emit(name, geos, GLASS_PBR_RGB, opacity=GLASS_OPACITY,
         roughness=GLASS_ROUGHNESS, metalness=GLASS_METALNESS)


def box(wd, dp, ht, c):
    return add("solid.box", {"width": F(wd), "depth": F(dp), "height": F(ht),
                             "center": V3(c)})


def array2d(src_geo, count_x, count_y, step_x, step_y=0.0, step_z=0.0,
            src_pin="geometry", merge=True):
    n = add("list.array_2d", {"count_x": I(count_x), "count_y": I(count_y),
                              "step_x": F(step_x), "step_y": F(step_y),
                              "step_z": F(step_z), "merge": B(merge)})
    wire(src_geo, src_pin, n, "geometry")
    return n


def rotate180(node, origin, pin="geometry"):
    """Flip a window bay 180 deg about its own origin (north-facade facing)."""
    n = add("transform.rotate_z", {"angle_deg": F(180.0), "center": V3(origin)})
    wire(node, pin, n, "geometry")
    return n


def oriented_pair(node, origin, flip):
    """Return (frame_node, frame_pin, glass_node, glass_pin) for a window bay.

    South facade bays already face -Y (glass on the +Y rear). North facade
    bays need a 180 deg turn about their origin so the glass rear sits
    inward, against the core, instead of against the outer face.
    """
    if flip:
        return (rotate180(node, origin, "frame"), "geometry",
                rotate180(node, origin, "glass"), "geometry")
    return (node, "frame", node, "glass")


def collect(list_geo):
    """list.collect_geometry around an array_2d list (merge=False: the list
    itself, with per-mesh colors/names, is what the viewport receives)."""
    n = add("list.collect_geometry", {"merge": B(False)})
    wire(list_geo, "list", n, "list_a")
    return n


# ============================================================ site plinth
emit("SiteLawn", [box(170, 70, 0.4, (0, 0, 0.2))], LAWN)
emit("Forecourt", [box(150, 18, 0.55, (0, -18, 0.275)),
                   box(150, 10, 0.5, (0, 17, 0.25))], FORECOURT)

hedge_src = box(5, 1.1, 0.9, (-60, -15.5, 0.95))
emit("Hedges", set_color(array2d(hedge_src, 9, 1, 15.0), HEDGE, "Hedges"), HEDGE)

tree_positions = [(-72, -24), (72, -24), (-72, 24), (72, 24), (0, 27), (-44, -28), (44, -28)]
trunks, canopies = [], []
for (tx, ty) in tree_positions:
    trunks.append(add("solid.cylinder", {"radius": F(0.18), "height": F(2.6),
                                         "segments": I(10), "base": V3((tx, ty, 0.4))}))
    canopies.append(add("solid.sphere", {"radius": F(2.3), "segments": I(12),
                                         "center": V3((tx, ty, 4.6))}))
emit("TreeTrunks", trunks, TRUNK)
emit("TreeCanopies", canopies, CANOPY)

# ============================================================ pilotis + deck
# R4b fix 1: pilotis terminate at z = 6.6, cleanly beneath the deck ribs
# (z 6.6..7.2) that carry the transfer deck (z 7.2..8.5).
piloti = add("arch.tapered_piloti",
             {"bottom_w": F(1.4), "bottom_d": F(2.6), "top_w": F(2.4),
              "top_d": F(4.2), "height": F(6.6),
              "origin": V3((PILOTI_X0, -8, 0))})
piloti_t = pbr(piloti, CONCRETE, "Pilotis", opacity=CONCRETE_OPACITY,
               roughness=CONCRETE_ROUGHNESS, metalness=CONCRETE_METALNESS)
# twin rows of 18: second axis is plan-Y (step_z = 0); PBR survives array_2d
viewport("Pilotis", array2d(piloti_t, PILOTI_N, 2, PILOTI_DX, step_y=16.0))

rib_src = box(0.7, 23.5, 0.6, (PILOTI_X0, 0, 6.9))
emit_concrete("DeckRibs", array2d(rib_src, PILOTI_N, 1, PILOTI_DX), CONCRETE_DARK)

# R4b fix 1+2: transfer deck z 7.2..8.5; lobby core depth 11.0 (y +-5.5,
# centre 0.1) rising 0.4..7.2; stair landing seated on the deck top band
# (y -13.65..-12.25, z 7.20..8.50) flush against the south deck face.
emit_concrete("TransferDeckAndLobby", [
    box(132.6, 24.5, 1.3, (0, 0, 7.85)),               # artificial ground slab
    box(44, 11.0, 6.8, (0, 0.1, 3.8)),                 # lobby core behind wall
    box(6, 1.4, 1.3, (0, -12.95, 7.85)),               # stair landing
], CONCRETE)

# lobby south wall with punched doors/windows (wall along +X at y=-5.6)
lobby_open = []
for dx in (3, 11, 19, 27, 35):
    lobby_open.append(f"{dx},0,2.2,3.4")
for dx in (6.5, 14.5, 22.5, 30.5, 38.5):
    lobby_open.append(f"{dx},2.6,3.0,2.0")
lobby_wall = add("arch.wall_openings",
                 {"length": F(44), "thickness": F(0.4), "height": F(6.8),
                  "openings_csv": S(";".join(lobby_open)),
                  "origin": V3((-22, -5.6, 0.4))})
emit_concrete("LobbyWall", lobby_wall, (186, 180, 170))

# grand exterior stair up to the transfer deck (rises along +Y and +Z):
# starts on the forecourt top (z = 0.55) and its last riser tops out at
# z = 8.50, y = -13.65, met by the landing above.
stair = add("arch.stair_flight",
            {"width": F(5), "rise": F(0.2484375), "run": F(0.35), "steps": I(32),
             "origin": V3((-2.5, -24.85, 0.55))})
emit_concrete("GrandStair", stair, CONCRETE_DARK)

# ============================================================ residential slab
# R4b fix 3: core depth 19.6 (y = +-9.8) closes the back of the North loggias.
emit("InnerCore", [box(128, 19.6, 43, (0, 0, 30.0))], CORE_SHADOW)

gable_open = []
for gx in (1.5, 4.7, 7.9, 11.1, 14.3, 17.1):
    for gz in (1.2, 6.6, 12.0, 17.4, 22.8, 28.2, 33.6, 39.0):
        gable_open.append(f"{gx},{gz},1.5,2.0")
gable_csv = S(";".join(gable_open))


def gable(origin, angle, name):
    w = add("arch.wall_openings",
            {"length": F(19.6), "thickness": F(0.6), "height": F(43),
             "openings_csv": gable_csv, "origin": V3(origin)})
    r = add("transform.rotate_z", {"angle_deg": F(angle), "center": V3(origin)})
    wire(w, "geometry", r, "geometry")
    emit_concrete(name, r, CONCRETE)


gable((66.0, -9.8, 8.5), 90, "GableEast")    # local +X -> world +Y
gable((-66.0, 9.8, 8.5), -90, "GableWest")   # local +X -> world -Y

# ---- loggia facade bands + street band, both long facades -----------------
for side, sy in (("South", -1), ("North", 1)):
    back_wall = sy < 0     # box_frame back wall is on its +Y face (south ok)
    flip = sy > 0          # R4b fix 3: north bays turn 180 deg to face inward
    for band, z0 in (("Lower", LOWER_Z), ("Upper", UPPER_Z)):
        bay = add("arch.box_frame",
                  {"width": F(3.6), "depth": F(2.2), "height": F(BAY_H),
                   "wall_t": F(0.15), "slab_t": F(0.25), "back_wall": B(back_wall),
                   "origin": V3((BAY_X0, sy * 10.9, z0))})
        emit_concrete(f"Loggia{side}{band}",
                      array2d(bay, BAY_N, BAND_FLOORS, BAY_DX, step_z=FLOOR_PITCH),
                      CONCRETE)

        # glazed door/window inside every loggia, against the back wall
        win_origin = (BAY_X0 + 0.55, sy * 10.12, z0 + 0.45)
        win = add("arch.window_bay",
                  {"width": F(1.9), "height": F(1.5), "recess_depth": F(0.25),
                   "frame_w": F(0.09), "cols": I(2), "rows": I(1),
                   "mullion_w": F(0.05),
                   "origin": V3(win_origin)})
        f_node, f_pin, g_node, g_pin = oriented_pair(win, win_origin, flip)
        emit(f"LoggiaGlassFrame{side}{band}",
             set_color(array2d(f_node, BAY_N, BAND_FLOORS, BAY_DX,
                               step_z=FLOOR_PITCH, src_pin=f_pin),
                       FRAME, f"LoggiaGlassFrame{side}{band}"), FRAME)
        # R2: duplex apartment glazing behind brise-soleil -> translucent PBR
        emit_glass(f"LoggiaGlass{side}{band}",
                   array2d(g_node, BAY_N, BAND_FLOORS, BAY_DX,
                           step_z=FLOOR_PITCH, src_pin=g_pin))

        # R2: polychrome panels = ONE panel array + transform.color_pattern
        # (was 4 offset arrays/color per band in R1). Palette cycles by flat
        # list index; 35 bays/floor shifts each floor by 35%4=3 bays vs R1's
        # column-aligned rhythm. North uses the reversed palette (R1 parity).
        # Panels keep matte concrete PBR (roughness 0.85) under the pattern.
        panel = box(1.1, 0.12, 2.1, (BAY_X0 - 0.95, sy * 10.02, z0 + 1.3))
        panel_p = pbr(panel, POLYCHROME[0][1], f"AccentPanels{side}{band}",
                      opacity=CONCRETE_OPACITY, roughness=CONCRETE_ROUGHNESS,
                      metalness=CONCRETE_METALNESS)
        panel_arr = array2d(panel_p, BAY_N, BAND_FLOORS, BAY_DX,
                            step_z=FLOOR_PITCH, merge=False)
        palette = [rgb for _, rgb in POLYCHROME]
        if sy > 0:
            palette = palette[::-1]
        pattern = color_pattern(panel_arr, palette, stride=1)
        viewport(f"AccentPanels{side}{band}", collect(pattern), from_pin="list")

    # 7th-8th floor internal shopping street: continuous glazed band
    # R4b fix 3: sill at z = 27.70 (sits on the lower fascia) rising 4.60 to
    # exactly 32.30 where the upper fascia starts; north bay turned 180 deg.
    street_origin = (BAY_X0, sy * 10.6, 27.70)
    street = add("arch.window_bay",
                 {"width": F(3.5), "height": F(4.6), "recess_depth": F(1.6),
                  "frame_w": F(0.14), "cols": I(3), "rows": I(2),
                  "mullion_w": F(0.07),
                  "origin": V3(street_origin)})
    sf_node, sf_pin, sg_node, sg_pin = oriented_pair(street, street_origin, flip)
    emit(f"StreetFrame{side}",
         set_color(array2d(sf_node, BAY_N, 1, BAY_DX, src_pin=sf_pin),
                   FRAME, f"StreetFrame{side}"), FRAME)
    # R2: 7th-8th floor Rue Intérieure glass -> translucent PBR (opacity 0.46)
    emit_glass(f"StreetGlass{side}",
               array2d(sg_node, BAY_N, 1, BAY_DX, src_pin=sg_pin))
    # R4b fix 3: fascia strips bracket the band without crossing it
    # (lower 27.30..27.70, upper 32.30..32.70).
    emit_concrete(f"StreetFascia{side}", [
        box(131.4, 0.4, 0.40, (0, sy * 11.6, 27.50)),
        box(131.4, 0.4, 0.40, (0, sy * 11.6, 32.50)),
    ], CONCRETE_DARK)

# ============================================================ stair/elevator tower (east)
# R4b fix 4: tower x = 66.3..69.5 abuts the east gable outer face (66.30).
emit_concrete("Tower", [
    box(3.2, 7.6, 57, (67.9, 0, 28.5)),                # z 0..57
    box(3.8, 8.2, 0.6, (67.9, 0, 57.3)),               # cap
], CONCRETE_DARK)
# R4b fix 4: fins seated flush on the tower face x = 69.5 (centre 69.675)
fin_src = box(0.35, 0.18, 46, (69.675, -3.6, 31))
emit_concrete("TowerFins", array2d(fin_src, 1, 9, 0.0, step_y=0.9), (160, 156, 148))
# R4b fix 4: glass plane flush with the tower south face at y = -3.80
twin = add("arch.window_bay",
           {"width": F(2.0), "height": F(2.2), "recess_depth": F(0.3),
            "frame_w": F(0.1), "cols": I(1), "rows": I(1), "mullion_w": F(0.06),
            "origin": V3((67.9, -3.95, 10))})
emit("TowerGlassFrame", set_color(array2d(twin, 1, 14, 0.0, step_z=3.5, src_pin="frame"),
                                  FRAME, "TowerGlassFrame"), FRAME)
emit_glass("TowerGlass", array2d(twin, 1, 14, 0.0, step_z=3.5, src_pin="glass"))

# ============================================================ roof terrace
emit_concrete("RoofTerrace", [
    box(132.6, 24.5, 0.6, (0, 0, 51.8)),               # roof deck, top z=52.1
    box(132.6, 0.5, 1.0, (0, -12.0, 52.6)),            # stepped parapet, tier 1
    box(132.6, 0.5, 1.0, (0, 12.0, 52.6)),
    box(0.5, 23.5, 1.0, (-66.05, 0, 52.6)),            # R4b fix 4: x = +-66.05
    box(0.5, 23.5, 1.0, (66.05, 0, 52.6)),             # R4b fix 5: depth 23.5
    box(132, 0.4, 0.5, (0, -12.0, 53.35)),             # tier 2
    box(132, 0.4, 0.5, (0, 12.0, 53.35)),
    box(28, 0.5, 3.2, (-42, -7.25, 53.7)),             # nursery/gymnasium walls
    box(28, 0.5, 3.2, (-42, 7.25, 53.7)),
    box(0.5, 14.0, 3.2, (-56, 0, 53.7)),               # R4b fix 5: y = +-7.0
    box(0.6, 0.6, 3.2, (-28, -7, 53.7)),                # open east colonnade
    box(0.6, 0.6, 3.2, (-28, 7, 53.7)),
    box(18, 0.6, 3.2, (17, 10.5, 53.7)),               # open-air theatre back wall
    box(18, 1.6, 1.5, (17, 5.5, 52.85)),               # theatre bench steps
    box(18, 1.6, 1.0, (17, 3.9, 52.6)),
    box(18, 1.6, 0.5, (17, 2.3, 52.35)),
], CONCRETE)
# R4b fix 7: wading-pool rim = 4 non-overlapping perimeter curbs (0.6 m wide)
# around a 19.0 x 8.5 m footprint, z 52.10..52.65, on a thin basin floor.
POOL_CX, POOL_CY, POOL_W, POOL_D, RIM = 44.0, 0.0, 19.0, 8.5, 0.6
rim_hi_z, rim_lo_z = 52.65, 52.10
emit_concrete("WadingPoolRim", [
    # basin floor: 19.0 x 8.5, z 52.10..52.20
    box(POOL_W, POOL_D, 0.10, (POOL_CX, POOL_CY, 52.15)),
    # south / north curbs span the full width
    box(POOL_W, RIM, rim_hi_z - rim_lo_z,
        (POOL_CX, POOL_CY - (POOL_D - RIM) / 2, (rim_hi_z + rim_lo_z) / 2)),
    box(POOL_W, RIM, rim_hi_z - rim_lo_z,
        (POOL_CX, POOL_CY + (POOL_D - RIM) / 2, (rim_hi_z + rim_lo_z) / 2)),
    # east / west curbs fit between them
    box(RIM, POOL_D - 2 * RIM, rim_hi_z - rim_lo_z,
        (POOL_CX - (POOL_W - RIM) / 2, POOL_CY, (rim_hi_z + rim_lo_z) / 2)),
    box(RIM, POOL_D - 2 * RIM, rim_hi_z - rim_lo_z,
        (POOL_CX + (POOL_W - RIM) / 2, POOL_CY, (rim_hi_z + rim_lo_z) / 2)),
], CONCRETE)
emit("RunningTrack", [box(118, 2.6, 0.12, (0, -9.6, 52.16)),
                      box(118, 2.6, 0.12, (0, 9.6, 52.16))], TRACK)
# R4b fix 7: water seats inside the basin, 13 cm below the rim top.
emit("WadingPool", [box(17.8, 7.3, 0.32, (POOL_CX, POOL_CY, 52.36))],
     POOL_BLUE,
     opacity=POOL_OPACITY, roughness=POOL_ROUGHNESS, metalness=POOL_METALNESS)

# gymnasium barrel vault: panel.shell lofted from arc sections
# R4b fix 5: springline raised to z = 55.55 so the 0.5 m thickened soffit
# lands on the wall tops at z = 55.30 instead of sinking into them.
vault_secs = []
for vx in (-56, -47, -38, -28):
    pts = []
    for i in range(11):
        yv = -7.5 + 1.5 * i
        pts.append((vx, yv, 55.55 + 3.3 * math.cos(math.pi * yv / 15.0)))
    vault_secs.append(add("curve.polyline",
                          {"points_json": pts_json(pts), "closed": B(False)}))
cc = add("list.collect_curves", {})
for i, sid in enumerate(vault_secs):
    wire(sid, "curve", cc, f"c{i}")
shell = add("panel.shell", {"thickness": F(0.5), "u_divs": I(28), "v_divs": I(12),
                            "degree_v": I(3)})
wire(cc, "curves", shell, "curves")
emit_concrete("GymnasiumVault", shell, CONCRETE_PALE)

# pavilion south glazing
# R4b fix 6: the solid south gymnasium wall becomes a punched wall with the
# exact 7 openings that seat the pavilion glazing.
gym_open = ";".join(f"{0.7 + 3.9 * i},0.5,3.2,2.2" for i in range(7))
gym_wall = add("arch.wall_openings",
               {"length": F(28), "thickness": F(0.5), "height": F(3.2),
                "openings_csv": S(gym_open),
                "origin": V3((-56, -7.25, 52.1))})
emit_concrete("GymnasiumSouthWall", gym_wall, CONCRETE)

pwin = add("arch.window_bay",
           {"width": F(3.2), "height": F(2.2), "recess_depth": F(0.3),
            "frame_w": F(0.1), "cols": I(2), "rows": I(1), "mullion_w": F(0.06),
            "origin": V3((-53.7, -7.25, 52.6))})
emit("PavilionGlassFrame", set_color(array2d(pwin, 7, 1, 3.9, src_pin="frame"),
                                     FRAME, "PavilionGlassFrame"), FRAME)
emit_glass("PavilionGlass", array2d(pwin, 7, 1, 3.9, src_pin="glass"))

# twin flared boat chimneys: chained solid.loft_sections over circle sections
def chimney(cx, cy):
    profile = [(52.1, 1.2), (54.2, 1.9), (56.6, 2.7), (58.8, 3.1), (60.8, 2.7)]
    secs = [add("curve.circle", {"center": V3((cx, cy, z)), "radius": F(r),
                                 "segments": I(20)}) for (z, r) in profile]
    out = []
    for grp in ((0, 1, 2, 3), (3, 4)):
        lf = add("solid.loft_sections", {"cap": B(True)})
        for pin, si in zip(["a", "b", "c", "d"], grp):
            wire(secs[si], "curve", lf, pin)
        out.append(lf)
    return out


emit_concrete("VentChimneys", chimney(-18, 0) + chimney(60, 0), (198, 195, 188))

# demonstration of the list path: collect the pilotis array list (per-mesh
# colors preserved) into a collect_geometry node feeding nothing visible is
# wasteful; instead the hedge array goes through collect -> viewport list.
hedge2_src = box(5, 1.1, 0.9, (-60, 15.5, 0.95))
hedge_arr = add("list.array_2d", {"count_x": I(9), "count_y": I(1),
                                  "step_x": F(15.0), "step_y": F(0.0),
                                  "step_z": F(0.0), "merge": B(False)})
wire(set_color(hedge2_src, HEDGE, "HedgeNorth"), "geometry", hedge_arr, "geometry")
hc = collect(hedge_arr)
viewport("HedgesNorth", hc, from_pin="list")

# ============================================================ write + run
OUT.mkdir(parents=True, exist_ok=True)
doc = {"version": "1.0", "name": "unite-habitation",
       "description": ("Parametric Unité d'Habitation Marseille 1952 R2: 36 tapered "
                       "pilotis, transfer deck, 14 loggia bands + translucent glazed "
                       "shopping street (material.pbr opacity=0.46) on both facades, "
                       "polychrome panels via transform.color_pattern, béton brut PBR "
                       "(roughness=0.85), glossy rooftop pool (opacity=0.82, "
                       "roughness=0.06), roof terrace with twin lofted chimneys and "
                       "barrel-vault gymnasium"),
       "nodes": nodes, "wires": wires}
bp = OUT / "unite.blueprint.json"
bp.write_text(json.dumps(doc), encoding="utf-8")
kinds = collections.Counter(n["kind"] for n in nodes)
print(f"blueprint: {bp} nodes={len(nodes)} wires={len(wires)}")
print("kinds:", dict(kinds.most_common()))


def run(args, label):
    p = subprocess.run([str(EXE)] + args, capture_output=True, text=True)
    print(f"--- {label} rc={p.returncode}")
    print((p.stdout or "")[:2000])
    if p.returncode != 0:
        print((p.stderr or "")[:2400])
        raise SystemExit(f"{label} failed rc={p.returncode}")
    return p.stdout or ""


obj, step = OUT / "unite.obj", OUT / "unite.step"
ev = run(["eval", str(bp), "--out-obj", str(obj), "--out-step", str(step), "--json"], "eval")
try:
    d = json.loads(ev)
    diags = d.get("diagnostics") or d.get("warnings") or []
    print(f"EVAL meshes={d.get('mesh_count')} tris={d.get('triangle_count')} "
          f"diagnostics={len(diags) if isinstance(diags, list) else diags}")
    for dg in (diags if isinstance(diags, list) else [])[:8]:
        print("  diag:", str(dg)[:220])
except Exception as e:
    print(f"eval json parse note: {e}")

ins = run(["inspect", str(obj), "--sections", "4,15,29,42,54"], "inspect")
render = OUT / "unite_render.png"
run(["render", str(obj), "--out", str(render), "--width", "1400", "--height", "1050",
     "--views", "4view", "--bg", "dark", "--json"], "render 4view")
hero = OUT / "unite_hero.png"
run(["render", str(obj), "--out", str(hero), "--width", "1200", "--height", "800",
     "--views", "perspective", "--bg", "light", "--json"], "render hero")

# R2 renders (task's `--view quad`/`persp` map to the CLI's 4view/perspective)
r2_hero = OUT / "unite_r2_hero.png"
run(["render", str(obj), "--out", str(r2_hero), "--width", "1280", "--height", "960",
     "--views", "4view", "--bg", "light", "--mode", "shaded", "--json"], "render r2 hero quad")
r2_persp = OUT / "unite_r2_persp.png"
run(["render", str(obj), "--out", str(r2_persp), "--width", "1280", "--height", "960",
     "--views", "perspective", "--bg", "light", "--mode", "shaded", "--json"], "render r2 persp")
r2_arctic = OUT / "unite_r2_arctic.png"
run(["render", str(obj), "--out", str(r2_arctic), "--width", "1280", "--height", "960",
     "--views", "perspective", "--bg", "light", "--mode", "arctic", "--json"], "render r2 arctic")

# R4b renders: same framing as the R2 set, new names for the fixed model.
r3_hero = OUT / "unite_r3_hero.png"
run(["render", str(obj), "--out", str(r3_hero), "--width", "1280", "--height", "960",
     "--views", "4view", "--bg", "light", "--mode", "shaded", "--json"], "render r3 hero quad")
r3_persp = OUT / "unite_r3_persp.png"
run(["render", str(obj), "--out", str(r3_persp), "--width", "1280", "--height", "960",
     "--views", "perspective", "--bg", "light", "--mode", "shaded", "--json"], "render r3 persp")
r3_arctic = OUT / "unite_r3_arctic.png"
run(["render", str(obj), "--out", str(r3_arctic), "--width", "1280", "--height", "960",
     "--views", "perspective", "--bg", "light", "--mode", "arctic", "--json"], "render r3 arctic")

for f in (bp, obj, step, OUT / "unite.mtl", render, hero, r2_hero, r2_persp, r2_arctic,
          r3_hero, r3_persp, r3_arctic):
    print(f"{'OK ' if f.exists() and f.stat().st_size > 0 else 'MISSING/EMPTY'} "
          f"{f.name} {f.stat().st_size if f.exists() else 0} bytes")
    if not (f.exists() and f.stat().st_size > 0):
        sys.exit(1)

# ============================================================ gap report
bands = 2 * 2 * BAY_N * BAND_FLOORS          # both facades, lower+upper
expanded = {
    "tapered pilotis (twin rows)": PILOTI_N * 2,
    "deck soffit ribs": PILOTI_N,
    "loggia box_frame bays": bands,
    "loggia interior window bays": bands,
    "polychrome backing panels": bands,
    "shopping-street window bays": BAY_N * 2,
    "tower fins / tower windows": 9 + 14,
    "hedges (south + north)": 18,
}
total_exp = sum(expanded.values())
naive = total_exp + 60  # one node per instance, plus ~60 one-off parts here
report = f"""# Gap Report — Unité d'Habitation: AI-Agent Ergonomics for Standard Architecture

## What was built ({len(nodes)} blueprint nodes, {len(wires)} wires)

`examples/unite-habitation/build_unite.py` emits `unite.blueprint.json` and runs
`openrhino.exe eval` (OBJ+STEP), `inspect --sections 4,15,29,42,54`, and renders
(1400×1050 `4view`/dark, 1200×800 `perspective`/light, plus the R2 set at
1280×960 light: `unite_r2_hero.png` 4view shaded, `unite_r2_persp.png`
perspective shaded, `unite_r2_arctic.png` perspective arctic). Verified outputs:
`unite.obj`, `unite.mtl`, `unite.step`, `unite_render.png`, `unite_hero.png`,
`unite_r2_hero.png`, `unite_r2_persp.png`, `unite_r2_arctic.png`.

R2 PBR (`material.pbr`): 7th–8th floor Rue Intérieure street glass and duplex
loggia glass use RGB 132,182,208 with opacity=0.46, roughness=0.08,
metalness=0.10; béton brut concrete families use opacity=1.0,
roughness=0.85, metalness=0.0; the rooftop reflection/wading pool uses
opacity=0.82, roughness=0.06, metalness=0.0.

| replicated element | instances | technique |
|---|---|---|
| tapered pilotis (twin rows) | {expanded['tapered pilotis (twin rows)']} | 1 `arch.tapered_piloti` + 1 `list.array_2d` (count_y × step_y plan grid) |
| deck soffit ribs | {expanded['deck soffit ribs']} | 1 `solid.box` + 1 array |
| loggia bays (`arch.box_frame`) | {expanded['loggia box_frame bays']} | 4 arrays (S/N × lower/upper), count_y × step_z facade stacks |
| loggia interior windows (`arch.window_bay`) | {expanded['loggia interior window bays']} | frame+glass arrays sharing one source node |
| polychrome panels (`transform.color_pattern`) | {expanded['polychrome backing panels']} | 4 arrays (S/N × lower/upper, merge=False) + 1 `transform.color_pattern` each cycling the 4 Le Corbusier accents; matte concrete PBR on the source panel |
| shopping-street glazing | {expanded['shopping-street window bays']} | 2 double-height `arch.window_bay` arrays at Z≈27.4–32.3 |
| **total expanded instances** | **{total_exp}** | from {len(nodes)} nodes total |

Articulation also included: grand `arch.stair_flight` (28 steps) to the transfer
deck, `arch.wall_openings` lobby wall and rotated (`transform.rotate_z`) end
gables with punched windows, `panel.shell` barrel-vault gymnasium over
`list.collect_curves` arc sections, twin flared chimneys as chained
`solid.loft_sections` over `curve.circle` profiles, east stair/elevator tower
with brise-soleil fins, wading pool, running track, theatre steps, trees.

## How much did `list.array_2d` + `arch.*` actually save?

- A node-per-instance graph would need ≈{naive} geometry nodes (one per bay,
  piloti, panel, window…) plus one wire each — roughly **{naive // max(len(nodes),1)}×
  more nodes than the {len(nodes)} used**, and every parametric change (bay
  pitch, floor count, color rotation) would be a 100+ node edit instead of a
  one-line constant change in the generator (`BAY_DX`, `FLOOR_PITCH`, …).
- `arch.box_frame` replaced ~5 hand-built boxes per bay (≈4,900 boxes naive);
  `arch.window_bay` replaced frame+mullions+glass per window; `arch.tapered_piloti`,
  `arch.stair_flight`, `arch.wall_openings` each replace bespoke lofts/sweeps.
- `transform.set_color` before/after arrays meant color is declared once per
  family (concrete `[196,193,186]`, glass, the 4 polychrome accents) rather
  than on every instance.

## Ergonomics gaps found while building (ranked)

1. **No Component/Block instancing with per-instance overrides (partly closed in R2).**
   `transform.color_pattern` now collapses R1's mod-4 offset-array hack (16 arrays +
   16 `set_color` nodes) to one array + one pattern per facade band, but it cycles
   by flat list index, so with 35 bays/floor each floor's rhythm shifts by 3 bays
   instead of staying column-aligned as in R1. A block/instance node accepting
   per-instance color by grid coordinate (ix/iy, not flat idx) would fix alignment.
2. **No Level/Floor-plan manager.** Floors exist only as `z0 + i*FLOOR_PITCH`
   arithmetic repeated per facade/band. A Level abstraction (height, slab,
   openings per level, street level override) would make duplexes, corridor
   floors and the double-height street level first-class instead of manual
   band-splitting, and would let `inspect --sections` snap to real levels.
3. **No Boolean subtract / wall joins.** `arch.wall_openings` takes an untyped
   CSV string (`openings_csv`) — no validation in the editor, no typed pin, and
   walls only build along +X so gables need `rotate_z` bookkeeping. Overlapping
   boxes (core, parapet, deck) are left to z-fight by luck. A subtract node
   plus wall-join/mitre handling would remove both the CSV string and the
   coincide-and-hope layering used throughout this model.
4. **`array_2d` axis naming is a trap.** Vertical facade stacks are
   `count_y` + `step_z` (step_y=0); plan grids are `step_z=0`. Nothing in the
   pin names says so — one wrong axis silently builds a floor plate instead
   of a facade. Named modes (plan / elevation) or axis labels would help.
5. **Color survives merges badly.** `transform.merge`/`merge_two` and
   `list.collect_geometry` with merge=true keep only the first mesh's color,
   and `output.viewport` silently overrides `set_color` if its r/g/b are
   non-zero. Polychrome work therefore needs one viewport chain per color —
   workable, but invisible until you read evaluator source. Per-face/per-mesh
   color preservation through merge (OBJ groups/MTL materials) is the fix.
6. **No mirrored facade variant.** `arch.box_frame`'s back wall is fixed on
   +Y, so the north facade must use `back_wall=False` and lean on the core
   box, and all `window_bay` north glass sits at the outer face. A `flip`
   direction parameter (or a proper rotate that agents can discover) would
   make the two long facades symmetric by construction.
7. **Small boilerplate taxes:** `panel.shell` needs a `list.collect_curves`
   node with c0..c11 pins; chimneys need manual loft chaining (max 4 sections
   per `solid.loft_sections`); `list.collect_geometry` accepts only g0..g7 +
   list_a, so big mixed buckets still want a merge tree. A variadic collect
   and an n-section loft would cut ~15 nodes here.

## Verdict

For a standard multi-story slab, `arch.*` + `list.array_2d` already compress
the graph by an order of magnitude and the script stays readable as
architecture (pitch, floors, palette) rather than as mesh plumbing. The
remaining friction is concentrated in *variation* (per-instance color/params),
*floors* (levels), and *wall logic* (typed openings, joins, mirroring) —
exactly the three features above that would make routine building workflows
for AI agents noticeably cleaner.
"""
(OUT / "gap_report.md").write_text(report, encoding="utf-8")
print(f"gap_report.md written ({len(report)} chars)")
print("DONE unite-habitation")

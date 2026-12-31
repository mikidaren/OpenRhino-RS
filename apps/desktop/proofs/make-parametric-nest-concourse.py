#!/usr/bin/env python3
"""Extend the concept Nest with native seating/columns, vectors, and branch-local rings."""
import argparse
import importlib.util
import json
from graphlib import TopologicalSorter
from pathlib import Path

BASE = Path(__file__).with_name("make-parametric-nest.py")
spec = importlib.util.spec_from_file_location("nest", BASE)
nest = importlib.util.module_from_spec(spec)
spec.loader.exec_module(nest)


def make_graph(trees=False):
    graph = nest.make_graph(relaxed=True)
    g = nest.Graph()
    g.nodes, g.wires = graph["nodes"], graph["wires"]
    nodes = {n["id"]: n for n in g.nodes}
    # Reserve room in the existing native preview budget for two independent
    # array groups. The original six-family graphs remain unchanged.
    nodes["ring-levels"]["params"].update(value={"kind": "Int", "value": 3}, max={"kind": "Int", "value": 3})
    nodes["sector-count"]["params"]["max"]["value"] = 18
    graph["name"] = "鸟巢式椭圆体育场 · 看台/内圈柱" + ("与数据树" if trees else "")
    graph["description"] = "调节椭圆、圈梁、内环形找、看台排数和进深。原生阵列与杆件可烘焙；方向箭头为只读预览。独立概念模型，非真实结构验算。"

    seats = g.slider("seat-rows", "看台排数", 3, 2, 4, 9)
    depth = g.slider("seat-pitch", "看台纵向排距 (m)", 2.5, 2.0, 3.5, 10)
    bays = g.slider("seat-bays", "看台横向分格", 6, 3, 7, 11)
    rx, ry = ("semi-major", "value"), ("semi-minor", "value")
    density = ("sector-count", "value")
    section = ("beam-section", "value")
    def scalar(id, op, label, x, y, a, b):
        return g.compute(id, "math." + op, label, (x, y), "result", a=a, b=b)
    def vec(id, label, x, y, a, b, c):
        return g.compute(id, "math.make_vec3", label, (x, y), "vec", x=a, y=b, z=c)
    def sink(source, id, name, x, y):
        out = g.node(id, "output.viewport", name, (x, y), name=name, layer="体育场概念试件")
        g.wire(source, out, "geometry")
        g.wire(("build", "exec"), out, "exec")

    # Rectilinear raked seating platforms. X-fastest native array order.
    start_x = scalar("seat-x", "mul", "看台起点 X", 285, 6920, rx, -0.29)
    start_y = scalar("seat-y", "mul", "看台起点 Y", 285, 7160, ry, 0.25)
    bay_pitch = scalar("seat-bay-pitch", "mul", "看台横向间距", 285, 7400, rx, 0.092)
    seat_w = scalar("seat-module-width", "mul", "看台单元宽度", 600, 6920, bay_pitch, 0.96)
    seat_d = scalar("seat-module-depth", "mul", "看台单元进深", 600, 7160, depth, 0.92)
    seat_rise = scalar("seat-row-rise", "mul", "每排升高", 600, 7400, depth, 0.44)
    center = vec("seat-center", "第一排第一格", 935, 6920, start_x, start_y, 0.55)
    step_x = vec("seat-step-x", "横向排布步长", 935, 7160, bay_pitch, 0.0, 0.0)
    step_y = vec("seat-step-y", "沿坡提升步长", 935, 7400, 0.0, depth, seat_rise)
    prototype = g.compute("seat-prototype", "solid.box", "看台模块", (1270, 6920), "geometry",
                          center=center, width=seat_w, depth=seat_d, height=1.1)
    grid = g.compute("seating-grid", "transform.rectangular_array", "坡面看台矩阵", (1590, 7160), "geometry",
                     geometry=prototype, count_x=bays, count_y=seats, count_z=1, step_x=step_x, step_y=step_y)
    sink(grid, "seating-grid-view", "重复看台模块", 1920, 7160)

    # Independent native rotated columns under the enclosing ellipse.
    radius = scalar("concourse-radius", "mul", "内圈柱圆半径", 285, 7760, ry, 0.71)
    col_h = scalar("column-height", "mul", "柱高", 285, 8000, ("level-height", "value"), 0.6)
    col_z = scalar("column-center-height", "mul", "柱中心标高", 600, 8000, col_h, 0.5)
    column_center = vec("column-center", "首根柱定位", 935, 7760, radius, 0.0, col_z)
    seed = g.compute("column-prototype", "solid.box", "内圈柱原型", (1270, 7760), "geometry",
                     center=column_center, width=section, depth=section, height=col_h)
    polar = g.compute("concourse-columns", "transform.polar_array", "360° 内圈柱阵列", (1590, 7760), "geometry",
                      geometry=seed, count=density, total_angle_deg=360.0)
    sink(polar, "concourse-columns-view", "内圈重复柱", 1920, 7760)

    # Preview-only vectors use the actual graph points, not display meshes.
    for i, suffix in enumerate(("positive", "negative")):
        y = 8400 + i * 240
        roof = "relaxed-" + suffix
        vectors = g.compute("roof-vectors-" + suffix, "list.vectors_between_points", "屋盖方向矢量",
                            (1270, y), "vectors", starts=("roof-a", "points"), ends=(roof, "points"))
        g.compute("roof-arrow-" + suffix, "vector.display", "屋盖方向 · " + suffix,
                  (1590, y), "display", base=("roof-a", "points"), vector=vectors)

    if trees:
        # Each level has its own branch-local cyclic closure.
        obsolete = {"ring-next-theta", "outer-ring-b-cos", "outer-ring-b-sin", "outer-ring-b-x", "outer-ring-b-y", "outer-ring-b"}
        g.nodes[:] = [n for n in g.nodes if n["id"] not in obsolete]
        g.wires[:] = [w for w in g.wires if w["from_node"] not in obsolete and w["to_node"] not in obsolete]
        branches = g.compute("ring-tree", "tree.partition_points", "依楼层分支", (1590, 490), "points",
                             points=("outer-ring-a", "points"), size=density)
        shifted = g.compute("ring-tree-shift", "tree.shift_points", "逐层闭环移位", (1590, 700), "points",
                            points=branches, offset=1, wrap=True)
        flat = g.compute("ring-tree-end", "tree.flatten_points", "保持顺序平展", (1590, 930), "points", points=shifted)
        g.wire(flat, "outer-rings", "ends")
        graph["description"] += " 外圈按楼层分支，逐层循环连接后生成杆件，禁止跨层接错。"

    group = {"id": "concourse", "label": "07｜原生坡面看台与圆周柱阵列",
             "nodeIds": [n["id"] for n in g.nodes if 6800 <= n["position"][1] < 8300],
             "x": 261, "y": 6830, "width": 1950, "height": 1420, "color": "#576d70"}
    graph["commentGroups"].append(group)
    graph["commentGroups"].append({"id": "roof-vectors", "label": "08｜两组方向箭头（只读）",
        "nodeIds": [n["id"] for n in g.nodes if n["id"].startswith(("roof-arrow-", "roof-vectors-"))],
        "x": 1245, "y": 8345, "width": 650, "height": 490, "color": "#665a86"})
    graph["commentGroups"][0]["height"] = 2510
    graph["commentGroups"][0]["label"] = "01｜参数 · 几何、形找及看台滑杆"
    graph["commentGroups"][0]["nodeIds"] = [n["id"] for n in g.nodes if n["kind"].endswith("_slider")]
    live = {n["id"] for n in g.nodes}
    for group in graph["commentGroups"]:
        group["nodeIds"] = [i for i in group["nodeIds"] if i in live]
    for node in g.nodes:
        if node["kind"] not in {"list.beams_between", "transform.polar_array", "transform.rectangular_array", "output.viewport", "vector.display"}:
            node["preview"] = False
    return graph


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--check", action="store_true")
    p.add_argument("--trees", action="store_true")
    args = p.parse_args()
    graph = make_graph(args.trees)
    ids = {n["id"] for n in graph["nodes"]}
    assert len(ids) == len(graph["nodes"])
    order, targets = TopologicalSorter({n: set() for n in ids}), set()
    for w in graph["wires"]:
        t = w["to_node"], w["to_pin"]
        assert w["from_node"] in ids and t[0] in ids and t not in targets, w
        targets.add(t)
        order.add(t[0], w["from_node"])
    tuple(order.static_order())
    path = BASE.with_name("fixtures") / ("parametric-nest-concourse-tree.orbp" if args.trees else "parametric-nest-concourse.orbp")
    content = "{\n" + ",\n".join(
        "  " + json.dumps(key) + ": " + ("[\n" + ",\n".join(
            "    " + json.dumps(row, ensure_ascii=False) for row in value
        ) + "\n  ]" if isinstance(value, list) else json.dumps(value, ensure_ascii=False))
        for key, value in graph.items()
    ) + "\n}\n"
    if args.check:
        assert path.read_text(encoding="utf-8") == content, path
    else:
        path.write_text(content, encoding="utf-8", newline="\n")
    print(f"{path.name}: {len(graph['nodes'])} nodes, {len(graph['wires'])} wires")


if __name__ == "__main__":
    main()

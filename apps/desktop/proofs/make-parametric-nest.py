#!/usr/bin/env python3
"""Generate the editable .orbp benchmark: all geometry is computed by TOMO3D nodes."""
import argparse
import json
from graphlib import TopologicalSorter
import math
from pathlib import Path

FIXTURE = Path(__file__).with_name("fixtures") / "parametric-nest.orbp"


class Graph:
    def __init__(self):
        self.nodes = []
        self.wires = []

    def node(self, node_id, kind, label, position, **params):
        self.nodes.append({
            "id": node_id, "kind": kind, "label": label, "position": list(position),
            "params": {k: {"kind": self.pin_type(v), "value": v} for k, v in params.items()},
        })
        return node_id

    @staticmethod
    def pin_type(value):
        return {bool: "Bool", int: "Int", float: "Float", str: "String"}[type(value)]

    def wire(self, source, target, port):
        source, pin = source
        self.wires.append({
            "id": f"{source}.{pin}/{target}.{port}", "from_node": source, "from_pin": pin,
            "to_node": target, "to_pin": port,
        })

    def slider(self, name, label, value, low, high, row):
        kind = "int" if type(value) is int else "float"
        node = self.node(name, "input." + kind + "_slider", label, (0, 200 * row),
                         value=value, min=low, max=high)
        return node, "value"

    def compute(self, name, kind, label, position, out, **inputs):
        node = self.node(name, kind, label, position,
                         **{k: v for k, v in inputs.items() if not isinstance(v, tuple)})
        for key, value in inputs.items():
            if isinstance(value, tuple):
                self.wire(value, node, key)
        return node, out

    def math(self, name, op, label, row, a, b):
        return self.compute(name, "math." + op, label, (285, 190 * row), "result", a=a, b=b)

    def series(self, name, label, y, count, step=1.0, start=0.0):
        return self.compute(name, "list.series", label, (600, y), "values",
                            count=count, step=step, start=start)

    def expr(self, name, label, position, values, formula):
        return self.compute(name, "list.eval_expr", label, position, "values",
                            values=values, expr=formula)

    def remap(self, name, label, position, values, maximum, negative=None):
        return self.compute(name, "list.remap", label, position, "values", values=values,
                            in_min=-1.0 if negative else 0.0, in_max=1.0,
                            out_min=negative if negative else 0.0, out_max=maximum)

    def points(self, name, label, y, theta, height_values, rx, rx_negative, ry, ry_negative):
        cos_t = self.expr(name + "-cos", "沿长轴投影", (935, y), theta, "cos(t)")
        sin_t = self.expr(name + "-sin", "沿短轴投影", (935, y + 230), theta, "sin(t)")
        xs = self.remap(name + "-x", "长轴坐标 (m)", (1270, y), cos_t, rx, rx_negative)
        ys = self.remap(name + "-y", "短轴坐标 (m)", (1270, y + 230), sin_t, ry, ry_negative)
        return self.compute(name, "list.make_vec3", label, (1590, y + 85), "points",
                            xs=xs, ys=ys, zs=height_values)

    def beams(self, name, label, row, starts, ends, section, color, build):
        node = self.compute(name, "list.beams_between", label, (1920, row * 310), "geometry",
                            starts=starts, ends=ends, width=section, depth=section)
        sink = self.node(name + "-view", "output.viewport", label + " · 预览",
                         (2280, row * 310), name=label, layer="鸟巢概念试件",
                         **dict(zip(("r", "g", "b"), color)))
        self.wire(node, sink, "geometry")
        self.wire((build, "exec"), sink, "exec")


def make_graph(relaxed=False):
    g = Graph()
    rx = g.slider("semi-major", "长半轴 (m)", 76.0, 50.0, 95.0, 0)
    ry = g.slider("semi-minor", "短半轴 (m)", 54.0, 35.0, 70.0, 1)
    floor = g.slider("level-height", "圈梁层高 (m)", 9.0, 5.0, 13.0, 2)
    levels = g.slider("ring-levels", "圈梁层数", 4, 2, 4, 3)
    density = g.slider("sector-count", "周向分格数", 16, 12, 19, 4)
    opening = g.slider("opening-ratio", "屋盖开口比例", 0.57, 0.35, 0.8, 5)
    section = g.slider("beam-section", "杆件方截面边长 (m)", 0.85, 0.4, 1.4, 6)
    rise = g.slider("roof-rise", "屋盖升高 (m)", 4.0, 2.0, 9.0, 7)

    span_count = g.math("spans", "sub", "竖向跨数", 0, levels, 1.0)
    ring_count = g.math("ring-samples", "mul", "外圈总分格数", 1, density, levels)
    facade_count = g.math("facade-samples", "mul", "立面总分格数", 2, density, span_count)
    pitch = g.math("pitch", "div", "分格角 (rad)", 3, math.tau, density)
    skew = g.math("skew", "mul", "斜杆跨 2 格", 4, pitch, 2.0)
    reverse_skew = g.math("reverse-skew", "mul", "反向跨 2 格", 5, skew, -1.0)
    eave = g.math("eave-height", "mul", "外檐标高 (m)", 6, floor, span_count)
    crown = g.math("crown-height", "add", "内环标高 (m)", 7, eave, rise)
    nrx = g.math("negative-rx", "mul", "长轴负向", 8, rx, -1.0)
    nry = g.math("negative-ry", "mul", "短轴负向", 9, ry, -1.0)
    inner_x = g.math("inner-x", "mul", "开口长半轴 (m)", 10, rx, opening)
    inner_y = g.math("inner-y", "mul", "开口短半轴 (m)", 11, ry, opening)
    inner_nx = g.math("inner-nx", "mul", "开口长轴负向", 12, inner_x, -1.0)
    inner_ny = g.math("inner-ny", "mul", "开口短轴负向", 13, inner_y, -1.0)

    def levels_z(tag, theta, y, next_level=False):
        # Every block of N angles is one elevation. The small round-off
        # margin is far below one angular step for every slider setting.
        layer_index = g.expr(tag + "-level-index", "由周向序列提取层号", (935, y), theta,
                             "floor(t/(2*pi)+0.0000001)" + ("+1" if next_level else ""))
        return g.remap(tag + "-z", "层号 → 标高 (m)", (1270, y), layer_index, floor)

    def outer_points(name, label, y, angles, z):
        return g.points(name, label, y, angles, z, rx, nrx, ry, nry)

    def inner_points(name, label, y, angles, z):
        return g.points(name, label, y, angles, z, inner_x, inner_nx, inner_y, inner_ny)

    ring_theta = g.series("ring-theta", "外圈角度序列", 0, ring_count, pitch)
    next_ring = g.series("ring-next-theta", "外圈后一格", 200, ring_count, pitch, pitch)
    ring_z = levels_z("ring", ring_theta, 450)
    outer_a = outer_points("outer-ring-a", "外圈起点", 0, ring_theta, ring_z)
    outer_b = outer_points("outer-ring-b", "外圈终点", 700, next_ring, ring_z)

    facade_theta = g.series("facade-theta", "立面角度序列", 500, facade_count, pitch)
    facade_next_positive = g.series("facade-positive", "立面正向后一跨", 700, facade_count, pitch, skew)
    facade_next_negative = g.series("facade-negative", "立面反向后一跨", 900, facade_count, pitch, reverse_skew)
    facade_z = levels_z("facade-low", facade_theta, 1850)
    facade_top_z = levels_z("facade-high", facade_theta, 2080, next_level=True)
    facade_a = outer_points("facade-a", "立面斜杆下节点", 1340, facade_theta, facade_z)
    facade_b = outer_points("facade-b", "立面斜杆上节点 · 正", 2440, facade_next_positive, facade_top_z)
    facade_c = outer_points("facade-c", "立面斜杆上节点 · 反", 2910, facade_next_negative, facade_top_z)

    roof_theta = g.series("roof-theta", "外檐角度序列", 1200, density, pitch)
    roof_z = g.series("roof-z", "外檐统一标高", 1400, 1, start=eave)
    inner_z = g.series("inner-z", "内环统一标高", 1600, 1, start=crown)
    if not relaxed:
        roof_pos = g.series("roof-positive", "内环正向跨格", 1800, density, pitch, skew)
        roof_neg = g.series("roof-negative", "内环反向跨格", 2000, density, pitch, reverse_skew)
        inner_next = g.series("inner-next-theta", "内环后一格", 2200, density, pitch, pitch)
    roof_a = outer_points("roof-a", "外檐节点", 3390, roof_theta, roof_z)
    if not relaxed:
        roof_b = inner_points("roof-b", "内环斜杆节点 · 正", 3860, roof_pos, inner_z)
        roof_c = inner_points("roof-c", "内环斜杆节点 · 反", 4340, roof_neg, inner_z)
    inner_a = inner_points("inner-ring-a", "内环起点", 4820, roof_theta, inner_z)
    if not relaxed:
        inner_b = inner_points("inner-ring-b", "内环终点", 5300, inner_next, inner_z)

    if relaxed:
        # Use the same live ellipse and expose the applied form-finding force.
        # The solver works in concept units, not a structural load case.
        load = g.slider("inner-ring-load", "内环向下荷载（形找）", 0.0, -0.25, 0.0, 8)
        stride = g.math("anchor-stride", "div", "四分点索引间距", 14, density, 4.0)
        anchors_at = g.series("anchor-stations", "四处分界索引", 2560, 4, stride)
        anchors_at = g.expr("anchor-indices", "四处固定节点", (935, 5880), anchors_at, "floor(t)")
        indices = g.series("physics-indices", "内环全部节点索引", 2770, density)
        next_indices = g.expr("physics-next", "相邻节点索引（闭环）", (935, 6090),
                             indices, "(i+1)%n")
        force = g.compute("world-down", "math.make_vec3", "向下荷载向量", (935, 6300), "vec",
                          x=0.0, y=0.0, z=load)
        hold = g.compute("roof-hold", "physics.anchor", "固定四处分界点", (1270, 5880), "goals",
                         indices=anchors_at)
        spring = g.compute("roof-springs", "physics.spring", "内环离散弹簧", (1270, 6090), "goals",
                           a=indices, b=next_indices, stiffness=12.0)
        apply_load = g.compute("roof-load", "physics.load", "均布垂直荷载", (1270, 6300), "goals",
                               indices=indices, force=force)
        merged = g.compute("roof-goals", "physics.merge_goals", "合并固定/弹簧/荷载", (1590, 6060),
                           "goals", a=hold, b=spring, c=apply_load)
        solved = g.compute("roof-solve", "physics.solve", "内环形态松弛", (1920, 6070), "points",
                           points=inner_a, goals=merged, max_iterations=1200, force_tolerance=0.000001)

        def shifted(node_id, label, y, count):
            return g.compute(node_id, "list.shift", label, (2270, y), "points",
                             points=solved, offset=count, wrap=True)

        inner_a = solved
        inner_b = shifted("relaxed-next", "松弛内环后一格", 5880, 1)
        roof_b = shifted("relaxed-positive", "松弛屋盖正向跨格", 6090, 2)
        roof_c = shifted("relaxed-negative", "松弛屋盖反向跨格", 6300, -2)

    build = g.node("build", "event.on_build", "重算并预览", (1920, -255))
    g.beams("outer-rings", "外圈梁", 0, outer_a, outer_b, section, (120, 142, 160), build)
    g.beams("facade-ascending", "立面交织杆 · 正向", 1, facade_a, facade_b, section, (109, 130, 158), build)
    g.beams("facade-descending", "立面交织杆 · 反向", 2, facade_a, facade_c, section, (169, 132, 106), build)
    g.beams("roof-ascending", "开口屋盖斜杆 · 正向", 3, roof_a, roof_b, section, (106, 135, 158), build)
    g.beams("roof-descending", "开口屋盖斜杆 · 反向", 4, roof_a, roof_c, section, (168, 136, 112), build)
    g.beams("inner-rim", "屋盖开口内环", 5, inner_a, inner_b, section, (175, 106, 69), build)

    def group(gid, label, bounds, color):
        x, y, width, height = bounds
        nodes = [node["id"] for node in g.nodes
                 if x <= node["position"][0] < x + width - 220
                 and y <= node["position"][1] < y + height - 170]
        return {"id": gid, "label": label, "nodeIds": nodes, "x": x, "y": y,
                "width": width, "height": height, "color": color}

    groups = [
        group("parameters", "01｜参数 · 调整 8 个滑杆", (-24, -55, 280, 1650), "#466586"),
        group("derived", "02｜派生尺寸与分格", (261, -55, 280, 2730), "#4c6a79"),
        group("stations", "03｜角度与标高序列", (576, -55, 280, 2485), "#575f83"),
        group("coordinate-rings", "04A｜外圈标高与椭圆坐标", (911, -55, 945, 1240), "#53727a"),
        group("coordinate-facade", "04B｜双向交织立面坐标", (911, 1290, 945, 2050), "#645c81"),
        group("coordinate-roof", "04C｜开口屋盖与内环坐标", (911, 3340, 945, 2400), "#805f61"),
        group("member-preview", "05｜生成六组杆件与预览", (1896, -308, 650, 2160), "#825e5d"),
    ]

    if relaxed:
        groups.append(group("k2-roof", "06｜屋盖内环形找（非结构验算）",
                            (910, 5820, 1660, 820), "#5b775e"))
    return {
        "version": "1", "name": "鸟巢式椭圆体育场 · " + ("内环形找" if relaxed else "参数化验证"),
        "description": ("编辑尺寸滑杆，或将内环形找荷载从 0 改为 -0.25，观察四处固定节点之间的松弛。"
                        if relaxed else "编辑左侧 8 个滑杆，自动重算椭圆圈梁、双向交织立面与开口屋盖。")
                       + "仅演示蓝图几何能力，不代表真实工程、荷载分析或结构认证。",
        "nodes": g.nodes, "wires": g.wires, "commentGroups": groups,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Verify the checked-in .orbp, without rewriting it")
    parser.add_argument("--relaxed", action="store_true", help="Generate the optional Physics inner-rim variant")
    args = parser.parse_args()
    fixture = FIXTURE.with_name("parametric-nest-relaxed.orbp") if args.relaxed else FIXTURE
    graph = make_graph(args.relaxed)
    ids = {node["id"] for node in graph["nodes"]}
    if len(ids) != len(graph["nodes"]):
        raise ValueError("Duplicate Blueprint node ID")
    order = TopologicalSorter({node: set() for node in ids})
    destinations = set()
    for wire in graph["wires"]:
        source, target = wire["from_node"], wire["to_node"]
        key = target, wire["to_pin"]
        if source not in ids or target not in ids or key in destinations:
            raise ValueError(f"Invalid Blueprint wire {wire['id']}")
        destinations.add(key)
        order.add(target, source)
    tuple(order.static_order())  # Fail generation on an accidental graph cycle.
    # Each node / wire remains a single, reviewable line. Inputs contain
    # scalar data only, never prebaked coordinates or meshes.
    content = "{\n" + ",\n".join(
        "  " + json.dumps(key) + ": " + ("[\n" + ",\n".join(
            "    " + json.dumps(row, ensure_ascii=False) for row in value
        ) + "\n  ]" if isinstance(value, list) else json.dumps(value, ensure_ascii=False))
        for key, value in graph.items()
    ) + "\n}\n"
    if args.check:
        if fixture.read_text(encoding="utf-8") != content:
            parser.exit(1, f"{fixture.name} is stale; regenerate the graph.\n")
    else:
        fixture.write_text(content, encoding="utf-8", newline="\n")
    print(f"{fixture.name}: {len(graph['nodes'])} nodes, {len(graph['wires'])} wires")


if __name__ == "__main__":
    main()

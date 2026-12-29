"""Independently rebuild and Boolean the curved Rust blind cases in OCCT.

  TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test -p tomo-nurbs --test kernel_blind_boolean curved:: -- --nocapture --test-threads=1 > curved.log 2>&1
  python crates/tomo-nurbs/tests/kernel_blind_boolean/curved_occt.py curved.log

Needs optional cadquery-ocp (tested with 7.8.1.1). No mesh or native measures
enter OCCT. The two original bodies share a rigid placement: intersect in
their local frame, then transform the independently integrated centroid.
"""
import json
import math
import sys
from collections import Counter
from pathlib import Path

from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeFace, BRepBuilderAPI_MakeWire
from OCP.BRepPrimAPI import BRepPrimAPI_MakeCone, BRepPrimAPI_MakeCylinder, BRepPrimAPI_MakePrism, BRepPrimAPI_MakeSphere
from OCP.GC import GC_MakeArcOfCircle
from OCP.gp import gp_Vec

from occt import (
    OCP, BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepCheck_Analyzer,
    BRepGProp, BRep_Tool, GProp_GProps, gp_Pnt, TopAbs_EDGE, TopAbs_FACE,
    TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX, TopAbs_WIRE, TopExp,
    TopTools_IndexedMapOfShape, TopoDS, count, delta, shapes_of, xyz,
)


def lift(frame, u, v, w=0.):
    axes = [xyz(frame[k]) for k in ("x_axis", "y_axis", "normal")]
    return tuple(o + d0 * u + d1 * v + d2 * w for o, d0, d1, d2 in zip(xyz(frame["origin"]), *axes))


def extrusion(body):
    faces = {f["id"]: f for f in body["faces"]}
    base, top = faces["base"], faces["top"]
    frame = base["surface"]["frame"]
    loop = next(loop for loop in body["loops"] if loop["id"] == base["outer_loop"])
    uses = {c["id"]: c["pcurve"] for c in body["coedges"]}
    point = lambda u, v: gp_Pnt(*lift(frame, u, v))
    wire = BRepBuilderAPI_MakeWire()
    assert not base["inner_loops"], "input comparator expects one finite outer profile"
    for name in loop["coedges"]:
        trim = uses[name]
        if trim["kind"] == "line":
            edge = BRepBuilderAPI_MakeEdge(point(*trim["start"]), point(*trim["end"])).Edge()
        else:
            assert trim["kind"] == "arc"
            a, b = (trim["angles"][k] for k in ("min", "max"))
            if trim["reversed"]:
                a, b = b, a
            cx, cy = trim["center"]
            r = trim["radius"]
            arc = lambda t: point(cx + r * math.cos(t), cy + r * math.sin(t))
            curve = GC_MakeArcOfCircle(arc(a), arc((a + b) / 2), arc(b)).Value()
            edge = BRepBuilderAPI_MakeEdge(curve).Edge()
        wire.Add(edge)
    face = BRepBuilderAPI_MakeFace(wire.Wire(), True).Face()
    displacement = [b - a for a, b in zip(xyz(frame["origin"]), xyz(top["surface"]["frame"]["origin"]))]
    return BRepPrimAPI_MakePrism(face, gp_Vec(*displacement)).Shape()


def solid(body):
    # These fixtures author their analytic primitives in canonical local
    # coordinates, preserving large placements separately just like native.
    for face in body["faces"]:
        s = face["surface"]
        if s["kind"] == "cylinder":
            return BRepPrimAPI_MakeCylinder(s["radius"], face["domain"]["v"]["max"]).Shape()
        if s["kind"] == "cone":
            rim = next(e["curve"] for e in body["edges"] if e["curve"]["kind"] == "circle")
            return BRepPrimAPI_MakeCone(rim["radius"], 0., face["domain"]["v"]["max"]).Shape()
        if s["kind"] == "sphere":
            return BRepPrimAPI_MakeSphere(s["radius"]).Shape()
    return extrusion(body)


def mass(row):
    stock, cutter = row["cut_bodies"]
    assert stock["placement"] == cutter["placement"]
    placement = stock["placement"]
    op = {"difference": BRepAlgoAPI_Cut, "intersection": BRepAlgoAPI_Common}[row["operation"]]
    edited = op(solid(stock), solid(cutter))
    assert edited.IsDone(), row["case"]
    bodies = list(shapes_of(edited.Shape(), TopAbs_SOLID))
    if row["expected"] is None:
        assert not bodies, (row["case"], "OCCT returned positive material at exterior contact")
        return None
    [body] = bodies
    assert BRepCheck_Analyzer(body).IsValid()
    assert all(BRep_Tool.IsClosed_s(TopoDS.Shell_s(s)) for s in shapes_of(body, TopAbs_SHELL))
    edges = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(body, TopAbs_EDGE, edges)
    # OCCT explicitly stores collapsed pole edges on sphere/cone supports;
    # those do not form 1-cells in the Euler invariant.
    euler = count(body, TopAbs_VERTEX) - sum(
        not BRep_Tool.Degenerated_s(TopoDS.Edge_s(edges.FindKey(i)))
        for i in range(1, edges.Extent() + 1)
    )
    euler += sum(2 - count(f, TopAbs_WIRE) for f in shapes_of(body, TopAbs_FACE))
    assert euler == row["expected"]["euler"], (row["case"], euler)
    v, a = GProp_GProps(), GProp_GProps()
    # Tight adaptive Gauss integration, not OCCT's non-adaptive default
    # and never display triangulation. The oblique conic chart is curved.
    BRepGProp.VolumeProperties_s(body, v, 1e-12, True)
    BRepGProp.SurfaceProperties_s(body, a, 1e-12)
    c = v.CentreOfMass()
    return v.Mass(), a.Mass(), lift(placement, c.X(), c.Y(), c.Z())


def compare(paths):
    marker = "kernel_blind_curved_oracle "
    counts = Counter()
    maxima = {"analytic": [0.] * 3, "native": [0.] * 3}
    for path in paths:
        for line in Path(path).read_text(encoding="utf-8").splitlines():
            if marker not in line:
                continue
            row, _ = json.JSONDecoder().raw_decode(line.split(marker, 1)[1])
            control = row["case"].endswith("-control")
            counts["control" if control else "blind"] += 1
            data = mass(row)
            if data is None:
                counts["empty_oracle"] += 1
                if row["status"] == "empty":
                    counts["empty_native"] += 1
                continue
            for label, key in (("analytic", "expected"), ("native", "actual")):
                if row[key] is None:
                    continue
                errors = delta(row[key], *data)
                assert all(a <= b for a, b in zip(errors, [1e-8, 2e-8, 2e-8])), (label, row["case"], errors)
                maxima[label] = [max(a, b) for a, b in zip(maxima[label], errors)]
                counts[label] += 1
    assert counts["blind"] == 156 and counts["control"] == 4, counts
    print("OCCT via OCP", OCP.__version__)
    print("Curved oracle counts:", dict(sorted(counts.items())))
    for name, vals in maxima.items():
        print(f"max {name} ↔ OCCT |ΔV| |ΔA| |ΔC|:", vals)


if __name__ == "__main__":
    compare(sys.argv[1:])

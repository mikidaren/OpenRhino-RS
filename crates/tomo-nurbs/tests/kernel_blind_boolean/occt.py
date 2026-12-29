"""Cross-check serialized Rust Boolean operands with Open CASCADE (OCP).

Generate rows with:
    TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test -p tomo-nurbs --test kernel_blind_boolean -- --nocapture --test-threads=1 > blind.log 2>&1

Then:
    python crates/tomo-nurbs/tests/kernel_blind_boolean/occt.py blind.log

This comparator handles native Box/Boolean sequences with one evolving stock
and freshly added box cutters. It checks the analytic expectations even when
native refuses, and separately compares every accepted native result. Curved
recipes and invalid inputs are not part of this box-only OCCT comparison.
"""
import json
import math
import sys
from collections import Counter
import OCP
from OCP.BRep import BRep_Tool
from OCP.BRepAlgoAPI import BRepAlgoAPI_Common, BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
from OCP.GProp import GProp_GProps
from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt
from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX, TopAbs_WIRE
from OCP.TopExp import TopExp, TopExp_Explorer
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS

def xyz(v):
    return tuple(v[k] for k in ("x", "y", "z"))

def box(cmd):
    p = cmd["placement"]
    axis = gp_Ax2(gp_Pnt(*xyz(p["origin"])), gp_Dir(*xyz(p["normal"])), gp_Dir(*xyz(p["x_axis"])))
    return BRepPrimAPI_MakeBox(axis, cmd["width"], cmd["depth"], cmd["height"]).Shape()

def shapes_of(shape, kind):
    e = TopExp_Explorer(shape, kind)
    while e.More():
        yield e.Current()
        e.Next()

def count(shape, kind):
    m = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, m)
    return m.Extent()

def mass(cmds):
    edits = {
        "union": BRepAlgoAPI_Fuse,
        "intersection": BRepAlgoAPI_Common,
        "difference": BRepAlgoAPI_Cut,
    }
    stock = cmds[0]
    shape = box(stock)
    for tool, edit in zip(cmds[1::2], cmds[2::2]):
        if (edit["left"], edit["right"]) != (stock["id"], tool["id"]):
            raise ValueError("expected a Boolean against the evolving stock")
        op = edits[edit["operation"]](shape, box(tool))
        if not op.IsDone():
            raise ValueError(f"OCCT {edit['operation']} refused")
        shape = op.Shape()
    volume = area = 0.0
    moment = [0.0] * 3
    chis = []
    for solid in shapes_of(shape, TopAbs_SOLID):
        assert BRepCheck_Analyzer(solid).IsValid(), "OCCT returned invalid solid"
        for shell in shapes_of(solid, TopAbs_SHELL):
            assert BRep_Tool.IsClosed_s(TopoDS.Shell_s(shell)), "OCCT returned open shell"
        chi = count(solid, TopAbs_VERTEX) - count(solid, TopAbs_EDGE)
        chi += sum(2 - count(f, TopAbs_WIRE) for f in shapes_of(solid, TopAbs_FACE))
        chis.append(chi)
        v = GProp_GProps()
        a = GProp_GProps()
        BRepGProp.VolumeProperties_s(solid, v)
        BRepGProp.SurfaceProperties_s(solid, a)
        volume += v.Mass()
        area += a.Mass()
        c = v.CentreOfMass()
        for i, c in enumerate((c.X(), c.Y(), c.Z())):
            moment[i] += c * v.Mass()
    return volume, area, tuple(m / volume for m in moment) if volume else None, chis

def delta(expected, volume, area, centroid):
    return (
        abs(expected["volume"] - volume),
        abs(expected["area"] - area),
        math.dist(xyz(expected["centroid"]), centroid) if centroid is not None else 0.,
    )

def checked(rows):
    arithmetic = [0.0] * 3
    native = [0.0] * 3
    regularized = [0.0] * 3
    statuses = Counter()
    crossed = Counter()
    for row in rows:
        label = row["class"], row["index"], row["commands"][-1]["operation"]
        volume, area, centroid, chis = mass(row["commands"])
        alternate = row.get("occt_regularized")
        represented_euler = [row["euler_per_body"]] * row["bodies"]
        regularizes = (
            alternate and chis != represented_euler
            and chis == [alternate["euler"]] * row["bodies"]
        )
        if regularizes:
            print(f"OCCT regularized {label}: rear skin {alternate['rear_skin_m']:.3e} m; "
                  f"represented Euler {row['euler_per_body']}, OCCT Euler {alternate['euler']}")
            d = delta(alternate, volume, area, centroid)
            regularized = [max(old, new) for old, new in zip(regularized, d)]
        else:
            assert chis == represented_euler, (label, chis)
            d = delta(row["expected"], volume, area, centroid)
            arithmetic = [max(old, new) for old, new in zip(arithmetic, d)]
        assert d[0] <= 1e-8 and d[1] <= 2e-8 and d[2] <= 1e-8, (label, d)
        statuses[(row["class"], row["status"])] += 1
        crossed[(row["class"], "regularized" if regularizes else "analytic")] += 1
        if row.get("actual") is not None and not regularizes:
            d = delta(row["actual"], volume, area, centroid)
            native = [max(old, new) for old, new in zip(native, d)]
            assert d[0] <= 1e-8 and d[1] <= 2e-8 and d[2] <= 1e-8, (label, d)
            crossed[(row["class"], "native")] += 1
    print("OCCT via OCP", OCP.__version__)
    print("Native statuses:", sorted(statuses.items()))
    print("Independent agreements:", sorted(crossed.items()))
    print("max analytic ↔ OCCT |ΔV| |ΔA| |ΔC|:", arithmetic)
    print("max native ↔ OCCT |ΔV| |ΔA| |ΔC|:", native)
    if any(oracle == "regularized" for _, oracle in crossed):
        print("max regularized analytic ↔ OCCT |ΔV| |ΔA| |ΔC|:", regularized)

if __name__ == "__main__":
    prefix = "kernel_blind_oracle "
    rows = []
    for path in sys.argv[1:]:
        with open(path, encoding="utf-8") as f:
            for line in f:
                _, marker, payload = line.partition(prefix)
                if marker:
                    row, _ = json.JSONDecoder().raw_decode(payload)
                    kinds = tuple(cmd.get("type") for cmd in row.get("commands", []))
                    if (
                        len(kinds) >= 3
                        and kinds[0] == "box"
                        and len(kinds) % 2 == 1
                        and kinds[1:] == ("box", "boolean") * (len(kinds) // 2)
                        and "euler_per_body" in row
                    ):
                        rows.append(row)
    if not rows:
        raise SystemExit("no box Boolean oracle rows")
    checked(rows)

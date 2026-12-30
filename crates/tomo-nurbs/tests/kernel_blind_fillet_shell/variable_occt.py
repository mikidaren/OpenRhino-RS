"""Rebuild the eight frozen affine normal-section solids independently in OCCT.

  TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test --locked -p tomo-nurbs \
    --test kernel_blind_fillet_shell native_variable_radius_close_to_geometric_limit \
    -- --nocapture --test-threads=1 > /tmp/variable-oracle.log
  python crates/tomo-nurbs/tests/kernel_blind_fillet_shell/variable_occt.py /tmp/variable-oracle.log

OCP 7.8.1.1. Only source commands enter OCCT; logged TOMO measurements and
analytic expectations are comparison data, never geometry inputs.
"""
import json
import math
import sys
from OCP.BRep import BRep_Tool
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeEdge, BRepBuilderAPI_MakeWire
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_ThruSections
from OCP.Geom import Geom_BSplineCurve
from OCP.TColgp import TColgp_Array1OfPnt
from OCP.TColStd import TColStd_Array1OfReal, TColStd_Array1OfInteger
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Pnt

def vertices(shape, kind):
    seen = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, seen)
    return [seen.FindKey(i) for i in range(1, seen.Extent() + 1)]

def profile(w, d, z, r):
    # Closed rectangular cap with one rounded corner. These rational
    # Bernstein traces are true quarters of circles, not approximated arcs.
    pts = [gp_Pnt(x, y, z) for x,y in ((r,0),(w,0),(w,d),(0,d),(0,r))]
    wire = BRepBuilderAPI_MakeWire()
    for a,b in zip(pts,pts[1:]):
        wire.Add(BRepBuilderAPI_MakeEdge(a,b).Edge())
    poles = TColgp_Array1OfPnt(1,3)
    weights = TColStd_Array1OfReal(1,3)
    knots = TColStd_Array1OfReal(1,2)
    mult = TColStd_Array1OfInteger(1,2)
    for i, (p, weight) in enumerate(zip((pts[-1],gp_Pnt(0.,0.,z),pts[0]),(1.,1.,2.)),1):
        poles.SetValue(i,p)
        weights.SetValue(i,weight)
    for i, k in enumerate((0.,1.),1):
        knots.SetValue(i,k); mult.SetValue(i,3)
    arc = Geom_BSplineCurve(poles,weights,knots,mult,2)
    wire.Add(BRepBuilderAPI_MakeEdge(arc).Edge())
    assert wire.IsDone()
    return wire.Wire()

def mass(box, cmd):
    w,d,h = (box[k] for k in ("width","depth","height"))
    # The Box master e9 heads from the bottom low corner to its top.
    assert cmd["target"]["edge"] == "e9"
    loft = BRepOffsetAPI_ThruSections(True, True, 1e-12)
    loft.CheckCompatibility(False)
    loft.AddWire(profile(w,d,0.,cmd["start_radius"]))
    loft.AddWire(profile(w,d,h,cmd["end_radius"]))
    loft.Build()
    assert loft.IsDone()
    solid, = vertices(loft.Shape(),TopAbs_SOLID)
    shell, = vertices(solid,TopAbs_SHELL)
    assert BRepCheck_Analyzer(solid).IsValid() and BRep_Tool.IsClosed_s(TopoDS.Shell_s(shell))
    assert (len(vertices(solid,TopAbs_VERTEX)) - len(vertices(solid,TopAbs_EDGE)) +
        len(vertices(solid,TopAbs_FACE))) == 2
    v,a = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(solid, v, 1e-12)
    BRepGProp.SurfaceProperties_s(solid, a, Eps=1e-14)
    co = v.CentreOfMass()
    p = box["placement"]
    world = [
        p["origin"][k] + co.X() * p["x_axis"][k] + co.Y() * p["y_axis"][k] + co.Z() * p["normal"][k]
        for k in "xyz"
    ]
    return v.Mass(), a.Mass(), world

rows = [json.loads(s.split("kernel_blind_feature_oracle ",1)[1]) for s in open(sys.argv[1])
    if "kernel_blind_feature_oracle " in s]
rows = sorted((r for r in rows if r["family"] == "variable_near_limit"), key=lambda r:r["index"])
assert [r["index"] for r in rows] == list(range(8))
native_checked = 0
for r in rows:
    stock, = r["setup"]
    assert stock["type"] == "box"
    v,a,c = mass(stock, r["command"])
    diff = lambda t: (abs(v-t["volume"]), abs(a-t["area"]), math.dist(c, [t["centroid"][k] for k in "xyz"]))
    exp = diff(r["expected"])
    native = diff(r["actual"]) if r["actual"] else None
    print(f'OCCT variable case {r["index"]}: analytic Δ={exp}, native Δ={native}')
    for dv, da, dc in (exp,) if native is None else (exp, native):
        assert dv <= 1e-8 and da <= 2e-8 and dc <= 2e-8
    native_checked += native is not None
print(f"OCCT rational loft: 8/8 valid, closed, Euler=2; TOMO comparison {native_checked}/8")

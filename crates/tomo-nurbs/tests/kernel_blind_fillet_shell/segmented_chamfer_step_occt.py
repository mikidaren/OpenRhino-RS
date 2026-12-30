"""Independent reader of actual named segmented bevel cases × AP214/AP242 (SI)."""
from collections import Counter
import json
from math import dist
from sys import argv
from OCP import __version__
from OCP.BRep import BRep_Tool
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID, TopAbs_VERTEX, TopAbs_WIRE
from OCP.TopExp import TopExp
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS


def shapes(shape, kind):
    seen = TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape, kind, seen)
    return [seen.FindKey(i) for i in range(1, seen.Extent() + 1)]


def mass(path):
    reader = STEPControl_Reader()
    assert Interface_Static.SetCVal_s("xstep.cascade.unit", "M")
    assert reader.ReadFile(path) == IFSelect_RetDone
    assert reader.TransferRoots() == 1
    [body] = shapes(reader.OneShape(), TopAbs_SOLID)
    [shell] = shapes(body, TopAbs_SHELL)
    assert BRepCheck_Analyzer(body).IsValid() and BRep_Tool.IsClosed_s(TopoDS.Shell_s(shell))
    nv = len(shapes(body, TopAbs_VERTEX))
    ne = sum(not BRep_Tool.Degenerated_s(TopoDS.Edge_s(e)) for e in shapes(body, TopAbs_EDGE))
    nf = sum(2 - len(shapes(f, TopAbs_WIRE)) for f in shapes(body, TopAbs_FACE))
    v, a = GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(body, v, 1e-12, True)
    BRepGProp.SurfaceProperties_s(body, a, 1e-12)
    c = v.CentreOfMass()
    return v.Mass(), a.Mass(), (c.X(), c.Y(), c.Z()), nv - ne + nf, nf


def xyz(obj):
    return tuple(obj[k] for k in 'xyz')


rows=json.load(open(argv[1]))
counts=Counter()
maxes={"oracle":[0.0]*3,"native":[0.0]*3}
for r in rows:
    key=r['index'],r['schema']
    counts["native_" + r["status"]]+=1
    if r['status']!='exact':
        print(key,'native STEP refusal:',r['error'])
        continue
    try:
        v,a,c,e,nf=mass(r['path'])
        assert e==2 and nf==r['face_count'],(e,nf,r['face_count'])
        for k in ["oracle","native"]:
            g=r["expected" if k=="oracle" else "native"]
            delta=(abs(v-g["volume"]),abs(a-g["area"]),dist(c,xyz(g["centroid"])))
            assert delta[0] <= 1e-8 and delta[1] <= 2e-8 and delta[2] <= 2e-8,delta
            maxes[k]=[max(p,z) for p,z in zip(maxes[k],delta)]
        counts["OCCT"]+=1
        print(key,'valid closed one analytic solid with',nf,'faces, Euler',e)
    except Exception as e:
        counts["OCCT_fail"]+=1
        print(key,'external STEP failed',type(e).__name__,str(e))
print('OCCT',__version__,dict(counts),'max ΔV/A/C',maxes)

assert len(rows) == counts["native_exact"] == counts["OCCT"] == 16
assert not counts["OCCT_fail"]

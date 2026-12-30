"""Optional independent OCCT reading of the exact native variable-radius STEP export index. See README."""
import json, math, sys
from collections import Counter
from OCP import __version__ as version
from OCP.BRep import BRep_Tool
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepGProp import BRepGProp
from OCP.GProp import GProp_GProps
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.STEPControl import STEPControl_Reader
from OCP.TopAbs import TopAbs_VERTEX,TopAbs_EDGE,TopAbs_FACE,TopAbs_WIRE,TopAbs_SHELL,TopAbs_SOLID
from OCP.TopExp import TopExp, TopExp_Explorer
from OCP.TopTools import TopTools_IndexedMapOfShape
from OCP.TopoDS import TopoDS
def count(shape, kind):
    out=TopTools_IndexedMapOfShape()
    TopExp.MapShapes_s(shape,kind,out)
    return out.Extent()
def shapes(shape, kind):
    itr=TopExp_Explorer(shape,kind)
    while itr.More():
        yield itr.Current()
        itr.Next()
def measure(path):
    reader=STEPControl_Reader()
    assert Interface_Static.SetCVal_s("xstep.cascade.unit","M")
    assert reader.ReadFile(path)==IFSelect_RetDone, "STEP parse failure"
    assert reader.TransferRoots()==1, "expected one native model root"
    [solid]=list(shapes(reader.OneShape(),TopAbs_SOLID))
    assert BRepCheck_Analyzer(solid).IsValid(),"invalid OCCT solid"
    [shell]=shapes(solid,TopAbs_SHELL)
    assert BRep_Tool.IsClosed_s(TopoDS.Shell_s(shell))
    euler=count(solid,TopAbs_VERTEX)-count(solid,TopAbs_EDGE)+sum(2-count(f,TopAbs_WIRE) for f in shapes(solid,TopAbs_FACE))
    v,a=GProp_GProps(), GProp_GProps()
    BRepGProp.VolumeProperties_s(solid,v,1e-12,True)
    BRepGProp.SurfaceProperties_s(solid,a,Eps=1e-14)
    c=v.CentreOfMass()
    return v.Mass(),a.Mass(),(c.X(),c.Y(),c.Z()),euler
rows=json.load(open(sys.argv[1],encoding="utf-8"))
counts=Counter()
failures=Counter()
maxima=[0.,0.,0.]
for row in rows:
    if row["error"]:
        counts["native_failed"] += 1
        failures[("native",row["error"])] += 1
    else:
        counts["native_exact"] += 1
    try:
        v,a,c,chi=measure(row["file"])
        e=row["expected"]
        d=[abs(v-e["volume"]),abs(a-e["area"]),math.dist(c,tuple(e["centroid"][k] for k in "xyz"))]
        assert chi==e["euler"],f"unexpected Euler {chi}"
        assert all(x<=t for x,t in zip(d,[1e-8,2e-8,2e-8])), f"out-of-budget (V,A,C): {d}"
        counts["OCCT_pass"]+=1
        maxima=[max(a,b) for a,b in zip(maxima,d)]
    except Exception as exc:
        counts["OCCT_fail"]+=1
        failures[("OCCT",str(exc))]+=1
print("OCCT",version,"(coordinates in metres)")
print(dict(counts),"maximum successful Delta V/A/C",maxima)
for key,n in failures.items(): print(n,*key)

if len(rows) != 16 or counts["native_exact"] != 16 or counts["OCCT_pass"] != 16:
    raise SystemExit("variable STEP cross-kernel gate failed")

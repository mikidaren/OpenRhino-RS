"""Optional independent OCCT reading of the exact native annular stock and open Shell STEP export index. See README."""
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
keys = {(stage, i, schema) for stage in ("stock","shell") for i in range(12) for schema in ("AP214","AP242")}
seen = set()
counts=Counter()
failures=Counter()
maxima=[0.,0.,0.]
for row in rows:
    key = (row["stage"], row["index"], row["schema"])
    assert key in keys and key not in seen, key
    seen.add(key)
    assert row["written"] and row["byte_exact"] and row["step_reexport_bytes_equal"], row
    counts[row["stage"] + "_samples"] += 1
    if row["byte_exact"]:
        counts[row["stage"] + "_archive_bytes_exact"] += 1
    if row["error"]:
        counts["native_failed"] += 1
        failures[("native",row["error"])] += 1
    else:
        counts[row["stage"] + "_native_exact"] += 1
        counts["native_exact"] += 1
    if not row["written"]:
        counts["export_unavailable"] += 1
        continue
    try:
        v,a,c,chi=measure(row["file"])
        e=row["expected"]
        if row["stage"] == "stock":
            recipe = row["recipe"]
            ox, oy, oz = (recipe["origin"][k] for k in "xyz")
            h = recipe["input_z"][1] - recipe["input_z"][0]
            def rectangle(ring):
                lo, hi = tuple(map(min, *ring)), tuple(map(max, *ring))
                w, d = (b-a for a,b in zip(lo,hi))
                return w*d, 2*(w+d), ((lo[0]+hi[0])/2, (lo[1]+hi[1])/2)
            ao, po, co = rectangle(recipe["input_profile"])
            ah, ph, ch = rectangle(recipe["input_hole"])
            net = ao - ah
            e = dict(volume=net*h, area=2*net+(po+ph)*h, euler=0,
                centroid={"x":ox+(ao*co[0]-ah*ch[0])/net, "y":oy+(ao*co[1]-ah*ch[1])/net, "z":oz+h/2})
        d=[abs(v-e["volume"]),abs(a-e["area"]),math.dist(c,tuple(e["centroid"][k] for k in "xyz"))]
        assert chi==e["euler"],f"unexpected Euler {chi}"
        assert all(x<=t for x,t in zip(d,[1e-8,2e-8,2e-8])), f"out-of-budget (V,A,C): {d}"
        counts[row["stage"] + "_OCCT_pass"] += 1
        counts["OCCT_pass"]+=1
        maxima=[max(a,b) for a,b in zip(maxima,d)]
    except Exception as exc:
        counts["OCCT_fail"]+=1
        failures[("OCCT",str(exc))]+=1
print("OCCT",version,"(coordinates in metres)")
print(dict(counts),"maximum successful Delta V/A/C",maxima)
for key,n in failures.items(): print(n,*key)

if seen != keys or len(rows) != 48 or counts["native_exact"] != 48 or counts["OCCT_pass"] != 48:
    raise SystemExit("annular stock/open Shell STEP cross-kernel gate incomplete")

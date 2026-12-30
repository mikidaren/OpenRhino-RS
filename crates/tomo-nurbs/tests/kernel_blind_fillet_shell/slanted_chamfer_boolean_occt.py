"""Independent OCCT on real transverse Boolean fixtures. No kernel geometry imported."""
from collections import Counter
from json import load
from math import dist
from sys import argv
from fillet_occt import OCP, edge_at, entities
from OCP.BRep import BRep_Tool
from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
from OCP.BRepBuilderAPI import BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeFace
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer
from OCP.BRepGProp import BRepGProp
from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism, BRepPrimAPI_MakeBox
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_EDGE,TopAbs_FACE,TopAbs_SHELL,TopAbs_SOLID,TopAbs_VERTEX
from OCP.TopoDS import TopoDS
from OCP.gp import gp_Ax2,gp_Dir,gp_Pnt,gp_Vec

def xyz(p): return tuple(p[k] for k in 'xyz')
def vol(b):
    n=GProp_GProps()
    BRepGProp.VolumeProperties_s(b,n)
    return n.Mass()
def closed(b):
    solids=entities(b,TopAbs_SOLID)
    assert len(solids)==1
    b=solids[0]
    shells=entities(b,TopAbs_SHELL)
    assert len(shells)==1 and BRep_Tool.IsClosed_s(TopoDS.Shell_s(shells[0])) and BRepCheck_Analyzer(b).IsValid()
    assert len(entities(b,TopAbs_VERTEX))-len(entities(b,TopAbs_EDGE))+len(entities(b,TopAbs_FACE))==2
    return b
worst=[0.,0.,0.]
counts=Counter()
seen=set()
for r in load(open(argv[1])):
    key=(r["index"],r["chamfered"])
    assert key not in seen and key[0] in range(8), key
    seen.add(key)
    s=r['stock_setup']; source=s['profile']; frame=source['frame']
    o,x,y=[xyz(frame[k]) for k in ('origin','x_axis','y_axis')]
    d=xyz(s['displacement'])
    corners=[tuple(o[j]+x[j]*uv[0]+y[j]*uv[1] for j in range(3)) for uv in [a['start'] for a in source['outer']]]
    poly=BRepBuilderAPI_MakePolygon()
    for p in corners:poly.Add(gp_Pnt(*p))
    poly.Close()
    stock=closed(BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(poly.Wire()).Face(),gp_Vec(*d)).Shape())
    p=corners[0]; z=tuple(a+b for a,b in zip(p,d))
    if r['chamfered']:
        e=BRepFilletAPI_MakeChamfer(stock)
        e.Add(r['native_chamfer']['distance'],edge_at(stock,p,z))
        e.Build(); assert e.IsDone()
        stock=closed(e.Shape())
    c=r['cutter']; pl=c['placement']
    tool=closed(BRepPrimAPI_MakeBox(gp_Ax2(gp_Pnt(*xyz(pl['origin'])),gp_Dir(*xyz(pl['normal'])),gp_Dir(*xyz(pl['x_axis']))), c['width'], c['depth'],c['height']).Shape())
    res=BRepAlgoAPI_Cut(stock,tool)
    assert res.IsDone()
    m0=vol(stock); m1=vol(closed(res.Shape()))
    delta=[abs(p-q) for p,q in zip([m0,m0-m1,m1],[r['expected']['before'],r['expected']['removed'],r['expected']['retained']])]
    assert max(delta)<1e-7
    if r['outcome']['status']=='published':assert abs(m1-r['outcome']['volume'])<1e-7
    counts[r['chamfered'],r['outcome']['status']]+=1
    worst=[max(a,b) for a,b in zip(worst,delta)]
    print(r['index'],r['chamfered'], 'native',r['outcome']['status'],'OCCT closed V retained/removed',m1,m0-m1,'oracle Δ',delta)
print('OCCT',OCP.__version__,dict(counts),'worst Δ stock/removed/retained',worst)

assert len(seen) == 16 and counts == {(False, "published"): 8, (True, "published"): 8}, counts

"""Independent analytic solid verification of actual I1 STEP output.

Run with FreeCAD's Python environment, passing kind=STEP_path for each
actual exported file, or --raw frame_stream kind=frame_tag. Units are metres
in the analytical oracle; FreeCAD imports the STEP length unit into mm.
"""
import sys
import struct
import json
import hashlib
import math
import tempfile
import itertools
from pathlib import Path
from collections import Counter

import FreeCAD as App
import Part

P = math.pi


def frames(raw):
    d = {}
    i = 0
    while i < len(raw):
        def field():
            nonlocal i
            assert i + 8 <= len(raw)
            n = struct.unpack_from("<Q", raw, i)[0]
            i += 8
            assert i + n <= len(raw)
            v = raw[i:i+n]
            i += n
            return v
        k = field().decode()
        assert k not in d
        d[k] = field()
    assert i == len(raw)
    return d


def expected(kind):
    if kind == "star":
        dims = (8., 6., 4.)
        r = 1.
        L, W, H = dims
        S = sum(dims)
        v = L*W*H-r*r*(1-P/4)*(S-3*r)-r**3*(1-P/6)
        a = 2*(L*W+L*H+W*H)+(P/2-2)*r*S-P*r*r/4
        c = []
        for i, l in enumerate(dims):
            m = (r**4*(.5-5*P/48)
                 +r*r*(1-P/4)*(l*l-r*r)/2
                 +r**3*(5/6-P/4)*sum(q-r for j,q in enumerate(dims) if j != i))
            c.append((L*W*H*l/2-m)/v)

        def pred(p):
            z = sum(max(r-x, 0.)**2 for x in p)-r*r
            return all(0 < x < l for x,l in zip(p,dims)) and z < 0, min(
                abs(z), *(abs(x) for x in p), *(abs(x-l) for x,l in zip(p,dims)))
        probes = itertools.product(*[[-.125,.125,.3,.35,.4,.5,.6,.75,.9,1.125,l/2,l-.125,l+.125] for l in dims])
        return v,a,c,(0,0,0,*dims),pred,probes,{"Plane":6,"Cylinder":3,"Sphere":1}
    if kind == "nonbox":
        v = 1429/96
        a = 183/8+191*math.sqrt(2)/16
        c = [31197/22864,31197/22864,23969/22864]
        def pred(p):
            x,y,z=p
            g=[x,y,z,4-x-y,2-z,x+y-.5,x+z-.5,y+z-.5]
            return min(g)>0,min(map(abs,g))
        probes=itertools.product([-.125,.125,.3,.4,.6,1.,1.5,2.,2.5,3.5,3.875,4.125],
                                 [-.125,.125,.3,.4,.6,1.,1.5,2.,2.5,3.5,3.875,4.125],
                                 [-.125,.125,.3,.4,.6,1.,1.5,1.875,2.125])
        return v,a,c,(0,0,0,4,4,2),pred,probes,{"Plane":8}
    if kind == "nonbox-round":
        r=.5
        d=r*r*(1-P/4)
        a2=8-d
        cxy=(32/3-r**3*(5/6-P/4))/a2
        perimeter=8+4*math.sqrt(2)-2*r+P*r/2
        v=2*a2
        a=2*a2+2*perimeter
        def pred(p):
            x,y,z=p
            round_delta=max(r-x,0.)**2+max(r-y,0.)**2-r*r
            cuts=[x,y,z,4-x-y,2-z,-round_delta]
            return min(cuts)>0,min(map(abs,cuts))
        probes=itertools.product([-.125,.125,.2,.3,.4,.6,1.,1.5,2.,2.5,3.5,3.875,4.125],
                                 [-.125,.125,.2,.3,.4,.6,1.,1.5,2.,2.5,3.5,3.875,4.125],
                                 [-.125,.125,.3,.4,.6,1.,1.5,1.875,2.125])
        return v,a,[cxy,cxy,1.],(0,0,0,4,4,2),pred,probes,{"Plane":5,"SurfaceOfExtrusion":1}
    assert kind in ("fillet","chamfer","mixed")
    R,H,db,dt=2.,5.,.25,.5
    def end(d,fillet):
        q=R-d
        if not fillet:
            return R*d*d-d**3/3,R*d**3/3-d**4/12,P*(2*R-d)*d*math.sqrt(2)
        loss=R*R*d-(q*q*d+P*q*d*d/2+2*d**3/3)
        m=R*R*d*d/2-(q*q*d*d/2+2*q*d**3/3+d**4/4)
        return loss,d*loss-m,2*P*d*(P*q/2+d)
    fb=kind!="chamfer"
    ft=kind=="fillet"
    vb,mb,ab=end(db,fb)
    vt,mt,at=end(dt,ft)
    den=R*R*H-vb-vt
    v=P*den
    a=P*((R-db)**2+(R-dt)**2)+2*P*R*(H-db-dt)+ab+at
    c=[0,0,(R*R*H*H/2-mb-H*vt+mt)/den]
    def pred(p):
        x,y,z=p
        rho=math.hypot(x,y)
        lim=R
        for depth,d,fil in ((z,db,fb),(H-z,dt,ft)):
            if 0 <= depth < d:
                lim=R-d+(math.sqrt(max(0,d*d-(depth-d)**2)) if fil else depth)
        return 0<z<H and rho<lim,min(abs(z),abs(H-z),abs(rho-lim))
    probes=((r*math.cos(t),r*math.sin(t),z)
            for z in [-.125,.03125,.125,.1875,.3125,2.5,4.375,4.625,4.8125,4.9375,5.125]
            for r in [0,1,1.45,1.55,1.65,1.75,1.85,1.95,2.05]
            for t in [0,P/2,P,3*P/2,P/4])
    faces={"Plane":2,"Cylinder":1,"Toroid":int(fb)+int(ft),"Cone":int(not fb)+int(not ft)}
    return v,a,c,(-R,-R,0,R,R,H),pred,probes,{k:v for k,v in faces.items() if v}


def check(kind,p):
    v,a,c,bbox,pred,probes,wantfaces=expected(kind)
    s=Part.read(str(p))
    solid=s.Solids[0] if len(s.Solids)==1 else None
    out={"file":p.name,"sha256":hashlib.sha256(p.read_bytes()).hexdigest(),
         "bytes":p.stat().st_size,"freecad_version":App.Version()[:3],
         "expected_vac":[v,a,c],"valid":bool(s.isValid()),"solids":len(s.Solids),
         "shells":len(s.Shells),"closed":bool(solid and solid.isClosed()),
         "topology":[len(s.Vertexes),len(s.Edges),len(s.Faces)],
         "face_types":dict(Counter(type(x.Surface).__name__ for x in s.Faces)),
         "failures":[]}
    if solid is None:
        return {**out,"failures":["not_one_solid"]}
    # OCCT's default bounding box is a conservative enclosure (the torus
    # in particular has a larger box). Use its non-tessellated optimal
    # geometry bound for comparison, retain both independently measured.
    rough=solid.BoundBox
    B=solid.optimalBoundingBox(False,False)
    actual=[solid.Volume/1e9,solid.Area/1e6,[q/1000 for q in solid.CenterOfMass]]
    six=lambda b:[q/1000 for q in (b.XMin,b.YMin,b.ZMin,b.XMax,b.YMax,b.ZMax)]
    bounds=six(B)
    out.update(actual_vac=actual,bounds_m=bounds,conservative_default_bounds_m=six(rough),expected_bounds_m=bbox)
    tests={"valid_closed_single_shell":out["valid"] and out["closed"] and out["shells"]==1,
           "volume_1e-6":abs(actual[0]-v)<=1e-6,
           "area_1e-6":abs(actual[1]-a)<=1e-6,
           "centroid_1e-6":max(abs(x-y) for x,y in zip(actual[2],c))<=1e-6,
           "metric_bounds_1e-6":max(abs(x-y) for x,y in zip(bounds,bbox))<=1e-6,
           "actual_analytic_face_types":out["face_types"]==wantfaces}
    if kind=="nonbox-round":
        faces=[f for f in s.Faces if type(f.Surface).__name__=="SurfaceOfExtrusion"]
        if len(faces)!=1:
            tests["exact_circular_extrusion"]=False
        else:
            f=faces[0]
            curve=f.Surface.BasisCurve
            out["actual_circular_extrusion"]={"basis":type(curve).__name__,
                "radius_m":curve.Radius/1000,
                "center_m":[v/1000 for v in curve.Center],
                "axis":list(curve.Axis),"direction":list(f.Surface.Direction),
                "parameter_range":list(f.ParameterRange)}
            tests["exact_circular_extrusion"]=(type(curve).__name__=="Circle"
                and abs(curve.Radius/1000-.5)<1e-9
                and max(abs(a-b) for a,b in zip(out["actual_circular_extrusion"]["center_m"],(.5,.5,0.)))<1e-9
                and list(curve.Axis)==[0.,0.,1.]
                and list(f.Surface.Direction)==[0.,0.,1.]
                and max(abs(a-b) for a,b in zip(f.ParameterRange,(0.,P/2,0.,2000.)))<1e-9)
    checked=0
    bad=[]
    counts=[0,0]
    for p0 in probes:
        want,margin=pred(p0)
        if margin<1e-4:
            continue
        checked+=1
        counts[int(want)]+=1
        got=bool(solid.isInside(App.Vector(*(1000*x for x in p0)),1e-5,False))
        if got!=want:
            bad.append({"p_m":p0,"expected":want,"actual":got})
    out.update(probes=checked,probe_outside_inside_counts=counts,probe_mismatches=bad)
    tests["material_probes"]=not bad and min(counts)>0
    out["checks"]=tests
    out["failures"]=[k for k,v in tests.items() if not v]
    return out


def main(args):
    rawframes=None
    if args and args[0]=="--raw":
        rawframes=frames(Path(args[1]).read_bytes())
        args=args[2:]
    assert args
    reports=[]
    with tempfile.TemporaryDirectory() as t:
        for i,spec in enumerate(args):
            kind,p=spec.split("=",1)
            if rawframes is not None:
                fn=Path(t)/f"{i}-{kind}.step"
                fn.write_bytes(rawframes[p])
            else:
                fn=Path(p)
            try:
                r=check(kind,fn)
            except Exception as e:
                r={"file":str(fn),"failures":["exception"],"error":repr(e)}
            r["kind"]=kind
            r["artifact_ref"]=p
            reports.append(r)
    print(json.dumps({"scope":"actual independent STEP metric, analytic support and material probes",
                      "results":reports,"all_passed":all(not x["failures"] for x in reports)},indent=2))
    return int(any(x["failures"] for x in reports))


if __name__=="__main__":
    sys.exit(main(sys.argv[1:]))

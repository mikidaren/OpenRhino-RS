"""Independent OCCT comparison using CadQuery/OCP, optional outside Rust CI.

Emit exact native command/recipe rows:
    TOMO_KERNEL_BLIND_ORACLE_ROWS=1 cargo test --locked -p tomo-nurbs --test kernel_blind_fillet_shell shell:: -- --nocapture --test-threads=1 > shell.log 2>&1

Replay the equivalent geometric recipes and compare to observed mass:
    python3 crates/tomo-nurbs/tests/kernel_blind_fillet_shell/shell_occt.py shell.log

This verifies shell geometry, not STEP export, preview rendering or history.
A native refusal is still a refusal even if OCCT constructs the same geometry.
"""
import json
import math
import sys
from collections import Counter
from pathlib import Path
import cadquery as cq
import OCP

V = cq.Vector

def vec(raw): return V(raw["x"],raw["y"],raw["z"])

def prism(profile,hole,origin,sweep,z):
    offset=origin+sweep.multiply(z[0]/sweep.z)
    def wire(ring):
        return cq.Wire.makePolygon([offset+V(x,y,0) for x,y in ring],close=True)
    return cq.Solid.extrudeLinear(wire(profile),[wire(hole)] if hole else [],
                                  sweep.multiply((z[1]-z[0])/sweep.z))

def affine(diagram,limits):
    origin=vec(diagram["origin"])
    e=list(map(vec,diagram["edges"]))
    (a,b),(c,d),(lo,hi)=limits
    points=[origin+e[0].multiply(x)+e[1].multiply(y)+e[2].multiply(lo)
            for x,y in ((a,c),(b,c),(b,d),(a,d))]
    return cq.Solid.extrudeLinear(cq.Wire.makePolygon(points,close=True),[],
                                  e[2].multiply(hi-lo))

def shape(recipe):
    kind=recipe["kind"]
    if kind=="affine_cell":
        host=affine(recipe,recipe["outer"])
        return host.cut(affine(recipe,recipe["inner"])) if recipe.get("inner") else host
    assert kind=="swept_profile",kind
    o=vec(recipe["origin"])
    w=vec(recipe["sweep"])
    part=prism(recipe["processed_profile"],recipe.get("processed_hole"),o,w,recipe["processed_z"])
    if recipe["subtract"]:
        return prism(recipe["input_profile"],recipe.get("input_hole"),o,w,recipe["input_z"]).cut(part)
    return part

def mass(s):
    assert s.isValid() and len(s.Solids())==1
    shells=s.Shells()
    assert all(sh.Closed() for sh in shells)
    euler=len(s.Vertices())-len(s.Edges())+sum(2-len(f.Wires()) for f in s.Faces())
    return s.Volume(),s.Area(),s.Center().toTuple(),euler,len(shells)-1

def compare(r,mass):
    return abs(r["volume"]-mass[0]),abs(r["area"]-mass[1]),math.dist(vec(r["centroid"]).toTuple(),mass[2])

if __name__=="__main__":
    counted=Counter()
    maxima={"recipe":[0.]*3,"native":[0.]*3}
    for file in sys.argv[1:]:
        for line in Path(file).read_text().splitlines():
            _,marker,payload=line.partition("kernel_blind_shell_oracle ")
            if not marker: continue
            r,_=json.JSONDecoder().raw_decode(payload)
            key=(r["class"],r["index"])
            m=mass(shape(r["recipe"]))
            assert m[3:] == (r["euler"],r["voids"]),(key,m[3:],r["euler"],r["voids"])
            for label,values in [("recipe",r["expected"]),("native",r.get("actual"))]:
                if values is None:continue
                error=compare(values,m)
                assert error[0]<=2e-8 and error[1]<=2e-8 and error[2]<=2e-8,(key,label,error)
                maxima[label]=[max(a,b) for a,b in zip(maxima[label],error)]
                counted[(r["class"],label)] += 1
    assert counted,"Requires shell witness rows"
    print("OCCT",OCP.__version__)
    print("Counts",sorted(counted.items()))
    print("Max |ΔV|/|ΔA|/|ΔC|",maxima)

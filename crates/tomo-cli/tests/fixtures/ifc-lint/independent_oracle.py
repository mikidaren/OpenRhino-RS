"""Independent optional lint oracle, schema/EXPRESS + realized (not production) geometry.

This detects engineering-profile defects separately from schema diagnostics.
IfcOpenShell is an external test dependency only; native importer admission
is intentionally not used. The parser and geometry engine are independent.
"""
import argparse
import collections
import hashlib
import json
import math
import time
from pathlib import Path
import ifcopenshell as I
import ifcopenshell.geom as G
import ifcopenshell.validate as V
import ifcopenshell.util.shape as S
import ifcopenshell.util.unit as U

def inspect(path, linear_deflection=None, angular_deflection=None):
    start=time.perf_counter()
    original=path.read_bytes()
    logger=V.json_logger()
    # File path captures parser errors that a previously opened model would hide.
    V.validate(str(path),logger,express_rules=True)
    issues=[]
    def issue(code,e,detail=""):
        issues.append({"code":code,"row":e.id() if e else None,
                       "class":e.is_a() if e else None,"detail":detail})
    try:
        f=I.open(str(path))
    except Exception as exc:
        return {"linear_deflection_m":opts.get("mesher-linear-deflection"),"angular_deflection_rad":opts.get("mesher-angular-deflection"),
            "schema_diagnostics":len(logger.statements),"issues":[{"code":"parse", "detail":str(exc)}]}
    if f.schema not in ("IFC4","IFC2X3"):
        issue("schema_outside_profile",None,f.schema)
    projects=f.by_type("IfcProject")
    if len(projects)!=1: issue("invalid_spatial_tree",None,"project count")
    assignment=projects[0].UnitsInContext if len(projects)==1 else None
    length=[] if assignment is None else [u for u in assignment.Units if getattr(u,"UnitType",None)=="LENGTHUNIT"]
    unit=None
    if len(length)==1 and length[0].is_a("IfcSIUnit") and length[0].Name=="METRE" and length[0].Prefix in (None,"MILLI"):
        unit=U.calculate_unit_scale(f)
    else:
        issue("missing_or_invalid_length_unit",assignment,"explicit SI metre or millimetre required")
    expected_tree={"IfcSite":"IfcProject","IfcBuilding":"IfcSite","IfcBuildingStorey":"IfcBuilding"}
    for name,parent in expected_tree.items():
        entities=f.by_type(name)
        if not entities: issue("invalid_spatial_tree",None,"missing "+name)
        for e in entities:
            rels=e.Decomposes
            if len(rels)!=1 or not rels[0].RelatingObject or not rels[0].RelatingObject.is_a(parent):
                issue("invalid_spatial_tree",e,"missing expected "+parent)
    # Traverse placement links without attempting recursive external geometry
    # realization for cyclic chains. A cyclic Model is intentionally not sent
    # to an external kernel that might recurse indefinitely.
    cyclic=set()
    done=set()
    for p in f.by_type("IfcLocalPlacement"):
        chain={}
        here=p
        while here is not None and here.is_a("IfcLocalPlacement") and here.id() not in done:
            n=here.id()
            if n in chain:
                loop=set(list(chain)[chain[n]:])
                cyclic.update(loop)
                break
            chain[n]=len(chain)
            here=here.PlacementRelTo
        done.update(chain)
    for n in sorted(cyclic): issue("placement_cycle",f.by_id(n))
    relation_broken=False
    for r in f.by_type("IfcRelVoidsElement"):
        if not r.RelatingBuildingElement or not r.RelatedOpeningElement or not r.RelatedOpeningElement.is_a("IfcOpeningElement"):
            issue("bad_opening_relation",r);relation_broken=True
    for r in f.by_type("IfcRelFillsElement"):
        if not r.RelatingOpeningElement or not r.RelatedBuildingElement or not r.RelatingOpeningElement.is_a("IfcOpeningElement"):
            issue("bad_opening_relation",r);relation_broken=True
    for o in f.by_type("IfcOpeningElement"):
        if len(o.VoidsElements)!=1:
            issue("bad_opening_relation",o,"opening has no unique material host")
            relation_broken=True
    def spatial_owner(e):
        visited=set()
        while e is not None and e.id() not in visited:
            if e.is_a("IfcBuildingStorey"):return e
            visited.add(e.id())
            containers=getattr(e,"ContainedInStructure",())
            parents=getattr(e,"Decomposes",())
            if len(containers)+len(parents)!=1:return None
            e=containers[0].RelatingStructure if containers else parents[0].RelatingObject
        return None
    opts=G.settings()
    opts.set("use-world-coords",True)
    opts.set("convert-back-units",False)
    opts.set("weld-vertices",True)
    if linear_deflection is not None: opts.set("mesher-linear-deflection",linear_deflection)
    if angular_deflection is not None: opts.set("mesher-angular-deflection",angular_deflection)
    shapes=[]
    counts=collections.Counter()
    products=f.by_type("IfcElement")
    represented_parents=0
    for e in products:
        counts[e.is_a()]+=1
        if not e.is_a("IfcOpeningElement") and spatial_owner(e) is None:
            issue("orphan_product",e,"no spatial ownership through direct containment or aggregate")
        reps=[] if e.Representation is None else [r for r in e.Representation.Representations if r.RepresentationIdentifier=="Body" and r.Items]
        aggregate=any(r.is_a("IfcRelAggregates") and r.RelatedObjects for r in e.IsDecomposedBy)
        if not reps:
            if aggregate:
                represented_parents+=1
            else:
                issue("missing_body",e,"no actual 3D Body representation")
            continue
        # Do not let a reader's automatic sewing or repair hide a source shell
        # that declares itself closed but has an open edge graph.
        open_source=False
        for rep in reps:
            for item in rep.Items:
                if not item.is_a("IfcFacetedBrep"):continue
                shell=item.Outer
                directed=collections.Counter()
                supported=True
                for face in shell.CfsFaces:
                    for bound in face.Bounds:
                        if not bound.Bound.is_a("IfcPolyLoop"):
                            supported=False
                            break
                        ids=[p.id() for p in bound.Bound.Polygon]
                        if not bound.Orientation: ids.reverse()
                        directed.update(zip(ids,ids[1:]+ids[:1]))
                if supported and (not directed or any(a==b or n!=1 or directed[b,a]!=1 for (a,b),n in directed.items())):
                    issue("unclosed_shell",e,"declared closed shell has boundary or conflicting edge uses")
                    open_source=True
        if cyclic or relation_broken or unit is None or open_source:
            continue
        try:
            shape=G.create_shape(opts,e)
            geo=shape.geometry
            triangles=S.get_faces(geo)
            vertices=S.get_vertices(geo)
            directed=collections.Counter((int(t[j]),int(t[(j+1)%3])) for t in triangles for j in range(3))
            volume=float(S.get_volume(geo))
            if not len(triangles) or any(a==b or n!=1 or directed[b,a]!=1 for (a,b),n in directed.items()):
                issue("unclosed_realized_shape",e)
            elif not math.isfinite(volume) or volume<=0.:
                issue("degenerate_realized_shape",e)
            else:
                shapes.append({"row":e.id(),"guid":e.GlobalId,"name":e.Name,"class":e.is_a(),
                    "volume_m3":volume,"bbox_m":[vertices.min(axis=0).tolist(),vertices.max(axis=0).tolist()]})
        except Exception as exc:
            issue("external_geometry_unverified",e,str(exc))
    assert path.read_bytes()==original
    return {"schema":f.schema,"oracle":I.version,"bytes":len(original),"sha256":hashlib.sha256(original).hexdigest(),
            "linear_deflection_m":opts.get("mesher-linear-deflection"),"angular_deflection_rad":opts.get("mesher-angular-deflection"),
            "schema_diagnostics":len(logger.statements),"schema_examples":[str(s.get("message",s)) for s in logger.statements[:5]],
            "length_scale":unit,"product_counts":counts,"represented_assembly_parents":represented_parents,
            "closed_realized_shapes":len(shapes),"shapes":shapes,"issues":issues,"seconds":time.perf_counter()-start}

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("file",type=Path)
    p.add_argument("--expect",help="Expected engineering-profile code, or clean")
    p.add_argument("--linear-deflection",type=float,help="External triangulated witness deflection in metres")
    p.add_argument("--angular-deflection",type=float,help="External triangulated witness angular deflection in radians")
    a=p.parse_args()
    result=inspect(a.file,a.linear_deflection,a.angular_deflection)
    print(json.dumps(result,indent=2,default=str))
    if a.expect=="clean":
        assert not result["issues"] and result["schema_diagnostics"]==0
    elif a.expect:
        assert a.expect in {x["code"] for x in result["issues"]}

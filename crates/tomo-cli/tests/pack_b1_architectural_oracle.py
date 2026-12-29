#!/usr/bin/env python3
"""Optional independent IFC4/EXPRESS + realized geometry validation for actual B1 CLI fixture."""
import argparse
import collections
import hashlib
import json
import math
import time
from pathlib import Path

def validate(path, expected_path):
    import ifcopenshell as i
    import ifcopenshell.geom as g
    import ifcopenshell.guid as guid
    import ifcopenshell.util.shape as s
    import ifcopenshell.util.unit as unit
    import ifcopenshell.validate as v
    start = time.perf_counter()
    expected = json.loads(expected_path.read_text())
    logger=v.json_logger()
    v.validate(str(path),logger,express_rules=True)
    assert not logger.statements,logger.statements[:3]
    f=i.open(str(path))
    assert f.schema=="IFC4" and unit.calculate_unit_scale(f)==1.
    roots=f.by_type("IfcRoot")
    assert len({x.GlobalId for x in roots})==len(roots)
    products={x.Name:x for x in f.by_type("IfcElement") if not x.is_a("IfcFeatureElement")}
    openings={x.Name:x for x in f.by_type("IfcOpeningElement")}
    assert set(products)=={x["name"] for x in expected["products"]}
    assert set(openings)=={x["name"] for x in expected["openings"]}
    assert len(f.by_type("IfcElement"))==len(products)+len(openings)
    def compressed(uuid):
        return guid.compress(uuid.replace("-",""))
    def storey(e):
        seen=set()
        while e is not None:
            assert e.id() not in seen
            seen.add(e.id())
            if e.is_a("IfcBuildingStorey"):
                return e.Name
            containers=e.ContainedInStructure
            parents=e.Decomposes
            assert len(containers)+len(parents)==1,(e.Name,containers,parents)
            e=containers[0].RelatingStructure if containers else parents[0].RelatingObject
        raise AssertionError("unbound storey")
    opts=g.settings()
    opts.set("use-world-coords",True)
    opts.set("convert-back-units",False)
    opts.set("weld-vertices",True)
    volumes={}
    classes=collections.Counter()
    def geometry(e,want):
        assert e.Representation and any(r.RepresentationIdentifier=="Body" and r.Items
              for r in e.Representation.Representations),e.Name
        # Keep the owning shape alive; IfcOpenShell's geometry wrapper is borrowed.
        shape=g.create_shape(opts,e); geo=shape.geometry
        faces=s.get_faces(geo)
        edges=collections.Counter((int(f[j]),int(f[(j+1)%3])) for f in faces for j in range(3))
        assert len(faces)>0 and all(a!=b and k==1 and edges[b,a]==1 for (a,b),k in edges.items()),e.Name
        volume=float(s.get_volume(geo))
        assert math.isfinite(volume) and volume>0 and math.isclose(volume,want,abs_tol=1e-7,rel_tol=1e-8),(e.Name,volume,want)
        volumes[e.Name]=volume
    for x in expected["products"]:
        e=products[x["name"]]
        assert e.is_a()==x["class"] and e.GlobalId==compressed(x["uuid"]),e.Name
        assert e.PredefinedType==x["predefined_type"],(e.Name,e.PredefinedType)
        assert storey(e)==x["storey"],e.Name
        classes[e.is_a()]+=1
        if x["parent"] is not None:
            assert not e.ContainedInStructure and len(e.Decomposes)==1 and e.Decomposes[0].RelatingObject.Name==x["parent"],e.Name
        else:
            assert len(e.ContainedInStructure)==1 and not e.Decomposes,e.Name
            assert e.ContainedInStructure[0].GlobalId==compressed(x["containment_uuid"]),e.Name
        if "members" in x:
            assert not e.Representation, f"{e.Name}: duplicate aggregate body"
            rels=e.IsDecomposedBy
            assert len(rels)==1 and rels[0].is_a("IfcRelAggregates")
            assert rels[0].GlobalId==compressed(x["aggregation_uuid"]),e.Name
            assert {m.Name for m in rels[0].RelatedObjects}==set(x["members"]),e.Name
        else:
            geometry(e,x["volume_m3"])
    assert len(f.by_type("IfcRelVoidsElement"))==len(openings)
    assert len(f.by_type("IfcRelFillsElement"))==len(openings)
    for x in expected["openings"]:
        e=openings[x["name"]]
        assert e.GlobalId==compressed(x["uuid"]) and e.PredefinedType=="OPENING"
        assert len(e.VoidsElements)==len(e.HasFillings)==1
        void=e.VoidsElements[0]; fill=e.HasFillings[0]
        assert void.RelatingBuildingElement.Name==x["host"] and void.GlobalId==compressed(x["void_uuid"])
        assert fill.RelatedBuildingElement.Name==x["fill"] and fill.GlobalId==compressed(x["fill_uuid"])
        geometry(e,x["volume_m3"])
    assert len(f.by_type("IfcRelAggregates"))==6 # project/site/building/storey + three assemblies
    return {"schema":f.schema,"oracle":i.version,"diagnostics":0,"bytes":path.stat().st_size,
            "sha256":hashlib.sha256(path.read_bytes()).hexdigest(),"products":len(products),
            "assemblies":sum("members" in x for x in expected["products"]),"openings":len(openings),
            "closed_shapes":len(volumes),"classes":classes,"volumes_m3":volumes,"seconds":time.perf_counter()-start}

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("ifc",type=Path)
    p.add_argument("expected",type=Path)
    a=p.parse_args()
    print(json.dumps(validate(a.ifc,a.expected),indent=2))

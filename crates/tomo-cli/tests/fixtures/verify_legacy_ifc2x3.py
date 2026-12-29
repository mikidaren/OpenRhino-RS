"""Optional, independent IFC2X3 source/geometry oracle (IfcOpenShell + pytest)."""
import argparse, collections, hashlib, json, math, time
from pathlib import Path
import ifcopenshell as I
import ifcopenshell.geom as G
import ifcopenshell.validate as V
import ifcopenshell.util.shape as S
import ifcopenshell.util.unit as U

def validate(path, bundle_path=None, checkpoint_path=None):
    start=time.perf_counter()
    original=path.read_bytes()
    logger=V.json_logger()
    V.validate(str(path),logger,express_rules=True)
    assert not logger.statements,logger.statements[:5]
    model=I.open(str(path))
    assert model.schema=="IFC2X3"
    unit=U.calculate_unit_scale(model)
    assert unit in (1.,.001)
    assert U.calculate_unit_scale(model,"AREAUNIT")==U.calculate_unit_scale(model,"VOLUMEUNIT")==1.
    kinds={"IfcWallStandardCase":2,"IfcDoor":2,"IfcWindow":2,"IfcOpeningElement":4,
           "IfcDoorStyle":1,"IfcWindowStyle":1,"IfcPropertySet":12,"IfcElementQuantity":6,
           "IfcPhysicalQuantity":28,"IfcRelDefinesByType":2,"IfcRelVoidsElement":4,"IfcRelFillsElement":4}
    counts={k:len(model.by_type(k)) for k in kinds}
    assert counts==kinds
    roots=model.by_type("IfcRoot")
    assert len({o.GlobalId for o in roots})==len(roots)
    settings=G.settings()
    settings.set("use-world-coords",True)
    settings.set("convert-back-units",False)
    settings.set("weld-vertices",True)
    expected={"IfcWallStandardCase":2.4,"IfcDoor":.2,"IfcWindow":.1}
    products={e.Name:e for e in model.by_type("IfcElement")}
    assert len(products)==10
    physical=[]; shape_rows=[]; quantities=[]; properties=[]
    for name,e in products.items():
        if e.is_a("IfcOpeningElement"):
            target=.4 if name.startswith("Door") else .2
            assert len(e.VoidsElements)==len(e.HasFillings)==1
            host=e.VoidsElements[0].RelatingBuildingElement
            fill=e.HasFillings[0].RelatedBuildingElement
            assert host.Name=="Wall "+name[-1] and fill.Name==name.split()[0]+" "+name[-1]
        else:
            target=expected[e.is_a()]
            physical.append(e.GlobalId)
            assert len(e.ContainedInStructure)==1 and e.ContainedInStructure[0].RelatingStructure.is_a("IfcBuildingStorey")
            rels=e.IsDefinedBy
            psets=[r.RelatingPropertyDefinition for r in rels if r.is_a("IfcRelDefinesByProperties") and r.RelatingPropertyDefinition.is_a("IfcPropertySet")]
            qsets=[r.RelatingPropertyDefinition for r in rels if r.is_a("IfcRelDefinesByProperties") and r.RelatingPropertyDefinition.is_a("IfcElementQuantity")]
            assert len(psets)==2 and len(qsets)==1
            for p in psets:
                actual={v.Name:(v.NominalValue.is_a(),v.NominalValue.wrappedValue) for v in p.HasProperties}
                if p.Name=="Pset_IndependentFixture": assert actual=={"Finish":("IfcLabel","Generic")}
                else:
                    assert actual["IsExternal"]==("IfcBoolean",True)
                    if e.is_a("IfcWallStandardCase"): assert actual["LoadBearing"]==("IfcBoolean",True)
                    assert actual["Reference"][0]=="IfcLabel"
                properties.append({"product":name,"set":p.Name,"values":actual})
            qs={q.Name:(q.is_a(),q[3]) for q in qsets[0].Quantities}
            scaled={}
            for q,(kind,value) in qs.items():
                scaled[q]=value*unit if kind=="IfcQuantityLength" else value
            if e.is_a("IfcWallStandardCase"):
                assert qs["Length"][0]==qs["Width"][0]=="IfcQuantityLength"
                assert qs["FixtureCount"][0]=="IfcQuantityCount"
                assert qs["NetVolume"][0]=="IfcQuantityVolume"
                assert scaled=={"Length":5.,"Width":.2,"GrossSideArea":15.,"GrossVolume":3.,"NetVolume":2.4,"FixtureCount":2.}
                assert len(e.HasAssociations)==1 and e.HasAssociations[0].RelatingMaterial.is_a("IfcMaterialLayerSetUsage")
            else:
                assert e.is_a() in ("IfcDoor","IfcWindow")
                assert scaled["Volume"]==target
                typ=[r.RelatingType for r in rels if r.is_a("IfcRelDefinesByType")]
                assert len(typ)==1 and typ[0].is_a()==e.is_a()+"Style"
                assert typ[0].OperationType==("SINGLE_SWING_LEFT" if e.is_a("IfcDoor") else "SINGLE_PANEL")
            quantities.append({"product":name,"typed_values":qs,"normalized_values":scaled})
        assert e.Representation and any(r.RepresentationIdentifier=="Body" and r.Items for r in e.Representation.Representations)
        container=G.create_shape(settings,e); geo=container.geometry
        vol=float(S.get_volume(geo)); faces=S.get_faces(geo); vertices=S.get_vertices(geo)
        edges=collections.Counter((int(t[j]),int(t[(j+1)%3])) for t in faces for j in range(3))
        assert len(faces)>0 and all(a!=b and n==1 and edges[b,a]==1 for (a,b),n in edges.items()),name
        assert math.isclose(vol,target,rel_tol=1e-8,abs_tol=1e-8),(name,vol,target)
        shape_rows.append({"name":name,"guid":e.GlobalId,"class":e.is_a(),"volume_m3":vol,
                           "bbox_m":[vertices.min(axis=0).tolist(),vertices.max(axis=0).tolist()]})
    result={"schema":model.schema,"oracle":I.version,"length_scale":unit,"counts":counts,
            "sha256":hashlib.sha256(original).hexdigest(),"bytes":len(original),"express_diagnostics":0,
            "closed_shapes":len(shape_rows),"geometry":shape_rows,"properties":properties,"quantities":quantities}
    if bundle_path is not None:
        bundle=json.loads(bundle_path.read_bytes())
        assert bundle["source_format"]=="IFC2X3" and bundle["source_spf"].encode()==original
        assert bundle["body_count"]==6
        assert sorted(p["global_id"] for p in bundle["source_products"])==sorted(physical)
        assert len(bundle["openings"])==4 and all(o["filling"] is not None for o in bundle["openings"])
        # Independent row-by-row source evidence reconciliation. Compare the
        # parsed typed payload against IfcOpenShell's actual row attributes,
        # not only the counts or the bundled copy of the original text.
        def same_value(v, actual):
            t=v["type"]
            w=v.get("value")
            if t in ("null","derived"):
                return actual is None
            if t=="ref":
                return isinstance(actual,I.entity_instance) and actual.id()==w
            if t in ("string","integer","real"):
                return actual==w
            if t=="enum":
                return actual==w or (isinstance(actual,bool) and w==("T" if actual else "F"))
            if t=="list":
                return isinstance(actual,tuple) and len(actual)==len(w) and all(same_value(x,y) for x,y in zip(w,actual))
            if t=="typed":
                return (isinstance(actual,I.entity_instance) and actual.id()==0
                        and actual.is_a().upper()==w[0].upper() and len(w[1])==1
                        and same_value(w[1][0],actual.wrappedValue))
            raise AssertionError(f"unexpected source metadata encoding {t}")
        metadata=bundle["source_metadata_rows"]
        found={}
        for row in metadata:
            no=row["row"]
            obj=model.by_id(no)
            assert no not in found and obj.is_a().upper()==row["keyword"].upper()
            assert len(obj)==len(row["values"]),no
            assert all(same_value(v,obj[i]) for i,v in enumerate(row["values"])),(no,row)
            found[no]=obj
        for kind in ("IfcDoorStyle","IfcWindowStyle","IfcPropertySet","IfcElementQuantity","IfcPropertySingleValue","IfcPhysicalQuantity","IfcRelDefinesByType","IfcRelDefinesByProperties"):
            assert all(x.id() in found for x in model.by_type(kind)),kind
        if checkpoint_path is not None: assert bundle["checkpoint"].encode()==checkpoint_path.read_bytes()
        result["source_bundle_binding"]={"source_bytes_equal":True,"native_body_count":6,
                                         "source_product_guids_equal":True,"typed_source_metadata_rows_independently_matched":len(found),
                                         "checkpoint_bytes_equal":checkpoint_path is not None}
    assert path.read_bytes()==original
    result["seconds"]=time.perf_counter()-start
    return result

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("source",type=Path)
    parser.add_argument("--bundle",type=Path)
    parser.add_argument("--checkpoint",type=Path)
    a=parser.parse_args()
    print(json.dumps(validate(a.source,a.bundle,a.checkpoint),indent=2))

#!/usr/bin/env python3
"""Pack A independent evidence, using only synthetic fixtures."""
import argparse, collections, hashlib, json, math, resource, time
from pathlib import Path
def meta(p):
    with p.open("rb") as f:
        return {"bytes":p.stat().st_size,"sha256":hashlib.file_digest(f,"sha256").hexdigest()}
def generate(p,n,k):
    import ezdxf
    from ezdxf.units import MM
    ezdxf.options.write_fixed_meta_data_for_testing=True
    doc=ezdxf.new("R2013",units=MM); m=doc.modelspace()
    layers=[f"A-FLOOR-{i:02}-ARCHITECTURAL-PARTITION-GEOMETRY" for i in range(8)]
    for l in layers+["A-ANNOTATION"]: doc.layers.new(l)
    for i in range(n):
        x=(i%500)*509.0+.125; y=(i//500)*613.0+.375
        m.add_line((x,y,0.),(x+77.625,y+151.125,0.),dxfattribs={"layer":layers[i%8]})
    for i in range(k):
        m.add_text(f"GENERAL MODEL LABEL {i:06} / PARTITION PLAN REFERENCE",
                   dxfattribs={"layer":"A-ANNOTATION","height":2.5,"insert":(i%100*1100.,i//100*1100.,0.)})
    with p.open("x",encoding="utf-8",newline="\n") as f: doc.write(f)
    return {**meta(p),"generator":f"ezdxf {ezdxf.__version__}","lines":n,"labels":k}
def dxf(p,d,n,k,minimum):
    import ezdxf
    md=meta(p); assert md["bytes"]>=minimum,md
    doc=ezdxf.readfile(p); audit=doc.audit()
    assert not audit.errors and not audit.fixes,(audit.errors[:2],audit.fixes[:2])
    line={e.dxf.handle:e for e in doc.modelspace().query("LINE")}
    label={e.dxf.handle:e for e in doc.modelspace().query("TEXT")}
    assert len(line)==n and len(label)==k
    idx=json.loads((d/"index.json").read_bytes())
    assert idx["source_sha256"]==md["sha256"] and idx["source_bytes"]==md["bytes"]
    assert [idx["source_record_count"],idx["curve_count"],idx["label_count"]]==[n+k,n,k],idx
    assert idx["metres_per_source_unit"]==0.001
    source={}; curves=set(); labels=set()
    def page(e):
        nom=Path(e["relative_path"]); assert nom.name==str(nom)
        b=(d/nom).read_bytes()
        assert len(b)==e["bytes"] and hashlib.sha256(b).hexdigest()==e["sha256"]
        return json.loads(b)
    for e in idx["geometry_pages"]:
        assert len(source)==e["record_offset"]
        for r in page(e)["report"]["source_records"]:
            assert r["ordinal"]==len(source)+1 and r["handle"] in (line if r["kind"]=="LINE" else label)
            source[r["ordinal"]]=r["handle"]
    for e in idx["geometry_pages"]:
        assert len(curves)==e["curve_offset"]
        for r in page(e)["report"]["curves"]:
            h=source[r["source_record"]]; assert h in line and h not in curves
            authored=line[h]
            native=r["curve"]
            assert native["kind"]=="line" and r["domain"]=={"min":0.0,"max":1.0},h
            for key in ("start","end"):
                p3=getattr(authored.dxf,key)
                assert all(math.isclose(native[key][axis], p3[i]*0.001, abs_tol=1e-10, rel_tol=0)
                           for i,axis in enumerate("xyz")),(h,key,native[key],tuple(p3))
            curves.add(h)
    for e in idx["label_pages"]:
        assert len(labels)==e["offset"]
        for r in page(e)["rows"]:
            h=r["source"]["handle"]
            assert h in label and h not in labels and r["raw_text"]==label[h].dxf.text
            labels.add(h)
    assert set(source.values())==set(line)|set(label) and curves==set(line) and labels==set(label)
    return {**md,"reader":f"ezdxf {ezdxf.__version__}","lines":n,"labels":k,"packetPages":len(idx["geometry_pages"])+len(idx["label_pages"]),"auditErrors":0,"auditFixes":0}
def ifc(p,n,minimum,volume,kind,express):
    import ifcopenshell as i, ifcopenshell.validate as v, ifcopenshell.geom as g, ifcopenshell.util.shape as s, ifcopenshell.util.unit as u
    import numpy as np
    md=meta(p); assert md["bytes"]>=minimum,md
    f=i.open(str(p)); assert f.schema=="IFC4"
    root=f.by_type("IfcRoot"); assert len({e.GlobalId for e in root})==len(root)
    products=[e for e in f.by_type("IfcElement") if not e.is_a("IfcFeatureElement")]
    assert len(products)==n and u.calculate_unit_scale(f)==1.
    lg=v.json_logger(); v.validate(f,lg,express_rules=express)
    assert not lg.statements,(len(lg.statements),lg.statements[:2])
    opts=g.settings(); opts.set("use-world-coords",True); opts.set("weld-vertices",True)
    vols=[]; boxes=[]; kinds=collections.Counter()
    for e in products:
        kinds[e.is_a()]+=1
        assert not kind or e.is_a()==kind,(e.id(),e.is_a())
        assert len(e.ContainedInStructure)==1,e.id()
        assert e.Representation and sum(r.RepresentationIdentifier=="Body" and bool(r.Items) for r in e.Representation.Representations)==1,e.id()
        shape=g.create_shape(opts,e)
        faces=s.get_faces(shape.geometry); vertices=s.get_vertices(shape.geometry)
        edges=collections.Counter((int(f[j]),int(f[(j+1)%3])) for f in faces for j in range(3))
        assert len(faces)>0 and all(a!=b and k==1 and edges[b,a]==1 for (a,b),k in edges.items()),e.id()
        val=float(s.get_volume(shape.geometry))
        assert math.isfinite(val) and val>0. and (volume is None or math.isclose(val,volume,abs_tol=1e-7,rel_tol=1e-8)),(e.id(),val)
        vols.append(val); boxes.append(s.get_bbox(vertices))
    boxes=np.array(boxes)
    return {**md,"oracle":f"IfcOpenShell {i.version}","schema":"IFC4","schemaDiagnostics":0,"expressRules":express,"closedRealizedSolids":len(vols),"kinds":kinds,"volume_m3":math.fsum(vols),"bounds_m":[boxes[:,0,:].min(axis=0).tolist(),boxes[:,1,:].max(axis=0).tolist()]}
def main():
    p=argparse.ArgumentParser(); p.add_argument("mode",choices=["dxf-generate","dxf-verify","ifc"]);p.add_argument("source",type=Path);p.add_argument("--pages",type=Path)
    p.add_argument("--lines",type=int,default=250000);p.add_argument("--labels",type=int,default=1540);p.add_argument("--count",type=int,default=10000);p.add_argument("--min-bytes",type=int);p.add_argument("--volume",type=float);p.add_argument("--class",dest="kind");p.add_argument("--express",action="store_true")
    a=p.parse_args(); t=time.perf_counter()
    r=generate(a.source,a.lines,a.labels) if a.mode=="dxf-generate" else dxf(a.source,a.pages,a.lines,a.labels,a.min_bytes or 40*1024*1024) if a.mode=="dxf-verify" else ifc(a.source,a.count,a.min_bytes or 25000000,a.volume,a.kind,a.express)
    print(json.dumps({**r,"seconds":time.perf_counter()-t,"peakRssKiB":resource.getrusage(resource.RUSAGE_SELF).ru_maxrss},indent=2))
if __name__=="__main__":main()

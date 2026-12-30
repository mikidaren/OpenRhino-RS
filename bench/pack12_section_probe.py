#!/usr/bin/env python3
"""Pinned native section/drawing diagnostic on the existing pavilion."""
import argparse, hashlib, json, math, pathlib, subprocess
from collections import Counter
from xml.etree import ElementTree as ET
import ezdxf

def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()

def main():
    p=argparse.ArgumentParser();p.add_argument("--cli",type=pathlib.Path,required=True);p.add_argument("--source",type=pathlib.Path,required=True);p.add_argument("--out",type=pathlib.Path,required=True);a=p.parse_args()
    cli=a.cli.resolve();src=a.source.resolve();out=a.out.resolve();out.mkdir(parents=True,exist_ok=False)
    evidence=json.loads((src/"receipt.json").read_text());physical=src/evidence["physical_scope_checkpoint"];full=src/evidence["source_checkpoint"]
    initial={k:sha(v) for k,v in {"cli":cli,"physical":physical,"full":full}.items()}
    assert initial["physical"]==evidence["physical_scope_sha256"] and initial["full"]==evidence["source_sha256"]
    rev=evidence["physical_scope_revision"]
    rows=[];checks={};blockers=[]
    def run(name,args):
        r=subprocess.run([str(cli),*map(str,args)],capture_output=True)
        (out/f"{name}.stdout").write_bytes(r.stdout);(out/f"{name}.stderr").write_bytes(r.stderr)
        rows.append({"name":name,"exit":r.returncode,"args":list(map(str,args)),"stdoutSha256":sha(out/f"{name}.stdout"),"stderrSha256":sha(out/f"{name}.stderr")})
        if r.returncode:
            blockers.append({"step":name,"stderr":r.stderr.decode(errors="replace")});return None
        return json.loads(r.stdout)
    b=run("make2d-batch",["make2d-batch",physical,"--levels-m","0.125,1.5,3.625","--section-y-m","0.375","--out-dir",out/"batch","--expect-revision",rev])
    if b is None: assert not (out/"batch").exists(),"refused batch partially published"
    for name,body,axis,offset,area,counts in [
        ("wall","wall-south","z",1.5,1.,3),("slab","floor-slab","z",.125,48.,1),
        ("eave","curved-eave","z",.125,math.pi*(4.-1.75**2)/4.,1),
        ("stair","stair-flight","y",1.5,.3125,1)]:
        arts={}
        for fmt in ("json","svg","dxf"):
            f=out/f"{name}.{fmt}"
            val=run(f"{name}-{fmt}",["section",physical,"--body-id",body,"--expect-revision",rev,"--local-axis",axis,"--offset-m",offset,"--out",f])
            if val is not None:
                assert f.stat().st_size==val["bytes"]
                arts[fmt]=val
        if len(arts)!=3:
            continue
        native=arts["json"];assert abs(native["area_m2"]-area)<1e-9,(name,native)
        assert len(native["loops"])==counts
        # Independent SVG / DXF geometry comparison for straight sections.
        # Curved shapes must instead be compared with a supported curve oracle;
        # neither incomplete section is passed just for having a file.
        doc=ezdxf.readfile(out/f"{name}.dxf");audit=doc.audit()
        assert not audit.errors and not audit.fixes and doc.units==6
        xml=ET.parse(out/f"{name}.svg").getroot();svg_ns="{http://www.w3.org/2000/svg}"
        cuts=next(e for e in xml.iter() if e.attrib.get("id")=="SECTION_CUT")
        svg_lines=list(cuts.iter(svg_ns+"line"));dxf_lines=[e for e in doc.modelspace() if e.dxftype()=="LINE" and e.dxf.layer=="SECTION_CUT"]
        def segment(a,b): return tuple(sorted((tuple(round(float(x),9) for x in a),tuple(round(float(x),9) for x in b))))
        sset=Counter(segment((e.attrib["x1"],e.attrib["y1"]),(e.attrib["x2"],e.attrib["y2"])) for e in svg_lines)
        dset=Counter(segment((e.dxf.start.x,e.dxf.start.y),(e.dxf.end.x,e.dxf.end.y)) for e in dxf_lines)
        assert sset==dset and sum(sset.values())==sum(len(x["segments"]) for x in native["loops"])
        ext=[float(x) for x in xml.attrib["viewBox"].split()]
        assert abs(float(xml.attrib["width"].removesuffix("mm"))/ext[2]-1000)<1e-8
        assert abs(float(xml.attrib["height"].removesuffix("mm"))/ext[3]-1000)<1e-8
        checks[name]={"areaM2":native["area_m2"],"loops":len(native["loops"]),"cutLines":len(dxf_lines),"svgDxfSegmentMatch":True,
                      "dxfUnits":doc.units,"svgModelScaleMmPerM":1000,"dxfAuditErrors":0,
                      "sha256":{fmt:sha(out/f"{name}.{fmt}") for fmt in arts}}
    assert initial=={k:sha(v) for k,v in {"cli":cli,"physical":physical,"full":full}.items()}
    (out/"receipt.json").write_text(json.dumps({"schema":"tomo.pack12.section-probe/1","sourceHashesUnchanged":initial,"processes":rows,"checks":checks,"blockers":blockers},indent=2))
    return 2 if blockers else 0
if __name__=="__main__":raise SystemExit(main())

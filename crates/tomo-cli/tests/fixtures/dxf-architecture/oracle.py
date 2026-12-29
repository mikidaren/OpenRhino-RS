#!/usr/bin/env python3
"""Independent finite geometry/anchor checks using ezdxf, not TOMO parser."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import ezdxf

def near(a,b):
    assert math.dist(a,b)<1e-8,(a,b)
def metres(p):
    return tuple(x*.001 for x in p)
def intersection(x,y):
    p,q=x; r,s=y
    u=[q[i]-p[i] for i in range(2)];v=[s[i]-r[i] for i in range(2)]
    delta=[r[i]-p[i] for i in range(2)]
    cross=lambda a,b:a[0]*b[1]-a[1]*b[0]
    d=cross(u,v)
    assert d!=0
    a,b=cross(delta,v)/d,cross(delta,u)/d
    assert -1e-10<=a<=1+1e-10 and -1e-10<=b<=1+1e-10
    return (p[0]+a*u[0],p[1]+a*u[1],p[2])

def check(path, report):
    data=path.read_bytes()
    fixture=json.loads(path.with_suffix(".json").read_text())
    drawing=ezdxf.readfile(path)
    audit=drawing.audit()
    assert not audit.errors and not audit.fixes
    assert drawing.units==4 and any(b>127 for b in data)
    if fixture["encoding"]=="utf-8":
        assert drawing.dxfversion=="AC1027" and data.decode("utf-8")
    else:
        assert drawing.dxfversion=="AC1015" and drawing.encoding==fixture["encoding"]
    lines={e.dxf.handle:(metres(e.dxf.start),metres(e.dxf.end)) for e in drawing.modelspace().query("LINE")}
    labels={e.dxf.handle:(e.text if e.dxftype()=="MTEXT" else e.dxf.text,metres(e.dxf.insert))
            for e in drawing.modelspace().query("TEXT MTEXT")}
    assert len(lines)==34 and len(labels)==33
    grids=fixture["grid"]
    crossings={frozenset((a["line"],b["line"])):intersection(lines[a["line"]],lines[b["line"]])
               for a in grids[:3] for b in grids[3:]}
    cells={}
    for table in fixture["tables"]:
        w=table["boundary_lines"]
        for item in table["cells"]:
            row,col=item["row"],item["column"]
            ids=[w[col],w[col+1],w[4+row],w[5+row]]
            points=[intersection(lines[ids[i]],lines[ids[j]]) for i,j in [(0,2),(1,2),(1,3),(0,3)]]
            center=[sum(p[k] for p in points)/4 for k in range(3)]
            raw,anchor=labels[item["label"]]
            assert raw==item["value"]
            near(center,anchor)
            cells[frozenset(ids)]=item["label"]
    for item in fixture["elevations"]:
        p=labels[item["label"]][1]
        assert all(min(math.dist(p,q) for q in lines[k])<.35 for k in item["marker"])
    for item in fixture["notes"]:
        assert labels[item["label"]][0]==item["raw"]
    if report:
        outer=json.loads(report.read_text())
        n=outer.get("report",outer)
        assert n["measurement_verified"] is False and n["complete"] is True
        if "source" in outer:
            assert outer["source"]["source_sha256"]==hashlib.sha256(data).hexdigest()
        nl={r["handle"]:r for r in n["lines"]}
        nt={r["source"]["handle"]:r for r in n["labels"]}
        assert nl.keys()==lines.keys() and nt.keys()==labels.keys()
        for h,r in nl.items():
            for a,b in zip(r["endpoints_m"],lines[h]):near(a,b)
            assert r["ordinal"]>0 and r["source_line"]>0
        for h,r in nt.items():
            assert r["raw_text"]==labels[h][0],(h,r["raw_text"],labels[h][0])
            near(r["anchor_m"],labels[h][1])
        ns=n["lines"];ts=n["labels"]
        gc={frozenset(ns[i]["handle"] for i in r["lines"]):r for r in n["grid_crossings"]}
        for k,p in crossings.items():
            assert gc[k]["labeled_axis_candidate"]
            near(gc[k]["position_m"],p)
        nc={frozenset(ns[i]["handle"] for i in r["boundary_lines"]):r for r in n["table_cells"]}
        for k,h in cells.items():
            assert [ts[i]["source"]["handle"] for i in nc[k]["labels"]]==[h]
        ne={ts[r["label"]]["source"]["handle"]:r for r in n["elevation_candidates"]}
        for item in fixture["elevations"]:
            r=ne[item["label"]]
            assert r["nominal_text_value"]==item["nominal"]
            assert set(item["marker"])<={ns[j]["handle"] for j,_,_ in r["nearby_endpoints"]}
        for item,want in zip(fixture["notes"][-2:],["⌀25 ° ±0.000","测"]):
            assert nt[item["label"]]["display_text"].replace("Ø","⌀")==want
    assert path.read_bytes()==data
    print(json.dumps({"bytes":len(data),"sha256":hashlib.sha256(data).hexdigest(),
        "source_encoding":fixture["encoding"],"ezdxf_version":ezdxf.__version__,
        "audit_errors":0,"audit_fixes":0,"line_handles":len(lines),"label_handles":len(labels),
        "finite_grid_crossings":len(crossings),"door_window_column_cells":len(cells),
        "elevation_labels":len(fixture["elevations"]),"native_report_compared":bool(report)},indent=2))

if __name__=="__main__":
    p=argparse.ArgumentParser();p.add_argument("file",type=Path);p.add_argument("--native-report",type=Path)
    a=p.parse_args();check(a.file,a.native_report)

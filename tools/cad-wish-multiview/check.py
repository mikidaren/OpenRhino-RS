#!/usr/bin/env python3
"""Black-box fixture adapter; the only DXF processing is raw ID/ordinal indexing."""
from argparse import ArgumentParser, REMAINDER
from copy import deepcopy
from hashlib import sha256
from math import isclose, isfinite
from pathlib import Path
import json
import subprocess

HERE=Path(__file__).resolve().parent
ORACLE=json.loads((HERE/"expected.json").read_text())
SCHEMA="tomo-cad-wish-multiview-v1"
EFFECTS={"documentWrites":0,"historyWrites":0,"editableObjects":0,"commands":[]}


def need(test,why):
    if not test:raise ValueError(why)


def inventory(data):
    """Inventory only: does not parse coordinates, labels, units or geometry."""
    rows=data.decode("utf-8-sig").splitlines()
    need(len(rows)%2==0,"DXF tag framing")
    sec=None
    curr=[]
    refs={}
    ordinal=0
    def flush():
        nonlocal sec,ordinal
        if not curr:return
        kind=curr[0][1].strip()
        tags={code:val.strip() for code,val in reversed(curr[1:])}
        if kind=="SECTION":
            sec=tags.get("2");return
        if kind=="ENDSEC":
            sec=None;return
        if sec!="ENTITIES":return
        ordinal+=1
        key=tags.get("5")
        need(key and key not in refs,"missing or duplicate raw group5 handle")
        paper=tags.get("67")=="1" or tags.get("410","Model")!="Model"
        refs[key]={"ordinal":ordinal,"paper":paper,"kind":kind}
    for i in range(0,len(rows),2):
        code=rows[i].strip()
        if code=="0":
            flush()
            curr=[]
        curr.append((code,rows[i+1]))
    flush()
    return refs


def route(id,name):
    if id=="A:south:elevation":return ORACLE["cases"][name].get("south",id)
    return id


def num(observed,want,label):
    need(type(observed) in (float,int) and isfinite(observed) and
         isclose(observed,want,abs_tol=1e-7,rel_tol=0),f"{label}: {observed!r} != {want}")


def refone(ref,source,paper,kind=None):
    need(isinstance(ref,dict) and set(ref)=={"handle","ordinal"},"raw ref requires exactly handle + ordinal")
    k=ref["handle"]
    need(k in source,f"not an original group5 handle: {k}")
    item=source[k]
    need(type(ref["ordinal"]) is int and ref["ordinal"]==item["ordinal"],f"{k}: raw ordinal mismatch")
    need(item["paper"]==paper,f"{k}: model/paper cross-contamination")
    need(kind is None or item["kind"]==kind,f"{k}: wrong DXF evidence type")
    return k


def refs_exact(refs,source,paper,want,kind=None):
    found=[refone(ref,source,paper,kind) for ref in refs]
    need(len(found)==len(set(found)) and set(found)==set(want),f"evidence {found} != {want}")


def keyed(seq):
    result={row["id"]:row for row in seq}
    need(len(result)==len(seq),"duplicate semantic view or level ID")
    return result


def compare(name,data,report):
    spec=ORACLE["cases"][name]
    raw=inventory(data)
    need(set(report)=={"schema","units","views","levels","ignoredPaper","effects"},"unexpected report schema / action payload")
    need(report["schema"]==SCHEMA,"wrong contract version")
    need(report["effects"]==EFFECTS and all(type(report["effects"][k]) is int for k in list(EFFECTS)[:3]),
         "not a read-only suggestion: mutation, Undo or command exposed")
    unit=report["units"]
    need(set(unit)=={"status","source","unit","metresPerRawUnit"},"invalid unit report")
    if spec["unit"] is None:
        need(unit==dict(status="review",source="none",unit=None,metresPerRawUnit=None),
             "printed layout scale invented model units")
    else:
        need(unit["status"]=="confirmed" and unit["source"]=="header" and unit["unit"]==spec["unit"],
             "wrong model units or non-model authority")
        num(unit["metresPerRawUnit"],spec["scale"],"model metre scale")

    views=keyed(report["views"])
    need(set(views)=={route(v["id"],name) for v in ORACLE["commonViews"]},"missing/misidentified model views")
    for ix,wanted in enumerate(ORACLE["commonViews"]):
        id=route(wanted["id"],name)
        row=views[id]
        need(set(row)=={"id","kind","space","title","outline","extentsM"} and
             row["kind"]==wanted["kind"] and row["space"]=="model",f"{id}: wrong kind or space")
        need(refone(row["title"],raw,False,"TEXT")==wanted["title"],f"{id}: title borrowed from other view")
        refs_exact(row["outline"],raw,False,wanted["outline"],"LINE")
        dims=spec["viewExtentsM"][ix]
        if dims is None:need(row["extentsM"] is None,f"{id}: unverified metric size")
        else:
            need(isinstance(row["extentsM"],list) and len(row["extentsM"])==2,f"{id}: absent extents")
            for i,w in enumerate(dims):num(row["extentsM"][i],w,id+" extent")

    levels=keyed(report["levels"])
    need(set(levels)=={"A:L01","A:L02"},"unexpected/missing building level claims")
    for i,(state,a,b,handles) in enumerate(spec["levels"],1):
        row=levels[f"A:L0{i}"]
        need(set(row)=={"id","status","reason","elevationM","aboveBaseM","witnesses"} and
             row["status"]==state,f"{row['id']}: wrong localized decision")
        refs_exact(row["witnesses"],raw,False,handles)
        if state=="review":
            need(row["reason"]==a and row["elevationM"] is None and row["aboveBaseM"] is None,
                 f"{row['id']}: unresolved evidence must not fabricate a height")
        else:
            need(row["reason"] is None,f"{row['id']}: an unaffected level was quarantined")
            num(row["elevationM"],a,row["id"]+" absolute datum")
            num(row["aboveBaseM"],b,row["id"]+" local above-base")
    refs_exact(report["ignoredPaper"],raw,True,ORACLE["paperDecoys"])


def manufactured_report_for_checker_self_test(name,data):
    # This is NOT an adapter and never passed to the application under test.
    spec=ORACLE["cases"][name]
    raw=inventory(data)
    r=lambda h:{"handle":h,"ordinal":raw[h]["ordinal"]}
    scale=spec["scale"]
    return dict(schema=SCHEMA,units=dict(status="confirmed" if scale else "review",
                source="header" if scale else "none",unit=spec["unit"],metresPerRawUnit=scale),
        views=[dict(id=route(v["id"],name),kind=v["kind"],space="model",title=r(v["title"]),
                    outline=[r(h) for h in v["outline"]],extentsM=spec["viewExtentsM"][i])
               for i,v in enumerate(ORACLE["commonViews"])],
        levels=[dict(id=f"A:L0{i}",status=s,reason=a if s=="review" else None,
                    elevationM=a if s=="confirmed" else None,aboveBaseM=b,witnesses=[r(h) for h in hs])
                for i,(s,a,b,hs) in enumerate(spec["levels"],1)],
        ignoredPaper=[r(h) for h in ORACLE["paperDecoys"]],effects=deepcopy(EFFECTS))


def unique_keys(items):
    out=dict(items)
    need(len(out)==len(items),"duplicate JSON report keys")
    return out


def negatives(data):
    for name,mutator in [
        ("mm-print-decoy",lambda a:a["units"].update(metresPerRawUnit=.1)),
        ("mm-absolute-base",lambda a:a["levels"][1].update(aboveBaseM=45.2)),
        ("mm-print-decoy",lambda a:a["views"][0].update(outline=a["views"][1]["outline"])),
        ("mm-print-decoy",lambda a:a["levels"][1]["witnesses"].append(a["ignoredPaper"][3])),
        ("mm-print-decoy",lambda a:a["levels"][1]["witnesses"][0].update(ordinal=4321)),
        ("mm-wrong-building",lambda a:a["views"][3].update(id="A:south:elevation")),
        ("cm-local-missing",lambda a:a["levels"][0].update(status="review")),
        ("m-cross-view-conflict",lambda a:a["levels"][1].update(status="confirmed",elevationM=3.4)),
        ("m-display-dimension-conflict",lambda a:a["levels"][1].update(aboveBaseM=3.6)),
        ("ft-clean",lambda a:a["levels"][1].update(aboveBaseM=3.2)),
        ("in-clean",lambda a:a["effects"]["commands"].append("Extrude")),
        ("unitless-only-printed-scale",lambda a:a["units"].update(metresPerRawUnit=.001)),
    ]:
        report=manufactured_report_for_checker_self_test(name,data[name])
        mutator(report)
        try:compare(name,data[name],report)
        except ValueError:continue
        raise AssertionError("comparator silently passed mutant: "+name)


if __name__=="__main__":
    ap=ArgumentParser(description=__doc__)
    ap.add_argument("fixture_directory",type=Path)
    ap.add_argument("--self-test",action="store_true")
    ap.add_argument("--adapter",nargs=REMAINDER,help="fixed child command; only DXF on stdin, JSON on stdout")
    args=ap.parse_args()
    need(bool(args.self_test)^bool(args.adapter),"choose --self-test or --adapter ...")
    cases={name:(args.fixture_directory/(name+".dxf")).read_bytes() for name in ORACLE["cases"]}
    failed=0
    for name,data in cases.items():
        try:
            if args.self_test:
                report=manufactured_report_for_checker_self_test(name,data)
            else:
                run=subprocess.run(args.adapter,input=data,capture_output=True,timeout=15,check=True)
                need(len(run.stdout)<=256_000,"adapter report exceeds budget")
                report=json.loads(run.stdout,object_pairs_hook=unique_keys)
            compare(name,data,report)
            print(f"PASS {name} sha256={sha256(data).hexdigest()}")
        except (ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError, OSError) as err:
            failed+=1
            print(f"FAIL {name}: {err}")
    if args.self_test:
        negatives(cases)
        print("Comparator only: 12 false-positive mutants rejected; no CAD engine is being certified.")
    raise SystemExit(bool(failed))

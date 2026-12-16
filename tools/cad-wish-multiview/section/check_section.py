#!/usr/bin/env python3
"""Strict additive A-A cut acceptance; delegates frozen full-sheet invariants."""
from argparse import ArgumentParser, REMAINDER
from hashlib import sha256
from pathlib import Path
import json
import subprocess
import sys

HERE=Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
from check import compare, inventory, keyed, manufactured_report_for_checker_self_test, need, num, refone, refs_exact, unique_keys

ORACLE=json.loads((HERE/"expected_section.json").read_text())


def compare_section(name,data,report):
    wanted=ORACLE["sections"][name]
    # Reuse the EXACT old report/evidence invariants on the four prior views:
    # the added ambiguity must not quarantine the two already-known levels.
    compare(ORACLE["baseOracle"],data,{k:v for k,v in report.items() if k!="section"})
    raw=inventory(data)
    section=report["section"]
    need(set(section)=={"id","kind","space","building","status","titles","cuts",
                       "outline","interior","extentsM","levels","question"},"section protocol")
    need(section["id"]=="section:"+ORACLE["cut"] and section["kind"]=="section" and
         section["space"]=="model","elevation/section or cut-ID cross-contamination")
    need(section["status"]==wanted["status"] and section["building"]==wanted["building"],
         "qualified section title was treated as an unrelated title, alias or winner")
    titles={}
    for title in section["titles"]:
        need(set(title)=={"building","source"},"qualified title evidence required")
        source=refone(title["source"],raw,False,"TEXT")
        need(source not in titles,"duplicate section title evidence")
        titles[source]=title["building"]
    need(titles==wanted["titles"],"equivalent labels must retain both raw title witnesses")

    cuts=keyed(section["cuts"])
    need(set(cuts)==set(ORACLE["cutEvidence"]),"both floor plans must retain their own visible cut")
    for case,expect in ORACLE["cutEvidence"].items():
        row=cuts[case]
        need(set(row)=={"id","centerline","arrowheads","endNames"},"cut protocol")
        need(refone(row["centerline"],raw,False,"LINE")==expect["centerline"],"wrong cutting-plane source")
        refs_exact(row["arrowheads"],raw,False,expect["arrowheads"],"SOLID")
        refs_exact(row["endNames"],raw,False,expect["endNames"],"TEXT")
    refs_exact(section["outline"],raw,False,ORACLE["outline"],"LINE")
    refs_exact(section["interior"],raw,False,ORACLE["interior"],"LINE")
    need(len(section["extentsM"])==2,"two physical section extents required")
    for actual,expected in zip(section["extentsM"],(12.,6.4),strict=True):num(actual,expected,"section extent")
    levels=keyed(section["levels"])
    need(set(levels)=={e["id"] for e in wanted["levels"]},"unconfirmed shared section level, or unknown level issued")
    for expect in wanted["levels"]:
        row=levels[expect["id"]]
        need(set(row)=={"id","elevationM","aboveBaseM","witnesses"},"shared-datum protocol")
        num(row["elevationM"],expect["elevationM"],row["id"]+" elevation")
        num(row["aboveBaseM"],expect["aboveBaseM"],row["id"]+" above-base")
        refs_exact(row["witnesses"],raw,False,expect["witnesses"])

    q=section["question"]
    match=wanted["question"]
    if match is None:
        need(q is None,"same-qualified bilingual titles must agree, not ask a spurious question")
    else:
        need(set(q)=={"code","scope","buildings","evidence"} and
             q["code"]==match["code"] and q["scope"]==match["scope"] and
             sorted(q["buildings"])==match["buildings"],"question must target just building A/B for section cut A-A")
        refs_exact(q["evidence"],raw,False,match["evidence"],"TEXT")


def self_example(name,data):
    # Manufactured strictly from the oracle; does not test an engine.
    wanted=ORACLE["sections"][name]
    raw=inventory(data)
    r=lambda h:{"handle":h,"ordinal":raw[h]["ordinal"]}
    out=manufactured_report_for_checker_self_test(ORACLE["baseOracle"],data)
    q=wanted["question"]
    out["section"]=dict(id="section:A-A", kind="section", space="model", building=wanted["building"],
        status=wanted["status"],titles=[dict(building=b,source=r(h)) for h,b in wanted["titles"].items()],
        cuts=[dict(id=p,centerline=r(d["centerline"]),arrowheads=list(map(r,d["arrowheads"])),
                    endNames=list(map(r,d["endNames"]))) for p,d in ORACLE["cutEvidence"].items()],
        outline=list(map(r,ORACLE["outline"])),interior=list(map(r,ORACLE["interior"])),
        extentsM=[12,6.4],levels=[{**p,"witnesses":list(map(r,p["witnesses"]))} for p in wanted["levels"]],
        question={**q,"evidence":list(map(r,q["evidence"]))} if q else None)
    return out


def mutation_tests(all_data):
    pairs=(
        (True,lambda r:r["section"]["titles"].pop()),
        (True,lambda r:r["section"]["cuts"][0]["arrowheads"].pop()),
        (True,lambda r:r["section"]["cuts"][0].update(arrowheads=r["section"]["cuts"][1]["arrowheads"])),
        (True,lambda r:r["section"]["levels"][1]["witnesses"].pop(2)),
        (True,lambda r:r["section"].update(question={"scope":"section:A-A"})),
        (False,lambda r:r["section"].update(status="confirmed",building="A")),
        (False,lambda r:r["section"]["question"].update(scope="entire-sheet")),
        (False,lambda r:r["section"].update(levels=[r["levels"][1]])),
        (False,lambda r:r["levels"][0].update(status="review")),
    )
    for positive,edit in pairs:
        name=("section-aa-equivalent" if positive else "section-aa-qualified-conflict")
        candidate=self_example(name,all_data[name])
        edit(candidate)
        try:compare_section(name,all_data[name],candidate)
        except (ValueError,TypeError):continue
        raise AssertionError("False-green mutant accepted")


if __name__=="__main__":
    ap=ArgumentParser(description=__doc__)
    ap.add_argument("fixtures",type=Path)
    ap.add_argument("--self-test",action="store_true")
    ap.add_argument("--adapter",nargs=REMAINDER)
    args=ap.parse_args()
    need(bool(args.self_test)^bool(args.adapter),"choose --self-test or --adapter")
    all_data={name:(args.fixtures/(name+".dxf")).read_bytes() for name in ORACLE["sections"]}
    fails=0
    for name,data in all_data.items():
        try:
            if args.self_test:r=self_example(name,data)
            else:
                sub=subprocess.run(args.adapter,input=data,capture_output=True,timeout=15,check=True)
                need(len(sub.stdout)<=256_000,"report budget")
                r=json.loads(sub.stdout,object_pairs_hook=unique_keys)
            compare_section(name,data,r)
            print(f"PASS {name} sha256={sha256(data).hexdigest()}")
        except (ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError, OSError) as err:
            fails+=1
            print(f"FAIL {name}: {err}")
    if args.self_test:
        mutation_tests(all_data)
        print("Comparator only: 9 false positives rejected; no CAD engine certified.")
    raise SystemExit(bool(fails))

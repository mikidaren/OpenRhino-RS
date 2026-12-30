#!/usr/bin/env python3
"""Independent vector/OCP audit of exact production WASM exports (not UI)."""
import argparse,json,math,pathlib,sys,hashlib
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def main():
    p=argparse.ArgumentParser();p.add_argument("--repo",type=pathlib.Path,required=True);p.add_argument("--source",type=pathlib.Path,required=True);p.add_argument("--wasm-output",type=pathlib.Path,required=True);p.add_argument("--browser-output",type=pathlib.Path);a=p.parse_args()
    sys.path.insert(0,str(a.repo.resolve()/"bench"));from pack5_stage6 import vector_info,step_info
    root=a.wasm_output.resolve();r=json.loads((root/"receipt.json").read_text());source=json.loads((a.source/"receipt.json").read_text())
    assert r["sourceSha256"]==source["source_sha256"] and r["coldCodecSemanticHistoryEqual"]
    results={};blocked=[]
    for v in ("top","front","right","selected-top"):
        actual=[root/f"{v}.{f}" for f in ("svg","dxf","pdf")]
        if not all(x.is_file() for x in actual):
            blocked.append({"step":v,"reason":"actual native file absent"});continue
        for f in actual:assert sha(f)==r["results"][f.name]["sha256"]
        draw=json.loads((root/f"{v}-drawing.json").read_text())
        results[v]=vector_info(*actual,draw)
    for v in ("strict-full","geometry-full","selected-slab"):
        f=root/f"{v}.step"
        if not f.is_file():blocked.append({"step":v,"reason":"actual native STEP absent"});continue
        row=r["results"][f.name];assert sha(f)==row["sha256"]
        omit={x["entityId"] for x in row["omitted"]}
        expect=sorted(x["volume"] for x in source["expected_parts"] if x["id"] not in omit) if v!="selected-slab" else [12.]
        q=step_info(f);measured=sorted(q["solidVolumesM3"])
        assert len(measured)==len(expect) and all(math.isclose(x,y,rel_tol=1e-8,abs_tol=1e-8) for x,y in zip(measured,expect)),(v,expect,measured)
        results[v]=q
    if a.browser_output:
        browser=a.browser_output.resolve();ui=json.loads((browser/"receipt.json").read_text())
        assert ui["coldSaveSha256"]==r["actualColdCheckpointSha256"] and ui["readOnlySourceUnchanged"]
        same={}
        for v in ("top","front","right"):
            for fmt in ("svg","dxf","pdf"):
                leaf=f"{v}.{fmt}";assert sha(browser/leaf)==sha(root/leaf);same[leaf]=sha(root/leaf)
        results["browserByteEquality"]=same
    (root/"independent-oracle.json").write_text(json.dumps({"schema":"tomo.pack12.wasm-oracle/1","native":results,"missing":blocked},indent=2))
    return 2 if blocked or r["blockers"] else 0
if __name__=="__main__":raise SystemExit(main())

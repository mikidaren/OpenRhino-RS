#!/usr/bin/env python3
"""Run 30 actual optimized J4 city query test processes, alternate timing order.
Requires existing bench/j4_city_measure.py source-manifest/digest helpers.
"""
import json
import os
from pathlib import Path
import re
import sys
import time

sys.dont_write_bytecode = True
N=30
TEST="brep::v2::session::session_spatial_v2::j4_city::j4_real_city_ray_marquee_osnap_candidates_vs_linear"
KINDS=("ray","marquee","osnap")
NAMES=("cardinal_forward_ray","cardinal_orthographic_marquee","osnap_world_radius_candidates")

def main():
    if len(sys.argv)!=3: raise SystemExit("usage: j4_supplement_measure.py CHECKOUT EVIDENCE_DIR")
    source=Path(sys.argv[1]).resolve()
    out=Path(sys.argv[2]).resolve()
    sys.path.insert(0,str(source/"bench"))
    from j4_city_measure import manifest,digest,summary
    source_before=digest(out/"source-before.json")
    source_build=digest(out/"source-after-build.json")
    if source_before!=source_build: raise RuntimeError("source differs across release build")
    log=out/"release-test.log"
    paths=re.findall(r"Running unittests src/lib\.rs \(([^)]+)\)",log.read_text())
    if len(paths)!=1: raise RuntimeError("expected actual path to one release test executable")
    binary=(source/paths[0]).resolve()
    if not binary.is_file(): raise RuntimeError("missing release test executable")
    h=digest(binary)
    rows=[]
    stable=None
    for i in range(N):
        order="linear-first" if i%2==0 else "index-first"
        stdout,stderr=out/f"run-{i+1:02d}.stdout",out/f"run-{i+1:02d}.stderr"
        t=time.monotonic_ns()
        pid=os.fork()
        if pid==0:
            try:
                for f,fd in ((stdout,1),(stderr,2)):
                    fdes=os.open(f,os.O_CREAT|os.O_TRUNC|os.O_WRONLY,0o644);os.dup2(fdes,fd);os.close(fdes)
                os.chdir(source)
                os.environ["J4_QUERY_ORDER"]=order
                os.execv(str(binary),[str(binary),"--exact",TEST,"--nocapture","--test-threads=1"])
            except BaseException: os._exit(127)
        _,s,usage=os.wait4(pid,0)
        wall=time.monotonic_ns()-t
        code=os.waitstatus_to_exitcode(s)
        text=stdout.read_text(errors="replace")+"\n"+stderr.read_text(errors="replace")
        item={"round":i+1,"expected_order":order,"wall_ns":wall,"rss_kib":usage.ru_maxrss,"exit_code":code,
              "stdout_sha256":digest(stdout),"stderr_sha256":digest(stderr)}
        try:
            lines=[x.split("J4_QUERY_SUPPLEMENT ",1)[1] for x in text.splitlines() if "J4_QUERY_SUPPLEMENT " in x]
            if len(lines)!=1: raise ValueError("expected exactly one actual metric receipt")
            v=json.loads(lines[0]);item["actual"]=v
            if code!=0 or "1 passed; 0 failed; 0 ignored" not in text or v["entities"]!=1001 or v["integer_disagreements"]!=0 or v["integer_pairs"]<=0:
                raise ValueError("test/fixture/oracle admission failure")
            for key,name in zip(KINDS,NAMES):
                q=v[key]
                if (q["name"]!=name or q["queries"]!=1000 or q["linear_tests"]!=1001000 or q["identical"] is not True
                    or q["order"]!=order or q["linear_ns"]<=0 or q["indexed_ns"]<=0
                    or q["unknown_candidate_ids"]!=1000*v["unknown"]):
                    raise ValueError(f"invalid {key} result")
            current={k:v[k] for k in ("entities","unknown","integer_pairs","integer_disagreements")}
            for k in KINDS: current[k]={x:v[k][x] for x in ("name","queries","linear_tests","visited_nodes","tested_leaves","candidate_ids","unknown_candidate_ids","identical")}
            if stable is None: stable=current
            elif stable!=current: raise ValueError("non-timing candidate/traversal receipt changed")
            item["passed"]=True
        except (KeyError,TypeError,ValueError) as e:
            item["passed"]=False;item["error"]=str(e)
        rows.append(item)
        (out/"runs.json").write_text(json.dumps(rows,indent=2)+"\n")
        print(f"{i+1}/{N} {order} exit={code} passed={item['passed']}",flush=True)
        if not item["passed"]: break
    manifest(source,out/"source-after-measure.json")
    source_after=digest(out/"source-after-measure.json")
    hash_after=digest(binary)
    passed=len(rows)==N and all(x["passed"] for x in rows) and source_before==source_after==source_build and h==hash_after
    report={"status":"passed" if passed else "failed",
            "scope":"actual kernel scene AABB candidate queries; cardinal rays/orthographic marquee/world-radius candidates; not actual ray hit, selection visibility or exact OSnap point; OS cache not flushed",
            "repeat_count":len(rows),"required":N,"method":"30 fresh Linux processes, alternate linear/index first, nearest-rank percentiles; full candidate IDs; same actual source bounds",
            "binary_sha256":h,"binary_bytes":binary.stat().st_size,"binary_after":hash_after,
            "source_before_sha256":source_before,"source_post_build_sha256":source_build,"source_post_measure_sha256":source_after,
            "harness_sha256":digest(__file__),"release_test_log_sha256":digest(log),"runs_sha256":digest(out/"runs.json")}
    if passed:
        report["stable_non_timing"]=stable
        report["summary"]={"wall_ns":summary([r["wall_ns"] for r in rows]),"peak_rss_kib":summary([r["rss_kib"] for r in rows])}
        for k in KINDS:
            linear=summary([r["actual"][k]["linear_ns"] for r in rows])
            indexed=summary([r["actual"][k]["indexed_ns"] for r in rows])
            report["summary"][k]={"linear_ns":linear,"indexed_ns":indexed,"ratio_of_p50":linear["p50"]/indexed["p50"],
                 "paired_speed_ratio":summary([r["actual"][k]["linear_ns"]/r["actual"][k]["indexed_ns"] for r in rows])}
    (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    if not passed: raise RuntimeError("supplement incomplete/incorrect; raw evidence retained")
if __name__=="__main__": main()

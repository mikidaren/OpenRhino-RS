#!/usr/bin/env python3
"""Measure actual optimized unit-test executable in 30 fresh Linux processes.
This is a bounded kernel workstream, not product startup/whole app/OS-cold cache.
"""
import hashlib
import json
import math
import os
from pathlib import Path
import re
import sys
import time

def digest(path):
    h=hashlib.sha256()
    with Path(path).open("rb") as f:
        for block in iter(lambda:f.read(1024*1024),b""): h.update(block)
    return h.hexdigest()

def manifest(source,dest):
    source=Path(source).resolve()
    paths=[source/"Cargo.toml",source/"Cargo.lock"]
    paths += [p for p in (source/"crates").rglob("*") if p.is_file() and not any(i in p.relative_to(source).parts for i in ("target",".git","node_modules"))]
    paths += [p for p in (source/".cargo").rglob("*") if p.is_file()]
    paths += [p for p in (source/"bench").glob("j4*") if p.is_file()]
    rows=[{"path":p.relative_to(source).as_posix(),"bytes":p.stat().st_size,"sha256":digest(p)} for p in sorted(set(paths))]
    Path(dest).write_text(json.dumps(rows,indent=2)+"\n")

def summary(values):
    values=sorted(values)
    return {"min":values[0],"p50":values[math.ceil(len(values)*.5)-1],"p95":values[math.ceil(len(values)*.95)-1],"max":values[-1]}

def measure(source,out,n=30):
    source=Path(source).resolve()
    out=Path(out).resolve()
    release=out/"release-test.log"
    matched=re.findall(r"Running unittests src/lib\.rs \(([^)]+)\)",release.read_text())
    if len(matched)!=1: raise RuntimeError(f"expected one actual release test binary, got {matched}")
    binary=(source/matched[0]).resolve()
    if not binary.is_file(): raise RuntimeError(f"missing actual release test binary: {binary}")
    before=digest(binary)
    test="brep::v2::session::session_spatial_v2::j4_city::j4_real_thousand_body_scene_index_and_dirty_arc_reuse"
    actual_pattern=re.compile(r"J4 actual_city entities=(\d+) body_meshes=(\d+) initial_us=(\d+) brute_1000_us=(\d+) bvh_1000_us=(\d+) nodes=(\d+) one_edit_sync_us=(\d+)")
    dirty_pattern=re.compile(r"J4 receipt-driven identity_checks=(\d+) untouched=(\d+) edit_us=(\d+)")
    actual_keys=("entities","body_meshes","initial_us","brute_1000_us","bvh_1000_us","nodes","one_edit_sync_us")
    dirty_keys=("identity_checks","untouched","receipt_edit_us")
    rows=[]
    for i in range(n):
        stdout,stderr=out/f"run-{i+1:02d}.stdout",out/f"run-{i+1:02d}.stderr"
        t=time.monotonic_ns()
        pid=os.fork()
        if pid==0:
            try:
                for dest,fd in ((stdout,1),(stderr,2)):
                    h=os.open(dest,os.O_CREAT|os.O_TRUNC|os.O_WRONLY,0o644);os.dup2(h,fd);os.close(h)
                os.chdir(source)
                os.execv(str(binary),[str(binary),"--exact",test,"--nocapture","--test-threads=1"])
            except BaseException:
                os._exit(127)
        _,status,usage=os.wait4(pid,0)
        elapsed=time.monotonic_ns()-t
        code=os.waitstatus_to_exitcode(status)
        text=stdout.read_text(errors="replace")+"\n"+stderr.read_text(errors="replace")
        actual=actual_pattern.findall(text); dirty=dirty_pattern.findall(text)
        record={"run":i+1,"exit_code":code,"wall_ns":elapsed,"peak_rss_kib":usage.ru_maxrss,"stdout_sha256":digest(stdout),"stderr_sha256":digest(stderr)}
        if len(actual)==1 and len(dirty)==1:
            record.update(zip(actual_keys,map(int,actual[0])))
            record.update(zip(dirty_keys,map(int,dirty[0])))
        good=code==0 and "1 passed; 0 failed; 0 ignored" in text and record.get("entities")==1001 and record.get("body_meshes")==1000 and record.get("identity_checks")==1 and record.get("untouched")==1000
        record["passed"]=good
        rows.append(record)
        (out/"runs.json").write_text(json.dumps(rows,indent=2)+"\n")
        print(f"run {i+1}/{n}: {code} {elapsed/1e6:.2f}ms {usage.ru_maxrss}KiB passed={good}",flush=True)
        if not good: break
    after=digest(binary)
    manifest(source,out/"source-after-measure.json")
    source_before=digest(out/"source-before.json")
    source_after=digest(out/"source-after-measure.json")
    source_build=digest(out/"source-after-build.json")
    report={"status":"passed" if len(rows)==n and all(r["passed"] for r in rows) and before==after and source_before==source_after==source_build else "failed",
            "scope":"actual optimized Rust kernel city unit test in new OS process; OS page cache not flushed; no end-user app startup claim",
            "method":{"wall":"monotonic_ns around fork/exec+wait4","peak_rss":"Linux wait4 ru_maxrss KiB","percentiles":"nearest-rank","runs_required":n},
            "binary":str(binary),"binary_sha256":before,"binary_bytes":binary.stat().st_size,"binary_hash_after":after,
            "harness_sha256":digest(__file__),"source_before_sha256":source_before,"source_post_build_sha256":source_build,"source_post_measure_sha256":source_after,
            "release_test_log_sha256":digest(release),"runs_json_sha256":digest(out/"runs.json"),"runs_completed":len(rows)}
    if report["status"]=="passed":
        numeric=("wall_ns","peak_rss_kib","initial_us","brute_1000_us","bvh_1000_us","nodes","one_edit_sync_us","receipt_edit_us")
        report["summary"]={k:summary([r[k] for r in rows]) for k in numeric}
    (out/"report.json").write_text(json.dumps(report,indent=2)+"\n")
    if report["status"]!="passed": raise RuntimeError("measurement incomplete; raw failure retained")
if __name__=="__main__":
    if sys.argv[1]=="manifest": manifest(sys.argv[2],sys.argv[3])
    elif sys.argv[1]=="measure": measure(sys.argv[2],sys.argv[3])
    else: raise SystemExit("unknown mode")

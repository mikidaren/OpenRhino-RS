#!/usr/bin/env python3
"""Separate startup-only metrics for public TOMO CLI, not boot/cache-cleared time."""
import argparse,json,math,tempfile,hashlib
from pathlib import Path
import run_e3 as runner

def need(ok,msg):
    if not ok:raise ValueError(msg)

def summarize(rows):
    times=sorted(r["wall_ns"] for r in rows); n=len(times)
    rss=[r["peak_rss_bytes"] for r in rows if r["peak_rss_bytes"] is not None]
    return {"samples":n,"p50_ns":times[math.ceil(.5*n)-1],"p95_ns":times[math.ceil(.95*n)-1],
            "peak_rss_bytes":max(rss,default=None),"rss_supported_samples":len(rss)}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("tomo3d","build-log","mcp-fixture","out"):p.add_argument("--"+name,required=True,type=Path)
    p.add_argument("--profile",required=True,choices=["debug","release"])
    p.add_argument("--repeats",type=int,default=30)
    p.add_argument("--timeout",type=float,default=20.)
    o=p.parse_args();need(1<=o.repeats<=100 and 0<o.timeout<=60,"bounded measurement arguments")
    binary=o.tomo3d.resolve(strict=True)
    if o.profile=="release":
        log=o.build_log.read_text();need("release" in log and "optimized" in log,"release optimization build receipt required")
    # Same already validated local MCP fixture, only handshake and list.
    rows=[json.loads(s) for s in o.mcp_fixture.read_bytes().splitlines() if s]
    startup=rows[:3];need([r["method"] for r in startup]==["initialize","notifications/initialized","tools/list"],
                          "unexpected fixture startup protocol")
    payload=runner.request_bytes(startup)
    variants=[("startup_cli_help",["--help"],b""),("startup_mcp_initialize_list",["mcp","--profile","exact-cad"],payload)]
    result=[]
    with tempfile.TemporaryDirectory() as tmp:
        root=Path(tmp)
        # Alternate help/MCP at each repeat to reduce systematic warm-cache order bias.
        for label,args,inp in variants:
            result.append({"id":label,"command":args,"run_metrics":[]})
        for i in range(o.repeats):
            order=(0,1) if i%2==0 else (1,0)
            for idx in order:
                label,args,inp=variants[idx]
                stdout,stderr,m=runner.run_process(binary,args,inp,root,o.timeout)
                need(m["exit_code"]==0,"startup exited nonzero: "+stderr.decode(errors="replace")[:128])
                if idx==0:
                    need(b"TOMO3D command-line interface" in stdout and b"Usage:" in stdout,"invalid help output")
                else:
                    responses,budget=runner.mcp_receipt(inp,stdout,None)
                    need(budget["tool_call_count"]==0 and len(responses)==2 and
                         responses[1]["result"]["tools"][0]["name"]=="tomo3d_cad_batch","invalid startup MCP handshake/list")
                    m["tool_schema_bytes"]=budget["tool_schema_compact_utf8"]["bytes_utf8"]
                    m["tokens"]=None
                m["stdout_bytes"]=len(stdout);m["stdout_sha256"]=hashlib.sha256(stdout).hexdigest()
                result[idx]["run_metrics"].append(m)
    for row in result:
        row["summary"]=summarize(row["run_metrics"])
        row["stdout_hash_variants"]=len({m["stdout_sha256"] for m in row["run_metrics"]})
    out={"schema":"tomo.g3.startup/1","profile":o.profile,"repeats":o.repeats,
         "descriptive_release_metrics_eligible":o.profile=="release" and o.repeats>=30,
         "basis":"fresh CLI process; OS cache not cleared; help or handshake/list only, not kernel workload",
         "binary_sha256":runner.digest_file(binary),"build_log_sha256":runner.digest_file(o.build_log),
         "mcp_fixture_sha256":runner.digest_file(o.mcp_fixture),"startup_cases":result}
    o.out.mkdir(parents=True,exist_ok=True);need(not any(o.out.iterdir()),"refusing overwrite")
    (o.out/"startup.json").write_text(json.dumps(out,indent=2)+"\n")
    print(json.dumps({"profile":out["profile"],"eligible":out["descriptive_release_metrics_eligible"],
       "cases":[{"id":r["id"],**r["summary"]}for r in result]},indent=2))

if __name__=="__main__":main()

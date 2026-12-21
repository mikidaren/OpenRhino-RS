"""Re-run the I2 exact CLI/MCP workflow from actual carrier source bytes.

This driver uses the original source cage, not a precomputed B-Rep as input.
The source-bound checkpoint and two STEP files must match the kernel carrier.
"""
import argparse
import hashlib
import json
import struct
import subprocess
from pathlib import Path


def frames(raw):
    i=0
    out={}
    def read():
        nonlocal i
        n=struct.unpack_from("<Q",raw,i)[0]
        i+=8
        v=raw[i:i+n]
        i+=n
        assert len(v)==n
        return v
    while i<len(raw):
        k=read().decode()
        assert k not in out
        out[k]=read()
    return out


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--tomo3d",required=True,type=Path)
    ap.add_argument("--raw",required=True,type=Path)
    ap.add_argument("--out",required=True,type=Path)
    opt=ap.parse_args()
    binary=opt.tomo3d.resolve(strict=True)
    raw=frames(opt.raw.read_bytes())
    wd=opt.out.resolve()
    wd.mkdir(parents=True,exist_ok=False)
    (wd/"cage.json").write_bytes(raw["source:cage"])
    calls=[]
    def run(argv,ok=True):
        p=subprocess.run([str(binary),*argv],cwd=wd,capture_output=True)
        calls.append({"argv":argv,"status":p.returncode,
            "stdout_sha256":hashlib.sha256(p.stdout).hexdigest(),"stderr_sha256":hashlib.sha256(p.stderr).hexdigest()})
        assert (p.returncode==0)==ok,p.stderr.decode(errors="replace")
        return json.loads(p.stdout) if ok else p.stderr.decode(errors="replace")
    cli=run(["kernel","tonurbs","cage.json","--closed-regular","--body-id","periodic","--checkpoint-out","closed.json"])
    assert cli["complete_cage"] and not cli["approximation"] and cli["source_patches"]==json.loads(raw["source:patches"])
    (wd/"cli-receipt.json").write_text(json.dumps(cli,indent=2))
    assert (wd/"closed.json").read_bytes()==raw["result:checkpoint"]
    v=run(["takeoff","closed.json","--area-error-m2","0.1","--require-complete"])
    row=v["rows"][0]
    assert abs(row["volume_m3"]-37.21)<1e-9
    assert [row["surface_area_m2"]["lower"],row["surface_area_m2"]["upper"]]==json.loads(raw["result:area-interval"])
    (wd/"takeoff.json").write_text(json.dumps(v,indent=2))
    for fmt,n in [("ap214","214"),("ap242","242")]:
        run(["kernel","step","closed.json","--body-id","periodic","--schema",fmt,"--out",fmt+".step"])
        assert (wd/(fmt+".step")).read_bytes()==raw["result:step-"+n]
    # Same actual source and requested identifier through strict MCP.
    request={"schema":"tomo.subd-closed-limit-request/1","body_id":"periodic","closed_regular":True,"cage_json":raw["source:cage"].decode()}
    requests=[{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"i2-proof","version":"1"}}},
              {"jsonrpc":"2.0","method":"notifications/initialized"},
              {"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}},
              {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"tomo3d_closed_regular_limit","arguments":request}},
              {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"tomo3d_closed_regular_limit","arguments":{**request,"checkpoint_out":"unrequested.json"}}}]
    p=subprocess.run([str(binary),"mcp","--profile","exact-subd"],cwd=wd,input=("\n".join(json.dumps(x,separators=(",",":"))for x in requests)+"\n").encode(),capture_output=True)
    assert p.returncode==0,p.stderr.decode(errors="replace")
    responses=[json.loads(x)for x in p.stdout.splitlines()]
    v=next(x["result"]["structuredContent"]for x in responses if x["id"]==3)
    assert v["status"]=="ok" and v["complete_cage"] and v["checkpoint"].encode()==raw["result:checkpoint"]
    assert next(x for x in responses if x["id"]==4).get("error") and not(wd/"unrequested.json").exists()
    (wd/"mcp.jsonl").write_bytes(p.stdout)
    cube={"schema":"tomo.subd-cage/1","name":"extraordinary","vertices":[dict(zip(["x","y","z"],v))for v in [[-1,-1,-1],[1,-1,-1],[1,1,-1],[-1,1,-1],[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]]],
          "faces":[[0,3,2,1],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]],"creases":[],"reflect_plane":None}
    (wd/"cube.json").write_text(json.dumps(cube))
    run(["kernel","tonurbs","cube.json","--closed-regular","--body-id","extraordinary","--checkpoint-out","refused.json"],False)
    assert not(wd/"refused.json").exists()
    for target,k in [(".2","extraordinary:bound"),(".1","extraordinary:unreached")]:
        r=run(["kernel","subd-refinement-bound","cube.json","--target-m",target,"--max-level","5"])
        assert not r["exact_brep"] and r["receipt"]==json.loads(raw[k])
        (wd/f"bound{target}.json").write_text(json.dumps(r,indent=2))
    assert (wd/"cage.json").read_bytes()==raw["source:cage"]
    result={"native_binary_sha256":sha(binary),"source_cage_sha256":sha(wd/"cage.json"),"checkpoint_sha256":sha(wd/"closed.json"),
            "cli_processes":len(calls)+1,"calls":calls,"mcp_bytes":len(p.stdout),"mcp_sha256":sha(wd/"mcp.jsonl"),"step_hashes":{n:sha(wd/n)for n in ["ap214.step","ap242.step"]}}
    (wd/"receipt.json").write_text(json.dumps(result,indent=2)+"\n")


if __name__=="__main__":main()

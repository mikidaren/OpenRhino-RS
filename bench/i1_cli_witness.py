"""Exercise actual I1 command bus via the native binary, not precomputed results.

The framed carrier supplies only original source archives and independent
comparison receipts. Reconstruct command picks from native source topology.
"""
import argparse
import hashlib
import json
import struct
import subprocess
from pathlib import Path


def frames(raw):
    out={}
    i=0
    def field():
        nonlocal i
        size=struct.unpack_from("<Q",raw,i)[0]
        i+=8
        result=raw[i:i+size]
        assert len(result)==size
        i+=size
        return result
    while i<len(raw):
        name=field().decode()
        assert name not in out
        out[name]=field()
    return out


def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def batch(path,revision,commands):
    path.write_text(json.dumps({"schema":"tomo.cli.kernel-batch/1","expected_revision":revision,"commands":commands}))


def main():
    ap=argparse.ArgumentParser()
    ap.add_argument("--tomo3d",required=True,type=Path)
    ap.add_argument("--raw",required=True,type=Path)
    ap.add_argument("--out",required=True,type=Path)
    args=ap.parse_args()
    binary=args.tomo3d.resolve(strict=True)
    raw=frames(args.raw.read_bytes())
    out=args.out.resolve()
    out.mkdir(parents=True,exist_ok=False)
    receipts={}
    for name in ("star","fillet","chamfer","nonbox","nonbox-round"):
        case=out/name
        case.mkdir()
        src=json.loads(raw[name+":source"])
        body=src["id"]
        steps=[]
        def run(argv,ok=True):
            cmd=subprocess.run([str(binary),*argv],cwd=case,check=False,capture_output=True)
            steps.append({"argv":argv,"exit":cmd.returncode,
                          "stdout_sha256":hashlib.sha256(cmd.stdout).hexdigest(),
                          "stderr_sha256":hashlib.sha256(cmd.stderr).hexdigest()})
            assert (cmd.returncode==0)==ok,cmd.stderr.decode(errors="replace")
            return json.loads(cmd.stdout) if ok else None
        batch(case/"source.commands.json",0,[{"type":"import_brep_batch","archives":[raw[name+":source"].decode()]}])
        run(["kernel","apply","--commands","source.commands.json","--checkpoint-out","source.json"])
        if name in ("star","nonbox","nonbox-round"):
            point={"x":0.,"y":0.,"z":0.}
            rails=[x["id"] for x in src["edges"] if x["curve"]["kind"]=="line" and (x["curve"]["start"]==point or x["curve"]["end"]==point)]
            assert len(rails)==3
            if name=="star":
                cmd={"type":"fillet_edge_chain","body":body,"edges":rails,"radius":1.,"new_face":"round"}
                bad={**cmd,"radius":4.}
                batch(case/"bad.commands.json",1,[bad])
                before=sha(case/"source.json")
                run(["kernel","apply","--commands","bad.commands.json","--checkpoint-in","source.json","--checkpoint-out","rejected.json"],False)
                assert not (case/"rejected.json").exists() and sha(case/"source.json")==before
            elif name=="nonbox-round":
                vertical=next(e["id"] for e in src["edges"] if e["curve"]["kind"]=="line" and all(e["curve"][end][axis]==0. for end in ("start","end") for axis in ("x","y")))
                cmd={"type":"fillet_edge","target":{"body":body,"edge":vertical},"radius":.5,"new_face":"oblique-round"}
            else:
                cmd={"type":"chamfer_edge_star","body":body,"members":[{"edge":e,"setback":.5,"new_face":f"bevel-{i}"} for i,e in enumerate(rails)],"corner_face":None}
            edits=[cmd]
        else:
            edges=[next(e["id"] for e in src["edges"] if e["curve"]["kind"]=="circle" and e["curve"]["frame"]["origin"]["z"]==z) for z in (0.,5.)]
            edits=[]
            for i,(e,d) in enumerate(zip(edges,(.25,.5))):
                edits.append({"type":"fillet_edge" if name=="fillet" else "chamfer_edge",
                              "target":{"body":body,"edge":e},"new_face":f"rim-{i}",
                              "radius" if name=="fillet" else "distance":d})
        batch(case/"edit.commands.json",1,edits)
        run(["kernel","apply","--commands","edit.commands.json","--checkpoint-in","source.json","--checkpoint-out","edited.json"])
        cp=json.loads((case/"edited.json").read_text())
        found=[json.loads(cp["snapshots"][i]["archive"]) for i in cp["current"]]
        actual=next(b for b in found if b["id"]==body)
        assert actual==json.loads(raw[name+":body"]),name
        takeoff=run(["takeoff","edited.json","--require-complete"])
        (case/"takeoff.json").write_text(json.dumps(takeoff,indent=2))
        for schema,num in (("ap214","214"),("ap242","242")):
            file=f"{schema}.step"
            run(["kernel","step","edited.json","--body-id",body,"--schema",schema,"--out",file])
            assert (case/file).read_bytes()==raw[f"{name}:step-{num}"],name
        receipts[name]={"source_sha256":hashlib.sha256(raw[name+":source"]).hexdigest(),
                        "steps":steps,"checkpoint_sha256":sha(case/"edited.json"),
                        "step_hashes":{x:sha(case/x) for x in ("ap214.step","ap242.step")}}
    (out/"receipt.json").write_text(json.dumps({"binary_sha256":sha(binary),"cases":receipts},indent=2)+"\n")


if __name__=="__main__":
    main()

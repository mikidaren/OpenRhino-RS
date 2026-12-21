#!/usr/bin/env python3
"""Read-only G3 panel for the bounded cylinder proof, never full G1."""
import argparse, hashlib, json, math, struct
from pathlib import Path

OPS=("intersection","difference","union")
EXPECTED_VOLUME={"intersection":522173*math.pi/32768,"difference":1283/5-522173*math.pi/32768,
                 "union":1283/5+24*math.pi-522173*math.pi/32768}
def need(v,msg):
    if not v:raise ValueError(msg)
def hash_bytes(b):return hashlib.sha256(b).hexdigest()
def sha(p):return hash_bytes(Path(p).read_bytes())
def read(p):return json.loads(Path(p).read_text())
def bits(x):return struct.unpack("<Q",struct.pack("<d",x))[0]
def decode_frames(data):
    """Length-prefixed UTF-8 tags, opaque artifact bytes; strict frame exhaustion."""
    pos=0; result={}
    def item():
        nonlocal pos
        need(pos+8<=len(data),"truncated frame length")
        n=struct.unpack_from("<Q",data,pos)[0];pos+=8
        need(n<=len(data)-pos,"truncated frame payload")
        x=data[pos:pos+n];pos+=n
        return x
    while pos<len(data):
        tag=item().decode("utf-8");payload=item()
        need(tag and payload and tag not in result,"empty or duplicate proof frame")
        result[tag]=payload
    return result

def collect(root,cli,gate,portable,summary):
    root=Path(root);cli=Path(cli);p=Path(portable)
    a=read(gate);s=read(summary)
    need(a.get("provenance")=="NATIVE_TOMO3D_CLI_ARTIFACTS" and a.get("product_passed") is False and a.get("bounded_family_passed")=="cylinder",
         "not an independently accepted bounded cylinder-only receipt")
    need(a["cli_sha256"]==sha(cli),"actual CLI artifact hash mismatch")
    n=(p/"native.bin").read_bytes();w=(p/"wasm.bin").read_bytes()
    need(n and n==w and len(n)==s["bytes_each"] and hash_bytes(n)==s["raw_sha256"],"actual carrier raw bytes unequal or receipt mismatch")
    wasm=p/"bindgen/tomo_g1_cylinder_proof_bg.wasm"
    need(wasm.read_bytes()[:8]==b"\0asm\1\0\0\0" and sha(wasm)==s["actual_node_wasm_sha256"],"actual Node proof module invalid/mismatch")
    frames=decode_frames(n)
    suffixes=("source-reexport","receipt","master","measure-bits","result","undo-receipt","undo","redo-receipt","redo","ap214","cold-ap214","ap242","cold-ap242")
    expected={f"{op}.{x}" for op in OPS for x in suffixes}|{f"negative.{op}.{x}" for op in "idu" for x in ("diagnostic","unchanged")}
    need(set(frames)==expected and len(frames)==45==s["records"],"proof frame coverage mismatch")
    need(len(a["cases"])==len(s["cases"])==3 and {(r["family"],r["op"]) for r in a["cases"]}=={("cylinder",op) for op in OPS} and {r["op"] for r in s["cases"]}==set(OPS),"not exactly three cylinder Boolean operations")
    portability={r["op"]:r for r in s["cases"]};rows=[]
    for r in a["cases"]:
        op=r["op"];d=root/("cylinder-"+op);q=portability[op]
        src=d/"source.checkpoint.json";dst=d/"result.checkpoint.json"
        need(r["source_sha256"]==sha(src)==hash_bytes(frames[f"{op}.source-reexport"]),"source artifact/proof mismatch")
        need(r["result_sha256"]==sha(dst)==q["actual_cli_result_sha256"]==hash_bytes(frames[f"{op}.result"]),"result artifact/proof mismatch")
        original,redo,undo,initial=(json.loads(frames[f"{op}.{tag}"]) for tag in ("result","redo","undo","source-reexport"))
        need(redo.pop("revision")==original.pop("revision")+2 and redo==original and undo["current"]==initial["current"],"cold undo/redo geometry or history mismatch")
        m=read(d/"measure.json");receipt=r["native_measurement"]
        need(receipt["sha256"]==sha(d/"measure.json") and m["checkpoint_sha256"]==sha(dst) and m["schema"]=="tomo.g1.native-measure/1" and m["method"]=="measure::volume_centroid","native measure origin mismatch")
        need(m["volume_m3"]==receipt["volume_m3"] and m["centroid_m"]==receipt["centroid_m"] and abs(m["volume_m3"]-EXPECTED_VOLUME[op])<1e-9,"native volume/centroid mismatch")
        b={"centroid":[bits(x) for x in m["centroid_m"]],"volume":bits(m["volume_m3"])}
        need(json.loads(frames[f"{op}.measure-bits"])==b==q["native_measure_bits"],"actual portable native floating-point bits mismatch")
        need(r["cold_undo_redo_step_bytes"] is True and q["cold_history_and_step"] is True,"cold history unverified")
        t=read(d/"cli-takeoff-observed.json");tdata=json.loads(t["stdout"]);body,=tdata["rows"]
        need(t["exit_code"]==2 and tdata["complete"] is False and body["volume_m3"]==m["volume_m3"] and body["bounds_m"] is None and body["surface_area_m2"]["value"] is None,
             "partial takeoff scope mismatch")
        need({"bounds_unavailable","surface_area_unavailable"}<={x["code"] for x in body["issues"]},"missing unavailable measure diagnostics")
        euler=q["topology_counts"]["euler"];need(euler=={"intersection":2,"difference":0,"union":2}[op],"topology Euler mismatch")
        files=[]
        need(len(r["files"])==2,"dual-schema files omitted")
        for schema,file in zip(("214","242"),r["files"]):
            step=d/f"result-{schema}.step";data=step.read_bytes()
            need(hash_bytes(data)==file["sha256"]==q["actual_cli_step_sha256"][schema] and data==frames[f"{op}.ap{schema}"]==frames[f"{op}.cold-ap{schema}"],"STEP artifact / proof / cold read mismatch")
            need(b"'TOMO3D'" in data[:1024] and (b"AUTOMOTIVE_DESIGN" if schema=="214" else b"AP242") in data[:4096],"STEP schema mismatch")
            need(file["material_probes"]>0 and file["source_degree"]==[4,4] and abs(file["volume_m3"]-EXPECTED_VOLUME[op])<5e-5 and abs(file["seam_circle_length_m"]-4*math.pi)<1e-6,"independent STEP geometry receipt mismatch")
            files.append({"schema":"AP"+schema,"sha256":file["sha256"],"bytes":len(data),"volume_m3":file["volume_m3"],"volume_error_m3":file["volume_error_m3"],"centroid_error_m":file["centroid_error_m"],"material_probes":file["material_probes"]})
        rows.append(dict(operation=op,native_volume_m3=m["volume_m3"],native_centroid_m=m["centroid_m"],euler=euler,
                         topology=q["topology_counts"],source_sha256=sha(src),result_sha256=sha(dst),
                         step=files,cli_takeoff_complete=False,area_status="unavailable",bounds_status="unavailable",cold_redo_byte_equal=True))
    negative,=a["negative_cases"]
    neg=root/negative["case"]
    need(negative["family"]=="cylinder" and negative["atomic"] is True and sha(neg/"source.checkpoint.json")==negative["source_sha256"] and sha(neg/"boolean.commands.json")==negative["commands_sha256"],"actual negative provenance mismatch")
    negs={r["op"]:r for r in s["negative"]};need(set(negs)==set("idu") and len(s["negative"])==3,"portable negative coverage incomplete")
    for op,r in negs.items():
        need(hash_bytes(frames[f"negative.{op}.unchanged"])==r["unchanged_sha256"]==negative["source_sha256"] and json.loads(frames[f"negative.{op}.diagnostic"])==r["diagnostic"],"portable negative proof mismatch")
    return dict(schema="tomo.g3.bounded-cylinder/1",family="cylinder",bounded_product_passed=True,full_g1_passed=False,cone_status="unmeasured by this carrier",
                cli_sha256=sha(cli),cli_receipt_sha256=sha(gate),portable_receipt_sha256=sha(summary),cases=rows,
                independent_step_witnesses=sum(len(r["step"]) for r in rows),
                actual_cli_atomic_refusals=1,portable_atomic_refusals=3,parity=dict(bytes_each=len(n),sha256=hash_bytes(n),records=len(frames),raw_byte_identical=True,proof_module_bytes=wasm.stat().st_size,proof_module_sha256=sha(wasm)),
                scope="bounded level-intersection cylinder family only; independently checked STEP; native volume/centroid; partial CLI takeoff; no product WASM size or release performance")
def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("artifacts","cli","gate","portable","summary","out"):p.add_argument("--"+name,required=True,type=Path)
    o=p.parse_args();d=collect(o.artifacts,o.cli,o.gate,o.portable,o.summary);o.out.mkdir(parents=True,exist_ok=True);need(not any(o.out.iterdir()),"output not empty")
    (o.out/"receipt.json").write_text(json.dumps(d,indent=2)+"\n")
    lines=["# G3 bounded cylinder actual correctness panel","","No full G1/cone claim. No complete takeoff, release performance or shipped product WASM claim.","","| Operation | Native volume m³ | Euler | AP214/AP242 bytes |","|---|---:|---:|---:|"]
    for x in d["cases"]:lines.append(f"| {x['operation']} | {x['native_volume_m3']:.12f} | {x['euler']} | {x['step'][0]['bytes']}/{x['step'][1]['bytes']} |")
    lines.extend(["",f"Independent STEP witnesses: {d['independent_step_witnesses']}; all actual raw STEP carriers match native/WASM proof and cold redo.",f"Actual raw proof outputs: {d['parity']['bytes_each']} bytes each, {d['parity']['records']} records, SHA-256 {d['parity']['sha256']}.",f"Actual Node proof-only module: {d['parity']['proof_module_bytes']} bytes, SHA-256 {d['parity']['proof_module_sha256']}. Not the packaged product WASM.",f"Atomic unsupported non-level geometry: {d['actual_cli_atomic_refusals']} actual CLI negative, {d['portable_atomic_refusals']} portable negatives.","Native volume and centroid are available; CLI takeoff is incomplete (exit 2, trimmed roof area and bounds unavailable)."])
    (o.out/"receipt.md").write_text("\n".join(lines)+"\n")
if __name__=="__main__":main()

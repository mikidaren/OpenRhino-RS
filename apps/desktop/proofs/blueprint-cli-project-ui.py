"""Real CLI-produced TSA1 Blueprint project, native GUI cold-open and save witness.

Build and run tomo3d kernel bake-blueprint first; pass actual .tomo3d output.
Serve with the real kernel WASM (VITE_PRISM_WASM=1 VITE_CANONICAL_KERNEL=1
VITE_CANONICAL_ARCHIVE_READ=1), or a packaged build; no mocked geometry.
CHROMIUM_PATH=/path/to/chrome python blueprint-cli-project-ui.py URL CLI.tomo3d OUTPUT_DIR TOMO3D_CLI
"""
import hashlib
import json
import os
import re
import runpy
import struct
import subprocess
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url, source_name, out_name, cli_name = sys.argv[1:5]
cli=Path(cli_name).resolve()
assert urlsplit(url).hostname in {"localhost", "127.0.0.1", "::1"}
source, out = Path(source_name), Path(out_name)
out.mkdir(parents=True, exist_ok=True)
shared = runpy.run_path(str(Path(__file__).with_name("rhino-shortcut-routing.py")))

def inner(data):
    if data[:4] != b"TSA1":
        return data
    index_len, project_len = struct.unpack("<II", data[4:12])
    assert len(data) == 12 + index_len + project_len
    assert json.loads(data[12:12+index_len]) == {"items": [], "instances": []}
    return data[12+index_len:]

raw = source.read_bytes()
assert raw[:4] == b"TSA1", "Must be actual portable CLI output"
legacy_bytes = inner(raw)
reference = json.loads(legacy_bytes)
assert reference["schemaVersion"] == "tomo3d.project.kernel-session/2"
assert reference["kernelRevision"] == 1
assert reference["projectMetadata"]["blueprint"]["clusters"]
assert reference["projectMetadata"]["commentGroups"]
legacy = out / "legacy-misnamed.tomo3d"
legacy.write_bytes(legacy_bytes)
explicit = out / "legacy.tomo3d.json"
explicit.write_bytes(legacy_bytes)

def run_native(*args):
    result=subprocess.run([str(cli),*map(str,args)],check=True,capture_output=True,text=True,encoding="utf8")
    return json.loads(result.stdout)

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

reference_cp=out/"reference.checkpoint.json"
reference_cp.write_bytes(reference["kernelCheckpoint"].encode("utf8"))
base_context=run_native("kernel","checkpoint-context",reference_cp,"--expect-revision",1,"--expect-sha256",sha(reference_cp))
assert base_context["undo_depth"]==1 and base_context["redo_depth"]==0
# A single independent authored edit lets the existing kernel attest the entire
# prior decoded history, independently of /7 compact versus /4 GUI carrier.
command=out/"proof-edit.json"
placement={"origin":{"x":20,"y":20,"z":0},"x_axis":{"x":1,"y":0,"z":0},"y_axis":{"x":0,"y":1,"z":0},"normal":{"x":0,"y":0,"z":1}}
command.write_text(json.dumps({"schema":"tomo.cli.kernel-batch/1","expected_revision":1,"commands":[{"type":"box","id":"portable-package-history-proof","placement":placement,"width":1,"depth":1,"height":1}]}),encoding="utf8")

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"], args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    for name, path in [("tsa1",source), ("misnamed-v2",legacy), ("explicit-v2-json",explicit)]:
        page = browser.new_page(viewport={"width":1600,"height":950},locale="en-US",accept_downloads=True)
        errors=[]
        page.on("pageerror",lambda error:errors.append(str(error)))
        page.add_init_script(shared["OBSERVE"]+"\nlocalStorage.setItem('tomo3d.viewportInteraction.v1','rhino');")
        page.set_default_timeout(90000)
        page.goto(url,wait_until="domcontentloaded")
        expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=90000)
        page.get_by_label("Open TOMO3D project").set_input_files(path)
        expect(page.locator(".rhino-status-bar__selection-total")).to_have_text(re.compile(r"/\s*1\s*objects"),timeout=90000)
        graph=page.wait_for_function("""()=>proof.calls.findLast(c=>c.request.op==='read'&&c.reply.ok&&c.reply.result?.documentGraph?.status==='ready')?.reply.result.documentGraph""",timeout=90000).json_value()
        assert len(graph["objects"])==1 and len(graph["materials"])==1
        shared["issue"](page,"Grasshopper")
        page.locator('[data-bp-cluster="1"]').wait_for(timeout=90000)
        with page.expect_download(timeout=90000) as download:
            shared["issue"](page,"Save")
        saved_path=out/(name+"-resaved.tomo3d.json")
        download.value.save_as(saved_path)
        resaved=json.loads(inner(saved_path.read_bytes()))
        assert resaved["kernelRevision"]==reference["kernelRevision"]
        cp=out/(name+"-resaved.checkpoint.json")
        cp.write_bytes(resaved["kernelCheckpoint"].encode("utf8"))
        context=run_native("kernel","checkpoint-context",cp,"--expect-revision",1,"--expect-sha256",sha(cp))
        for key in ("revision","undo_depth","redo_depth","active_entities","document_graph"):
            assert context[key]==base_context[key], f"Native {key} changed on open/save"
        original_history=json.loads(reference["kernelCheckpoint"])
        saved_history=json.loads(resaved["kernelCheckpoint"])
        for key in ("current","cursor","allocated","allocated_topology"):
            assert saved_history[key]==original_history[key], f"Native identity {key} changed on open/save"
        next_cp=out/(name+"-history-proof.checkpoint.json")
        run_native("kernel","apply","--commands",command,"--checkpoint-in",cp,"--checkpoint-out",next_cp,"--checkpoint-schema","compact")
        proof=run_native("kernel","checkpoint-context",next_cp,"--expect-revision",2,"--expect-sha256",sha(next_cp),"--prior-checkpoint",reference_cp,"--expect-prior-sha256",sha(reference_cp),"--expect-added-edits",1)["history_transition"]
        assert proof["ordered_prior_history_prefix_preserved"] and proof["prior_entity_ids_reserved"] and proof["prior_topology_ids_reserved"] and proof["prior_document_ids_reserved"]
        for field in ("clusters","wires"):
            assert resaved["projectMetadata"]["blueprint"][field]==reference["projectMetadata"]["blueprint"][field]
        assert resaved["projectMetadata"]["commentGroups"]==reference["projectMetadata"]["commentGroups"]
        assert not errors, errors
        page.close()
        print(f"PASS actual {name}: native cold-open, one B-Rep, graph/cluster/comment metadata and complete decoded native history and IDs unchanged on GUI Save",flush=True)
    browser.close()

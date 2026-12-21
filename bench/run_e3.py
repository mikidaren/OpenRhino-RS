#!/usr/bin/env python3
"""Run the TOMO architectural suite using a prebuilt local tomo3d. No downloads."""
import argparse
import csv
from decimal import DecimalException
from xml.etree.ElementTree import ParseError
from collections import Counter
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time

BASE = Path(__file__).resolve().parent
MAX_IO = 32 * 1024 * 1024
SAFE = re.compile(r"[A-Za-z0-9_.-]+")
ROUTES = {"kernel", "make2d-exact", "render-exact", "lint", "takeoff", "mass-props", "mcp"}
WRITES = {"--checkpoint-out", "--out"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), allow_nan=False).encode("utf-8")


def digest_file(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for buf in iter(lambda: stream.read(262144), b""):
            h.update(buf)
    return h.hexdigest()


def safe_path(root, rel):
    parts = rel.split("/")
    require(all(SAFE.fullmatch(p) and p not in (".", "..") for p in parts), f"unsafe path: {rel}")
    path = root.joinpath(*parts).resolve()
    require(path.is_relative_to(root.resolve()), f"path escapes fixture/output root: {rel}")
    return path


def fixture_path(base, rel):
    here = safe_path(base, rel)
    return here if here.exists() or base.resolve() == (BASE/"fixtures").resolve() else safe_path(BASE/"fixtures", rel)


def cli_argv(raw, fixture, out):
    require(isinstance(raw, list) and 0 < len(raw) <= 64, "expected local CLI arguments")
    require(all(isinstance(a, str) for a in raw), "CLI arguments must be strings")
    require(raw[0] in ROUTES, "entry point is not a permitted TOMO command")
    if raw[0] == "kernel":
        require(raw[1:2] in (["step"], ["apply"], ["skp-export"], ["skp-import"]), "unsupported kernel entry")
    if raw[0] == "mcp":
        require(raw == ["mcp", "--profile", "exact-cad"], "only the exact CAD MCP profile is permitted")
    result = []
    for i, val in enumerate(raw):
        writing = i > 0 and raw[i - 1] in WRITES
        if i > 0 and raw[i-1] in {"--body-id","--curtain-entity-id","--entity-id"}:
            require(1 <= len(val) <= 256 and re.fullmatch(r"[a-zA-Z0-9_. -]+",val) and val==val.strip(),
                    "invalid persistent selector ID")
            result.append(val)
        elif val.startswith("{out}/"):
            result.append(str(safe_path(out, val[len("{out}/"):])))
        elif val.startswith("{fixture}/") and not writing:
            result.append(str(fixture_path(fixture, val[len("{fixture}/"):])))
        else:
            require(not writing and SAFE.fullmatch(val) and val not in [".", ".."],
                    f"invalid CLI token or output destination: {val}")
            result.append(val)
    return result


def run_process(binary, args, stdin, work, timeout):
    """Whole new-process latency; POSIX wait4 reports this child's own high-water RSS."""
    with tempfile.TemporaryFile() as src, tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        src.write(stdin)
        src.seek(0)
        start = time.perf_counter_ns()
        p = subprocess.Popen([str(binary), *args], stdin=src, stdout=stdout, stderr=stderr,
                             cwd=work, shell=False)
        rss, method = None, None
        if hasattr(os, "wait4"):
            hit = threading.Event()
            def expire():
                try:
                    os.kill(p.pid, signal.SIGKILL)
                    hit.set()
                except ProcessLookupError:
                    pass
            timer = threading.Timer(timeout, expire)
            timer.daemon = True
            timer.start()
            try:
                _, ws, us = os.wait4(p.pid, 0)
                end = time.perf_counter_ns()
                p.returncode = os.waitstatus_to_exitcode(ws)
            finally:
                timer.cancel()
                timer.join()
            if hit.is_set():
                raise ValueError("CLI process timed out")
            if sys.platform.startswith("linux") or sys.platform == "darwin":
                rss = int(us.ru_maxrss) * (1 if sys.platform == "darwin" else 1024)
                method = "wait4.ru_maxrss"
        else:
            try:
                p.wait(timeout=timeout)
                end = time.perf_counter_ns()
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()
                raise ValueError("CLI process timed out")
        stdout.seek(0)
        stderr.seek(0)
        a, b = stdout.read(MAX_IO + 1), stderr.read(MAX_IO + 1)
        require(len(a) <= MAX_IO and len(b) <= MAX_IO, "CLI output exceeds capture limit")
        return a, b, {"exit_code": p.returncode, "wall_ns": end - start,
                      "peak_rss_bytes": rss, "peak_rss_method": method}


def dotted(value, key):
    if key == "":
        return value
    for token in key.split("."):
        value = value[int(token)] if isinstance(value, list) else value[token]
    return value


def equal_json(actual, expected):
    if isinstance(expected,list):
        return isinstance(actual,list) and len(actual)==len(expected) and all(
            equal_json(x,y) for x,y in zip(actual,expected))
    if isinstance(expected,dict):
        return isinstance(actual,dict) and actual.keys()==expected.keys() and all(
            equal_json(actual[k],v) for k,v in expected.items())
    return type(actual) is not bool and type(expected) is not bool and actual==expected or (
        type(expected) is bool and type(actual) is bool and actual==expected)


def assert_result(spec, value, code, out):
    require(isinstance(spec, dict) and spec.keys() <= {"exit_code", "json", "files", "approx","intervals","lengths"},
            "unrecognised expected assertion")
    require(code == spec.get("exit_code", 0), f"unexpected process exit ({code})")
    for key, wanted in spec.get("json", {}).items():
        got = dotted(value, key)
        # JSON true != 1; count 3 and real 3.0 denote the same numeric value.
        require(equal_json(got,wanted),
                f"{key}: expected {wanted!r}, observed {got!r}")
    for key, test in spec.get("approx", {}).items():
        got, wanted, tol = dotted(value, key), test["value"], test["tolerance"]
        require(all(type(v) in (int,float) and math.isfinite(v) for v in (got,wanted,tol))
                and tol >= 0 and abs(got-wanted) <= tol,
                f"{key}: expected {wanted!r} +/- {tol!r}, observed {got!r}")
    for oracle in spec.get("intervals", []):
        low, high = dotted(value,oracle["lower"]), dotted(value,oracle["upper"])
        anchor,width = oracle["contains"],oracle["max_width"]
        require(all(type(v) in (float,int) and math.isfinite(v) for v in (low,high,anchor,width))
                and low <= anchor <= high and high-low <= width,
                f"expected {anchor} in [{low},{high}] of width <= {width}")
    for key, wanted in spec.get("lengths", {}).items():
        got = dotted(value, key)
        require(type(wanted) is int and wanted >= 0 and isinstance(got,(list,dict)) and len(got)==wanted,
                f"{key}: expected {wanted!r} entries, observed {len(got) if isinstance(got,(list,dict)) else None!r}")
    for name in spec.get("files", []):
        path = safe_path(out, name.removeprefix("{out}/"))
        require(path.is_file() and path.stat().st_size > 0, f"missing/empty file: {name}")
    return len(spec.get("json", {})) + len(spec.get("approx", {})) + len(spec.get("intervals", [])) + len(spec.get("lengths", {}))  # File presence is not a geometry oracle.


def tokenizer_spec(path, name):
    if not path and not name:
        return None, None
    require(path and name, "supply both --tokenizer-json and --tokenizer-name")
    from tokenizers import Tokenizer   # Optional, local model file only, no Hub.
    return Tokenizer.from_file(str(path)), {"name": name, "file_sha256": digest_file(path)}


def budget(payload, tokenizer):
    return {"bytes_utf8":len(payload), "tokens":(None if tokenizer is None else
            len(tokenizer.encode(payload.decode("utf-8"), add_special_tokens=False).ids))}


def mcp_receipt(request, response, tokenizer):
    req = [json.loads(line) for line in request.splitlines() if line.strip()]
    resp = [json.loads(line) for line in response.splitlines() if line.strip()]
    listings = {v["id"] for v in req if v.get("method") == "tools/list"}
    calls = [v for v in req if v.get("method") == "tools/call"]
    schemas = [v["result"]["tools"] for v in resp if v.get("id") in listings and "tools" in v.get("result", {})]
    require(not any("error" in v or v.get("result", {}).get("isError") for v in resp), "MCP error response")
    query_ids = [q["id"] for q in req if "id" in q]
    require(len(query_ids)==len(set(query_ids)) and
            Counter(query_ids)==Counter(q.get("id") for q in resp),
            "MCP request/response IDs do not correspond")
    return resp, {"request_wire":budget(request, tokenizer), "response_wire":budget(response, tokenizer),
                  "tool_schema_compact_utf8":budget(compact(schemas[0]), tokenizer) if len(schemas)==1 else None,
                  "tool_call_count":len(calls),
                  "single_call_compact_requests":[budget(compact(v),tokenizer) for v in calls],
                  "single_call_compact_responses":[budget(compact(v),tokenizer) for v in resp
                        if v.get("id") in {c["id"] for c in calls}]}


def request_bytes(spec):
    if spec is None:
        return b""
    if isinstance(spec, str):
        result = spec.encode("utf-8")
    else:
        rows = spec if isinstance(spec, list) else [spec]
        result = b"".join(compact(row) + b"\n" for row in rows)
    require(len(result) <= MAX_IO, "stdin exceeds limit")
    return result


def vector_oracle(kind, path, expected):
    from decimal import Decimal
    def row(vis, x, y, xx, yy):
        a, b = sorted(((Decimal(str(x)), Decimal(str(y))), (Decimal(str(xx)), Decimal(str(yy)))))
        require(vis in ("visible", "hidden"), "invalid line layer")
        return (vis, *a, *b)
    layers = {"Make2D_Visible":"visible", "Make2D_Hidden":"hidden"}
    found = []
    if kind == "svg-opening":
        import xml.etree.ElementTree as et
        doc = et.parse(path).getroot()
        def tag(t): return "{http://www.w3.org/2000/svg}" + t
        require(doc.tag == tag("svg"), "not SVG")
        for name, vis in layers.items():
            group = doc.find(f".//{tag('g')}[@id='{name}']")
            require(group is not None and ("stroke-dasharray" in group.attrib) == (vis == "hidden"),
                    "missing group or wrong dash style")
            for e in group:
                require(e.tag == tag("line"), "nonlinear vector fixture stroke")
                found.append(row(vis, *(e.attrib[k] for k in ["x1","y1","x2","y2"])))
        require(len(doc.findall(".//" + tag("line"))) == len(found), "unexpected stroke outside layers")
        box = [Decimal(s) for s in doc.attrib["viewBox"].split()]
        for attr, span in zip(("width", "height"), box[2:]):
            dim = doc.attrib[attr]
            require(dim.endswith("mm") and abs(Decimal(dim[:-2]) - 1000 * span) <= Decimal("1e-9"),
                    "SVG physical page does not agree with coordinate units")
    else:
        lines = path.read_text(encoding="ascii").splitlines()
        require(len(lines)%2 == 0, "unpaired DXF group")
        pairs = [(int(lines[i]), lines[i+1].strip()) for i in range(0,len(lines),2)]
        i = pairs.index((9,"$INSUNITS"))
        require(pairs[i+1] == (70,"6"), "DXF units are not metres")
        i = pairs.index((2,"ENTITIES")) + 1
        while i < len(pairs) and pairs[i] != (0,"ENDSEC"):
            require(pairs[i] == (0,"LINE"), "unexpected DXF entity")
            j = i+1
            while j < len(pairs) and pairs[j][0] != 0:
                j += 1
            codes = dict(pairs[i+1:j])
            require(all(Decimal(codes.get(n, "0")) == 0 for n in (30,31)), "nonplanar DXF line")
            found.append(row(layers[codes[8]], *(codes[n] for n in (10,20,11,21))))
            i = j
        require(i < len(pairs), "unterminated DXF entity section")
    if expected is not None:
        require(Counter(found) == Counter(row(*r) for r in expected), "exact vector endpoints/layers differ")
    return {"line_count":len(found),"visible_segments":sum(r[0]=="visible" for r in found),
            "hidden_segments":sum(r[0]=="hidden" for r in found),
            "max_endpoint_error_m":0 if expected is not None else None}


def freecad_observation(step, path, program, lib, out, timeout):
    require(program is not None, "independent FreeCAD reader not configured")
    heights = step.get("section_planes_m", [])
    require(isinstance(heights, list) and len(heights) <= 8 and all(
        type(z) in (int, float) and math.isfinite(z) for z in heights),
        "invalid independent section elevations")
    probes = step.get("inside_probes_m", [])
    require(isinstance(probes,list) and len(probes)<=16 and all(
        isinstance(pt,list) and len(pt)==3 and all(
            type(v) in (int,float) and math.isfinite(v) for v in pt) for pt in probes),
        "invalid independent solid classification probes")
    config={"sections_m":heights,"probes_m":probes}
    argv = [str(BASE/"freecad_step_witness.py"), str(path)]
    if lib is not None:
        argv.append(str(lib))
    stdout, stderr, metrics = run_process(program, argv, compact(config), out, timeout)
    require(metrics["exit_code"] == 0, "FreeCAD independent readback failed: " +
            stderr.decode("utf-8", errors="replace")[:512])
    marker = b"TOMO_FREECAD_OBSERVATION="
    rows = [line[len(marker):] for line in stdout.splitlines() if line.startswith(marker)]
    require(len(rows) == 1, "missing or duplicate independent FreeCAD observation")
    obs = json.loads(rows[0])
    require(obs.get("reader") == "FreeCAD" and obs.get("valid") is True and
            obs.get("closed") is True and obs.get("solid_count") == 1 and
            obs.get("shell_count") == 1, "independent STEP shape is not one valid closed solid")
    require(isinstance(obs.get("reader_version"), str), "missing independent CAD reader version")
    return obs


def witness(step, out, freecad_program=None, freecad_lib=None, limit=60):
    args = step["args"]
    require(isinstance(args, list) and len(args) == 2 and args[1].startswith("{out}/"), "bad witness arguments")
    kind, path = args[0], safe_path(out, args[1].removeprefix("{out}/"))
    require(path.is_file() and path.stat().st_size <= MAX_IO, "missing or oversized native drawing")
    if kind == "freecad-step":
        return freecad_observation(step,path,freecad_program,freecad_lib,out,limit)
    if kind in ("svg-opening", "dxf-opening"):
        return vector_oracle(kind, path, step.get("expected_segments"))
    if kind == "takeoff-csv":
        with path.open(encoding="utf-8",newline="") as handle:
            raw=list(csv.DictReader(handle,strict=True))
        require(raw and raw[0]["record_kind"]=="report", "missing CSV report record")
        top=json.loads(raw[0]["record_json"])
        require(type(top.get("complete")) is bool and raw[0]["report_or_group_complete"]==
                str(top["complete"]).lower(), "mismatched CSV report completion")
        rows=[]
        for r in raw[1:]:
            require(r["record_kind"] in ("entity","group"), "unexpected CSV record kind")
            if r["record_kind"]=="group": continue
            serialized=json.loads(r["record_json"])
            result={"entity_id":r["entity_id"]}
            for field in ("volume_m3","curtain_lower_m2","curtain_upper_m2"):
                result[field]=None if r[field]=="" else float(r[field])
                require(result[field] is None or math.isfinite(result[field]),"nonfinite CSV metric")
            require(result["volume_m3"]==serialized["volume_m3"] and
                    result["curtain_lower_m2"]==serialized["curtain_area_m2"]["lower"] and
                    result["curtain_upper_m2"]==serialized["curtain_area_m2"]["upper"],
                    "CSV quantity columns disagree with exported entity record")
            rows.append(result)
        return {"schema":top["schema"],"complete":top["complete"],"rows":rows}
    if kind == "checkpoint-native3dm":
        doc=json.loads(path.read_bytes())
        require(len(doc["edits"])==1, "expected one atomic document edit")
        graph=doc["edits"][0]["document"]
        tables=("layers","materials","groups","definitions","objects","instances")
        require(all(isinstance(graph[t],list) for t in tables), "document table missing")
        return {"schema":doc["schema"], "edit_count":1, "metres_per_unit":graph["metres_per_unit"],
                **{table:len(graph[table]) for table in tables}}
    require(kind == "step-solid", "unknown native witness")
    source = path.read_text(encoding="ascii")
    # Remove STEP string literals/comments, then count actual Part 21 records,
    # not names embedded in product labels. This is not a sewing/mass check.
    # Parse the writer's actual FILE_SCHEMA record from the header. The
    # restricted schema labels below are independent of the JSON export
    # receipt. A structural witness without a schema remains non-geometric.
    header = re.sub(r"/\*.*?\*/", " ", source, flags=re.S).partition("DATA;")[0]
    match = re.search(r"(?m)^FILE_SCHEMA\s*\(\s*\('([A-Z0-9_]+)'\)\s*\)\s*;",header)
    file_schema = match.group(1) if match else None
    clean = re.sub(r"'(?:''|[^'])*'|/\*.*?\*/", " ", source, flags=re.S)
    require("ISO-10303-21;" in clean and "END-ISO-10303-21;" in clean, "missing Part 21 delimiters")
    counts = Counter(re.findall(r"#\d+\s*=\s*([A-Z][A-Z0-9_]*)\s*\(", clean))
    # Complex STEP instances are a list of typed record components. Count only
    # top-level component names; nested typed attribute values are not entities.
    for record in re.finditer(r"#\d+\s*=\s*\(([^;]+)\)\s*;",clean):
        body=record.group(1); depth=0; prev=None
        for token in re.findall(r"[A-Z][A-Z0-9_]*|[()]",body):
            if token=="(":
                if depth==0 and prev and prev not in ("(",")"):
                    counts[prev]+=1
                depth+=1
            elif token==")":
                depth-=1
                require(depth>=0,"malformed STEP complex record")
            prev=token
        require(depth==0,"unbalanced STEP complex record")
    mesh_count = sum(n for kind,n in counts.items() if
                     kind == "FACETED_BREP" or kind.startswith(("TRIANGULATED_", "TESSELLATED_")))
    return {"solid_count":counts["MANIFOLD_SOLID_BREP"],"surface_types":dict(counts),"file_schema":file_schema,
            "mesh_entity_count":mesh_count,
            "independent_geometric_mass":None}


def file_inputs(step, fixtures, out):
    rows = []
    for i, token in enumerate(step["args"]):
        if token.startswith("{fixture}/"):
            path = fixture_path(fixtures, token[len("{fixture}/"):])
        elif token.startswith("{out}/") and (i == 0 or step["args"][i-1] not in WRITES):
            path = safe_path(out, token[len("{out}/"):])
        else: continue
        rows.append({"name":token,"bytes":path.stat().st_size,"sha256":digest_file(path)})
    return rows


def provenance(cases):
    variants = {}
    for c in cases:
        for run in c["runs"]:
            for i,st in enumerate(run["steps"]):
                for row in st.get("inputs",[]):
                    key = row["name"] if row["name"].startswith("{fixture}/") else c["id"]+"/"+row["name"]
                    variants.setdefault(key,set()).add((row["bytes"],row["sha256"]))
    return [{"name":key, "versions":[{"bytes":n,"sha256":h} for n,h in sorted(items)]}
            for key,items in sorted(variants.items())]


def case_run(case, binary, fixtures, temp, repeats, limit, tokenizer, freecad_program=None, freecad_lib=None, retain=False):
    status = case["status"]
    require(status in ("supported", "blocked_prerequisite"), "unknown case status")
    result = {"id":case["id"],"title":case["title"],"kind":case["kind"],"status":"blocked",
              "runs":[],"notes":case.get("notes"),"oracle_reference":case.get("oracle"),"verified_assertions":0}
    if status == "blocked_prerequisite":
        return result
    require(bool(case["steps"]), "supported case needs at least one step")
    if freecad_program is None and any(
        step.get("entry") == "witness" and step.get("args", [])[:1] == ["freecad-step"]
        for step in case["steps"]
    ):
        result["detail"] = "Independent FreeCAD readback required; supply --freecad-python (and --freecad-lib if needed)."
        return result
    out=Path(temp)
    try:
        for number in range(repeats):
            if retain:
                require(case["id"].isalnum() or all(c.isalnum() or c=="-" for c in case["id"]), "unsafe case id")
                out = Path(temp)/case["id"]/f"repeat-{number+1}"
                out.mkdir(parents=True,exist_ok=False)
            else:
                out = Path(tempfile.mkdtemp(dir=temp))
            rec = {"index":number+1, "steps":[]}
            result["runs"].append(rec)
            num_assertions = 0
            for idx, step in enumerate(case["steps"]):
                expected = step.get("expected", case.get("expected", {}) if idx+1==len(case["steps"]) else {})
                entry = step["entry"]
                m = {"entry":entry,"command":step["args"][:2] if step["args"][:1]==["kernel"] else step["args"][:1]}
                rec["steps"].append(m)
                m["inputs"]=file_inputs(step,fixtures,out)
                if entry == "witness":
                    obs = witness(step, out, freecad_program, freecad_lib, limit)
                    m["observed"] = obs
                    code = 0
                else:
                    require(entry=="cli", "unknown benchmark entry")
                    args = cli_argv(step["args"], fixtures, out)
                    payload = request_bytes(step.get("stdin"))
                    if "stdin_file" in step:
                        name=step["stdin_file"]
                        require(isinstance(name,str) and name.startswith("{fixture}/") and "stdin" not in step,
                                "stdin_file must name one fixture file only")
                        src=fixture_path(fixtures,name.removeprefix("{fixture}/"))
                        require(src.stat().st_size<=MAX_IO, "oversized MCP request fixture")
                        payload=src.read_bytes()
                    require(not payload or args[0]=="mcp", "stdin only supported for MCP")
                    if args[0]=="mcp":
                        logical=step.get("stdin_file",f"mcp-stdin-step-{idx+1}")
                        m["inputs"].append({"name":logical,"bytes":len(payload),
                            "sha256":hashlib.sha256(payload).hexdigest(),"use":"mcp-stdin"})
                    stdout, stderr, metrics = run_process(binary, args, payload, out, limit)
                    m.update(metrics)
                    code = metrics["exit_code"]
                    if code != expected.get("exit_code", 0):
                        raise ValueError(f"{args[0]} exited {code}: {stderr.decode('utf-8', errors='replace')[:512]}")
                    if args[0]=="mcp":
                        obs, m["mcp"] = mcp_receipt(payload, stdout, tokenizer)
                    else:
                        obs = json.loads(stdout) if stdout.strip() else None
                        if args[0]=="lint" and isinstance(obs,dict):
                            m["lint_bodies"]=[{"id":b["body_id"], "watertight":b.get("watertight"),
                                "status":b.get("status"),"shells":[{"euler":sh.get("euler_characteristic"),
                                "free_edges":len(sh["free_edges"])} for sh in b.get("shells",[])]}
                                for b in obs.get("bodies",[])]
                n = assert_result(expected, obs, code, out)
                m["json_assertions"] = n
                m["observed_assertions"] = {k:dotted(obs,k) for k in expected.get("json",{})}
                m["observed_lengths"] = {k:len(dotted(obs,k)) for k in expected.get("lengths",{})}
                m["absolute_errors"] = {k:abs(dotted(obs,k)-t["value"]) for k,t in expected.get("approx",{}).items()}
                m["intervals"] = [{"lower":dotted(obs,t["lower"]),"upper":dotted(obs,t["upper"]),
                    "width":dotted(obs,t["upper"])-dotted(obs,t["lower"]),"contains":t["contains"]}
                    for t in expected.get("intervals",[])]
                num_assertions += n
            require(num_assertions>0, "no semantic result assertion; successful launch is not a pass")
            result["verified_assertions"] += num_assertions
        result["status"] = "passed"
    except (KeyError, IndexError, TypeError, ValueError, OSError, DecimalException, ParseError, csv.Error) as err:
        message=str(err)
        for path, logical in [(out,"{out}"),(fixtures,"{fixture}"),(BASE/"fixtures","{fixture}"),(temp,"{temp}")]:
            message=message.replace(str(path),logical)
        result.update(status="failed", detail=message)
    return result


def summary(cases):
    # Unit of measurement is one separately launched CLI command. Do not
    # combine timings from different commands into a synthetic cold metric.
    for c in cases:
        h = {}
        for run in c["runs"]:
            for i, s in enumerate(run["steps"]):
                if "wall_ns" not in s:
                    continue
                h.setdefault(i,[]).append(s)
        c["process_summary"] = []
        for i, rows in sorted(h.items()):
            wall = sorted(s["wall_ns"] for s in rows)
            rss = [s["peak_rss_bytes"] for s in rows if s["peak_rss_bytes"] is not None]
            c["process_summary"].append({"step":i+1,"command":" ".join(rows[0]["command"]),
                "samples":len(wall), "p50_ns":wall[math.ceil(.5*len(wall))-1],
                "p95_ns":wall[math.ceil(.95*len(wall))-1],"peak_rss_bytes":max(rss,default=None)})
    return dict(Counter(c["status"] for c in cases))


def lint_rates(cases):
    # One row per actual lint invocation/body on its FIRST repetition. Repeated
    # process samples are not independent model observations. Unknown outcomes
    # are kept visible and do not enter the denominator.
    bodies=[b for case in cases for run in case["runs"][:1] for step in run["steps"]
            for b in step.get("lint_bodies",[])]
    closed=[b["watertight"] for b in bodies if type(b["watertight"]) is bool]
    states=[b["status"] for b in bodies if b["status"] in ("verified","invalid")]
    # Lint only emits bool watertight AFTER kernel validation succeeds.
    # A later thickness violation is not a topology failure. Failed geometry
    # validation emits null watertight, with invalid or unverified status.
    invalid_validation=sum(b["watertight"] is None and b["status"]=="invalid" for b in bodies)
    def frac(good, count):
        return {"passed":good,"assessed":count,"unknown":len(bodies)-count,
                "rate":good/count if count else None}
    return {"unit":"first-run lint body observations; repeat model after STEP read is a distinct observation",
            "watertight":frac(sum(closed),len(closed)),
            "kernel_topology_and_geometry_validation":frac(len(closed),len(closed)+invalid_validation),
            "lint_status_including_topology":frac(states.count("verified"),len(states))}


def markdown(report):
    def cell(value): return str(value).replace("|","\\|").replace("\n"," ")
    rows=["# TOMO3D architectural benchmarks","","Fresh processes; system file caches are not reset. "
          "A blocked case is not a pass. A missing metric is unmeasured.","",
          "| Case | Status | Command | p50 (ms) | p95 (ms) | Peak RSS (bytes) |","|---|---|---|---:|---:|---:|"]
    for c in report["cases"]:
        for s in c["process_summary"] or [None]:
            data=[c["id"],c["status"],s["command"] if s else "—",
                  f"{s['p50_ns']/1e6:.3f}" if s else "—",f"{s['p95_ns']/1e6:.3f}" if s else "—",
                  s["peak_rss_bytes"] if s and s["peak_rss_bytes"] is not None else "—"]
            rows.append("| " + " | ".join(map(cell,data)) + " |")
        if c.get("detail") or c.get("notes"):
            rows.append(f"| ↳ | | {cell(c.get('detail') or c['notes'])} | | | |")
    if "inputs" in report:
        rows.extend(["","## Input provenance",
            "Logical names; SHA-256 prefixes below (full digests and lengths in JSON)."])
        for inp in report["inputs"]:
            rows.append("- "+inp["name"]+": "+", ".join(v["sha256"][:16] for v in inp["versions"]))
    rows.append("STEP entity inventories check Part 21 structure only. Only explicitly executed freecad-step witnesses establish independent CAD readback; the independent reader version is in their observations.")
    if "lint_rates" in report:
        rows.extend(["", "Lint coverage (first-run model observations): "+json.dumps(report["lint_rates"])])
    rows.extend(["", "## Evidence (first run per case)",
          "Only checks actually executed are listed. UTF-8 bytes are not model tokens."])
    for c in report["cases"]:
        if not c["runs"]: continue
        for step in c["runs"][0]["steps"]:
            assertions = step.get("observed_assertions", {})
            errors = step.get("absolute_errors", {})
            intervals = step.get("intervals", [])
            lengths = step.get("observed_lengths", {})
            if assertions or errors or intervals or lengths:
                rows.append(f"- {c['id']} / {' '.join(step['command'])}: assertions "
                            + json.dumps(assertions,ensure_ascii=False) + "; collection sizes " + json.dumps(lengths) + "; absolute errors "
                            + json.dumps(errors) + "; intervals " + json.dumps(intervals))
            if step.get("entry") == "witness" and step.get("command") == ["freecad-step"]:
                obs = step.get("observed", {})
                if obs:
                    rows.append(f"- {c['id']} / independent FreeCAD: " + json.dumps(obs,ensure_ascii=False))
            if step.get("mcp"):
                rows.append(f"- {c['id']} / MCP: "+json.dumps(step['mcp'],ensure_ascii=False))
    return "\n".join(rows)+"\n"


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tomo3d",type=Path,required=True,help="existing local CLI binary")
    parser.add_argument("--manifest",type=Path,default=BASE/"e3_cases.json")
    parser.add_argument("--fixtures",type=Path,default=BASE/"fixtures")
    parser.add_argument("--out",type=Path,required=True,help="new or empty result directory")
    parser.add_argument("--repeats",type=int,default=3)
    parser.add_argument("--retain-artifacts",action="store_true",help="retain actual per-repeat public case output files")
    parser.add_argument("--timeout",type=float,default=60)
    parser.add_argument("--tokenizer-json",type=Path)
    parser.add_argument("--tokenizer-name")
    parser.add_argument("--freecad-python",type=Path,
                        help="local Python executable with importable FreeCAD and Part modules; required for independent STEP witness")
    parser.add_argument("--freecad-lib",type=Path,
                        help="optional local path containing FreeCAD.so/Part.so for the selected interpreter")
    opts=parser.parse_args()
    require(1<=opts.repeats<=100 and 0<opts.timeout<=600,"invalid repetition/timeout")
    binary=opts.tomo3d.resolve(strict=True)
    require(binary.is_file(), "CLI path is not a file")
    fc = opts.freecad_python.resolve(strict=True) if opts.freecad_python else None
    fc_lib = opts.freecad_lib.resolve(strict=True) if opts.freecad_lib else None
    require(fc is None or fc.is_file(), "FreeCAD Python is not a file")
    require(fc_lib is None or (fc is not None and fc_lib.is_dir()), "--freecad-lib needs --freecad-python and a module directory")
    manifest=json.loads(opts.manifest.read_bytes())
    require(manifest["schema"]=="tomo.bench.architecture/1", "unrecognised manifest")
    cases=manifest["cases"]
    ids=[c["id"] for c in cases]
    require(len(ids)==len(set(ids))==12, "suite must list exactly 12 distinct cases")
    fmt, info=tokenizer_spec(opts.tokenizer_json,opts.tokenizer_name)
    opts.out.mkdir(parents=True,exist_ok=True)
    require(not any(opts.out.iterdir()),"refusing to overwrite previous benchmark outputs")
    if opts.retain_artifacts:
        tmp=opts.out/"artifacts"
        tmp.mkdir()
        rows=[case_run(c,binary,opts.fixtures.resolve(),tmp,opts.repeats,opts.timeout,fmt,fc,fc_lib,retain=True) for c in cases]
    else:
        with tempfile.TemporaryDirectory() as tmp:
            rows=[case_run(c,binary,opts.fixtures.resolve(),tmp,opts.repeats,opts.timeout,fmt,fc,fc_lib) for c in cases]
    counts=summary(rows)
    report={"schema":"tomo.bench.results/1","manifest_sha256":digest_file(opts.manifest),
            "binary_sha256":digest_file(binary),"platform":platform.platform(),"python":platform.python_version(),
            "tokenizer":info,"repeats":opts.repeats,"latency_definition":"fresh process, OS cache not cleared",
            "counts":counts,"inputs":provenance(rows),"lint_rates":lint_rates(rows),"cases":rows}
    (opts.out/"report.json").write_text(json.dumps(report,indent=2,ensure_ascii=False)+"\n",encoding="utf-8")
    (opts.out/"report.md").write_text(markdown(report),encoding="utf-8")
    # 0 = all verified, 1 = failure, 2 = incomplete evidence.
    return 1 if counts.get("failed") else 2 if counts.get("blocked") else 0


if __name__=="__main__":
    try:
        sys.exit(main())
    except (ValueError,KeyError,OSError,ImportError) as exc:
        print(f"benchmark: {exc}",file=sys.stderr)
        sys.exit(1)

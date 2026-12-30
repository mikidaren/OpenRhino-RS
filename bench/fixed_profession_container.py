#!/usr/bin/env python3
"""Four real managed architectural compartments (1,500 exact bodies each).

Build the latest fixed_architecture_bench release example and the production
Tauri library test binary with pack6_native_bench_tests registered. Invoke the
test binary directly (not cargo test) so each RSS/wall sample is one fresh
process. Each full host open retains four native sessions simultaneously;
selective opens retain only Architecture. Ordinary OS cache, no cache flushing.
Preparation, source verification, and edits are separate from cold metrics.
"""
import argparse
import json
import platform
import re
import statistics
from pathlib import Path

from fixed_architecture_cli import check, file_identity, legacy, load

KINDS = {"planning", "architecture", "landscape", "construction"}


def invoke(raw, label, binary, args):
    result, reply = legacy.run(raw, label, binary, args)
    time_text = (raw/f"{label}.time.txt").read_text()
    match = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)",time_text)
    result["peak_rss_kib"] = int(match.group(1)) if match else None
    check(result["return_code"] == 0, f"{label} failed: see raw stderr/stdout")
    check(result["peak_rss_kib"] is not None, "missing process peak RSS")
    return result, reply


def run(a, report):
    raw=a.out/"raw"
    raw.mkdir()
    app=a.out/"app-data"
    app.mkdir(mode=0o700)
    sources=a.out/"sources"
    result,_=invoke(raw,"profession-sources",a.helper,["profession-sources",a.fixed,sources])
    report["source_setup"]=result
    source=load(sources/"manifest.json")
    check(len(source["sections"])==4 and all(s["count"]==1500 and s["historyDepths"]==[2,0] for s in source["sections"]),
          "expected four real 1500-body native fixtures")
    report["source_inventory"]=source
    fixture_path=a.out/"fixture.json"
    def host(mode,label):
        dest=a.out/f"{label}.json"
        result,_=invoke(raw,label,Path("/usr/bin/env"),[
            f"TOMO_PACK6_MODE={mode}",f"TOMO_PACK6_APP_DATA={app}",
            f"TOMO_PACK6_SOURCES={sources}",f"TOMO_PACK6_FIXTURE={fixture_path}",
            f"TOMO_PACK6_RECEIPT={dest}",a.host_test,"--ignored","--exact",a.test_name,"--nocapture"])
        check(dest.is_file(),"host test did not execute exact fixture entrypoint")
        return result, load(dest)
    setup,fixture=host("setup","fixture")
    report["managed_setup"]=setup
    manifest=fixture["manifest"]
    bundle=app/"profession-projects-v1"/f"{manifest['bundleId']}.tomo"
    report["initial_bundle"]=file_identity(bundle)
    report["fixture"]=fixture
    def verify(label):
        result,reply=invoke(raw,label,a.cli,["profession-project","verify",bundle])
        check(reply["ok"] is True,"production container verification failed")
        check(reply["anchorEndpoints"] and all(a["source"]==a["target"]=="verified"
              for a in reply["anchorEndpoints"]),"cross-profession anchors not verified")
        sections={r["profession"]:r for r in reply["loadedSections"]}
        check(set(sections)==KINDS and len(reply["loadedSections"])==4,
              "full native verification did not open exactly four sections")
        check(all(r["topology"]["bodies"]==1500 for r in sections.values()),
              "cold verification body count differs")
        result["receipt"]=reply
        return result,sections
    before,matched_before=verify("initial-full-verification")
    report["initial_full_verification"]=before
    # Alternate order to avoid always privileging a single warm-cache path.
    modes={"architecture":[],"full":[]}
    for i in range(a.repeats):
        for mode in (("full","architecture") if i%2==0 else ("architecture","full")):
            result,receipt=host(mode,f"host-{mode}-{i+1}")
            actual={r["profession"] for r in receipt["simultaneousLiveSections"]}
            check(actual==(KINDS if mode=="full" else {"architecture"}),
                  "measured host did not retain requested exact native sessions")
            result["receipt"]=receipt
            modes[mode].append(result)
    report["cold_host_opens"]=modes
    totals={}
    for mode,rows in modes.items():
        totals[mode]={
            "median_cold_open_ms":statistics.median(r["receipt"]["coldOpenMs"] for r in rows),
            "median_process_peak_rss_kib":statistics.median(r["peak_rss_kib"] for r in rows),
            "median_process_wall_seconds":statistics.median(r["wall_seconds"] for r in rows),
        }
    report["cold_host_medians"]=totals
    # Peak is the whole host child, including a one-body read witness. Cold
    # open wall is measured internally before that witness, and process wall
    # is also kept; no startup/setup conflation.
    full,select=totals["full"],totals["architecture"]
    report["cold_open_speedup_ratio"]=full["median_cold_open_ms"]/select["median_cold_open_ms"]
    report["process_peak_rss_reduction_fraction"]=1-select["median_process_peak_rss_kib"]/full["median_process_peak_rss_kib"]

    result,edits=host("edit","two-native-edit-cycles")
    report["native_edit_cycles"]={"measurement":result,"receipt":edits}
    check(len(edits["cycles"])==2,"expected two real native edit/save cycles")
    prev=manifest
    originals={row["profession"]:row for row in manifest["sections"]}
    for cycle in edits["cycles"]:
        current=cycle["manifest"]
        check(current["generation"]==prev["generation"]+1 and current["anchors"]==manifest["anchors"],
              "generation or cross-profession references drift")
        changed={row["profession"]:row for row in current["sections"]}
        for kind in KINDS-{"architecture"}:
            check(changed[kind]==originals[kind],f"unopened {kind} section hash or metadata drift")
        check(changed["architecture"]["sha256"]!=originals["architecture"]["sha256"],
              "actual Architecture edit not persisted")
        prev=current
    after,matched_after=verify("final-full-verification")
    report["final_full_verification"]=after
    for kind in KINDS-{"architecture"}:
        first,last=matched_before[kind],matched_after[kind]
        for field in ("sha256","checkpointSha256","topology","history","graph","revision"):
            check(first[field]==last[field],f"unopened {kind} {field} changed")
    first,last=matched_before["architecture"],matched_after["architecture"]
    check(last["revision"]==first["revision"]+2 and last["history"]==[first["history"][0]+2,0],
          "Architecture history not retained across two cold save cycles")
    check(last["topology"]==first["topology"] and last["checkpointSha256"]!=first["checkpointSha256"],
          "native topology or edit persistence mismatch")
    report["unopened_sections_exact"]=True
    report["final_bundle"]=file_identity(bundle)
    report["status"]="verified"


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("helper","fixed","host-test","cli","out"):
        p.add_argument("--"+name,type=lambda v:Path(v).resolve(),required=True)
    p.add_argument("--test-name",default="pack6_native_bench_tests::pack6_native_bench")
    p.add_argument("--repeats",type=int,default=2)
    a=p.parse_args()
    check(a.repeats>0,"repeat count must be positive")
    a.out.mkdir(mode=0o700)
    report={"schema":"tomo.fixed-profession-container-benchmark/1","platform":platform.platform(),
            "status":"in_progress","fixed_source":file_identity(a.fixed),"host_test":file_identity(a.host_test),
            "helper":file_identity(a.helper),"cli":file_identity(a.cli),"repeats":a.repeats,
            "method":"fresh Linux child wait4/GNU time per sample; ordinary OS cache, single native read witness after internally timed load"}
    try:
        run(a,report)
    except Exception as err:
        report["status"]="failed"
        report["failure"]=str(err)
        raise
    finally:
        (a.out/"measurement-summary.json").write_text(json.dumps(report,indent=2,allow_nan=False)+"\n")
    print(json.dumps({k:report[k] for k in ("status","cold_host_medians","cold_open_speedup_ratio",
           "process_peak_rss_reduction_fraction","unopened_sections_exact")}))


if __name__=="__main__":
    main()

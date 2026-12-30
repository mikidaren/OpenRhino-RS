#!/usr/bin/env python3
"""Independent actual-browser evidence audit; never runs the product or writes its worktree."""
import argparse, collections, datetime, hashlib, json, re
from pathlib import Path
from PIL import Image, ImageChops

def check(ok, message):
    if not ok: raise AssertionError(message)

def sha(v):
    return isinstance(v,str) and re.fullmatch(r"[a-f0-9]{64}",v) is not None

def identity(path):
    p=Path(path)
    with p.open("rb") as f: digest=hashlib.file_digest(f,"sha256").hexdigest()
    return {"bytes":p.stat().st_size,"sha256":digest}

def canonical_sha(value):
    return hashlib.sha256(json.dumps(value,ensure_ascii=False,separators=(",",":"),sort_keys=True).encode()).hexdigest()

def dist_identity(path):
    p=Path(path)
    check((p/"index.html").is_file(),"formal production dist index.html missing")
    rows={q.relative_to(p).as_posix(): identity(q) for q in sorted(p.rglob("*")) if q.is_file()}
    index=(p/"index.html").read_text()
    scripts=re.findall(r'<script[^>]+src="([^"]+)"',index)
    entry=[key for key in rows if any(src.split("/")[-1]==key.split("/")[-1] for src in scripts)]
    check(entry,"actual dist script reference missing")
    return {"treeSha256":canonical_sha(rows),"files":len(rows),"bytes":sum(x["bytes"] for x in rows.values()),
            "index":rows["index.html"],"entryScripts":{k:rows[k] for k in entry},
            "wasm":{k:v for k,v in rows.items() if k.endswith(".wasm")}}

def read_json(p):
    return json.loads(Path(p).read_text())

def report_row(value,id="office-volume"):
    return next(row for row in value["rows"] if row["requirementId"]==id)

def view_origin(reply, entity):
    return next(v["display"]["placement"]["origin"]["x"] for v in reply["result"]["views"] if v["entityId"]==entity)

STEP_NAMES=[
 "production-app-and-lazy-native-drawer","read-only-pinned-four-profession-manifest",
 "selective-architecture-native-open-and-real-render","native-program-report-and-highlight-actual-renderer",
 "cancel-staged-compartment-leaves-current-model-and-bundle","initialize-review-and-zero-write-native-preview",
 "native-gate-refuses-missing-approved-prerequisite-no-write","actual-conflicts-meeting-approved-subset-and-atomic-publish",
 "construction-release-issue-and-independent-native-verify","real-private-planning-stage-ui-move-issue-and-second-publication",
 "historical-release-remains-cold-verifiable-after-next-version","second-real-bundle-lineage-resolution-and-native-save-checksum",
]
PNG_NAMES={
 STEP_NAMES[2]:"01-office-native-open.png", STEP_NAMES[3]:"02-office-highlight.png",
 STEP_NAMES[7]:"03-approved-review.png", STEP_NAMES[8]:"04-frozen-release.png",
 STEP_NAMES[10]:"05-historical-release-copy.png", STEP_NAMES[11]:"06-lineage-and-saved-compartment.png"
}
PROFESSIONS={"planning","architecture","landscape","construction"}
KINDS={"ifc4","threeDmV8","stepAp242"}

def audit(evidence, binary, dist, before_dist=None):
    p=Path(evidence)
    r=read_json(p/"review.json")
    t=read_json(p/"native-transcript.json")
    check(r["status"]=="passed","actual browser report is not passed: "+str(r.get("failure")))
    check(r["schema"]=="tomo.pack11.engineering-browser/1","wrong witness schema")
    check("actual native Rust host methods" in r["scope"] and "No Tauri WebView2" in r["scope"],"scope mislabeled")
    check(r["hostBinary"]==identity(binary),"actual native binary bytes/SHA not as reported")
    check(r["nativeTranscript"]==identity(p/"native-transcript.json"),"actual native transcript SHA mismatch")
    check([s["label"] for s in r["steps"]]==STEP_NAMES and all(s["ok"] for s in r["steps"]),"not all twelve actual UI steps passed")
    details={s["label"]:s["details"] for s in r["steps"]}
    check(not r["pageErrors"],"unhandled browser page error")
    check(not r["consoleErrors"],"actual browser console errors")
    check([d["decision"] for d in r["dialogs"]]==["dismiss","accept","accept","accept"],"unexpected actual discard dialog flow")
    errors=[{"command":row["command"],"error":row["error"]} for row in t if not row["ok"]]
    check(errors==r["nativeTransportErrors"],"transport errors omitted from report")
    check(all(x["command"]=="tomoai_desktop_config" and "unsupported native engineering test command" in x["error"] for x in errors),"unexpected domain transport errors")
    check(len(errors)<=1,"repeated unrelated TOMOAI boot failure")
    fixture=r["fixture"]; base=fixture["manifest"]; bundle=base["bundleId"]; lineage=fixture["lineageManifest"]
    check(sha(fixture["manifestSha256"]) and sha(fixture["lineageManifestSha256"]),"actual fixture SHA absent")
    check(len(fixture["commits"])==9 and all(sha(v) for v in fixture["commits"].values()),"actual fixture commits absent")
    check({x["profession"] for x in base["sections"]}==PROFESSIONS and len(base["sections"])==4,"four chambers missing")
    def rows(command):return [q for q in t if q["command"]==command]
    def results(command):return [q["result"] for q in rows(command) if q["ok"]]
    check(results("get_catalog") and results("exact_blueprint_body_ports_v2"),"no actual native catalog boot")
    check(details[STEP_NAMES[1]]=={"manifest":base,"manifestSha256":fixture["manifestSha256"]},"pinned actual manifest mismatch")
    snapshots=results("__snapshot")
    check(len(snapshots)==12,"actual file SHA snapshots missing")
    for i in range(0,12,2):check(snapshots[i]==snapshots[i+1],f"zero-write pair {i//2+1} changed")
    check(all(s["bundleId"]==bundle and s["bundleSha256"]==snapshots[0]["bundleSha256"] and s["bundleBytes"]==snapshots[0]["bundleBytes"] for s in snapshots),"original physical bundle bytes changed")
    first_commits=snapshots[0]["commits"]
    check(len(first_commits)==36 and all(s["commits"]==first_commits for s in snapshots[:10]),"initial immutable commit file inventory changed before new issuance")
    check(len(snapshots[10]["commits"])==40 and all(snapshots[10]["commits"].get(k)==v for k,v in first_commits.items()),"old packets altered by new native commit")
    check(len(snapshots[4]["reviewFiles"])==6 and len(snapshots[10]["reviewFiles"])>6,"actual review store histories absent")
    opens=results("project_library_profession_open_v1")
    check(len(opens)==3 and [x["profession"] for x in opens]==["architecture","planning","architecture"],"wrong native compartment openings")
    opened=details[STEP_NAMES[2]]
    check(opened["stage"]==opens[0] and opened["read"]["result"]["views"][0]["entityId"]=="office","actual office stage mismatch")
    highlight=details[STEP_NAMES[3]]
    office=report_row(highlight["nativeReport"])
    check(office["status"]=="pass" and office["measured"]=={"lower":120,"upper":120},"native office measurement wrong")
    check(highlight["nativeReport"] in results("project_library_program_report_v1"),"native program report not in actual transcript")
    before=highlight["rendererBefore"]["residents"]; after=highlight["rendererAfter"]["residents"]
    check(len(before)==len(after)==1 and before[0]["meshId"]==after[0]["meshId"] and before[0]["geometryId"]==after[0]["geometryId"] and before[0]["triangles"]==after[0]["triangles"]==12,"highlight fabricated resident geometry")
    check((after[0]["surfaceDrawn"] and after[0]["surfaceColor"]==0xffd43b) or (after[0]["wireDrawn"] and after[0]["wireColor"]==0xffd43b),"actual native renderer yellow highlight not drawn")
    kernel=[(json.loads(q["args"]["request"]),json.loads(q["result"])) for q in rows("kernel_session_command_v2") if q["ok"]]
    canceled=details[STEP_NAMES[4]]
    bad=[(q,a) for q,a in kernel if not a["ok"]]
    check(len(bad)==1 and bad[0][0]["op"]=="read" and bad[0][0]["documentId"]==canceled["canceledDocumentId"],"unexpected native kernel refusal")
    check(any(q["op"]=="close" and q["documentId"]==canceled["canceledDocumentId"] and a["ok"] for q,a in kernel),"canceled real disposable stage not retired")
    check(canceled["priorDocumentId"]==opened["stage"]["documentId"] and canceled["canceledReadRejected"],"preserved prior real model not evidenced")
    initial=details[STEP_NAMES[5]]["publication"]
    check(results("project_library_review_initialize_v1")==[initial],"initial publication not actual native result")
    missing=details[STEP_NAMES[5]]["workingPreview"]
    check(not missing["preview"]["ready"] and any(c["kind"]=="missingDependency" for c in missing["preview"]["conflicts"]),"missing actual dependency was ignored")
    merges=results("project_library_review_merge_v1")
    check(len(merges)==3 and [m["gate"]["ready"] for m in merges]==[False,True,True],"native gate outcomes incorrect")
    refused,first,second=merges
    check(refused["publication"] is None and any(b["kind"]=="missingApprovedPrerequisite" for b in refused["gate"]["blockers"]),"actual missing approved dependency not atomically refused")
    check(details[STEP_NAMES[6]]["merge"]==refused and details[STEP_NAMES[7]]["merge"]==first and details[STEP_NAMES[9]]["merge"]==second,"published UI receipt not mapped to native merge")
    good={fixture["commits"][k] for k in ("p-safe","a-safe","l-safe","c-safe")}
    check(set(first["gate"]["approvedCommits"])==good and len(first["gate"]["excludedCommits"])==5,"wrong meeting selected approved subset")
    base_version=initial["versionSha256"]; v1=first["publication"];v2=second["publication"]
    check(v1["version"]["parentVersionSha256"]==base_version and v2["version"]["parentVersionSha256"]==v1["versionSha256"],"actual publication history chain broken")
    check(v1["headSha256"]!=v2["headSha256"],"second native publication did not advance HEAD")
    previews=results("project_library_review_preview_v1")
    check(len(previews)==6 and sum(p["preview"]["ready"] for p in previews)==4,"unexpected actual original/subset preview readiness")
    original=next(p for p in previews if len(p["preview"]["dependencyDag"])==9)
    selected=next(p for p in previews if len(p["preview"]["dependencyDag"])==4)
    check(not original["preview"]["ready"] and selected["preview"]["ready"],"actual conflict re-preview missing")
    check(any(c["kind"]=="spatialCollision" for c in original["preview"]["conflicts"]) and any(c["kind"]=="ambiguousReference" for c in original["preview"]["conflicts"]),"actual native conflict evidence missing")
    minutes=details[STEP_NAMES[7]]["minutes"]
    check(minutes["previewSha256"]==original["previewSha256"],"meeting not bound to actual original preview")
    conflicts=[v for v in minutes["decisions"] if v["subject"]["kind"]=="conflict"]
    check(len(conflicts)==len(original["preview"]["conflicts"]) and all(v["correction"]["repreviewSha256"]==selected["previewSha256"] and set(v["correction"]["excludedCommits"])==set(first["gate"]["excludedCommits"]) for v in conflicts),"conflict correction not actual selected re-preview")
    committed=[(q,a) for q,a in kernel if q["op"]=="execute" and q.get("command",{}).get("type")=="transform_batch"]
    check(len(committed)==1 and committed[0][1]["revision"]==committed[0][0]["expectedRevision"]+1,"actual browser planning Move did not commit one native transaction")
    moved=details[STEP_NAMES[9]]
    check(view_origin(moved["readAfterMove"],"planning")==-18,"actual native planning Move not -18m")
    check(moved["issued"] in results("project_library_discipline_commit_v1") and moved["issued"]["commit"]["profession"]=="planning","actual private commit issue missing")
    releases=results("project_library_review_issue_release_v1"); verifies=results("project_library_review_verify_release_v1")
    check(len(releases)==2 and len(verifies)==3 and verifies==[releases[0],releases[1],releases[0]],"actual immutable release verify mismatch")
    for i,receipt in enumerate(releases):
        release=receipt["release"]
        check(sha(receipt["releaseSha256"]) and release["number"]==f"BROWSER-R{i+1}" and release["versionSha256"]==[v1,v2][i]["versionSha256"],"release not actual frozen published version")
        check(len(release["minutesChain"])==i+1 and len(release["assets"])==12 and {(a["profession"],a["kind"]) for a in release["assets"]}=={(p,k) for p in PROFESSIONS for k in KINDS},"actual 4x3 exchange assets/meeting chain incomplete")
        check(all(a["byteLength"]>0 and sha(a["archiveSha256"]) and sha(a["verificationSha256"]) for a in release["assets"]),"frozen actual asset hashes missing")
    historical=details[STEP_NAMES[10]]
    check(historical["historicCheckout"] in results("project_library_review_checkout_release_v1") and historical["historicCheckout"]["receipt"]==releases[0],"actual R1 historical checkout mismatch")
    check(view_origin(historical["nativeRead"],"planning")==-19 and historical["currentHead"]==v2["headSha256"],"historical R1 not exact old native geometry under R2 HEAD")
    ls=details[STEP_NAMES[11]]
    check(ls["before"]==lineage and ls["resolved"] in results("project_library_lineage_resolve_v1") and ls["saved"] in results("project_library_profession_save_v1"),"actual lineage/save native receipts not in transcript")
    check({(c["geometry"]["volumeM3"],c["volumeFraction"]) for c in ls["ambiguity"]["candidates"]}=={(48,0.4),(72,0.6)},"actual 48/72 split measure mismatch")
    check(not ls["resolved"]["report"]["ambiguities"] and report_row(ls["resolved"]["program"])["status"]=="pass" and report_row(ls["resolved"]["program"])["measured"]=={"lower":120,"upper":120},"resolved actual program not re-evaluated")
    m0=ls["before"];m1=ls["resolved"]["professionManifest"];m2=ls["saved"]
    check(m1["generation"]==m0["generation"]+1 and m2["generation"]==m1["generation"]+1 and ls["reread"]["manifest"]==m2,"actual selected chamber generation/save cold pin mismatch")
    for profession in PROFESSIONS-{"architecture"}:
        values=[next(x for x in m["sections"] if x["profession"]==profession) for m in (m0,m1,m2)]
        check(values[0]==values[1]==values[2],"unselected native compartment changed")
    check(next(x["sha256"] for x in m0["sections"] if x["profession"]=="architecture")!=next(x["sha256"] for x in m1["sections"] if x["profession"]=="architecture"),"actual selected architecture lineage archive unchanged")
    screenshots={}
    for step,name in PNG_NAMES.items():
        check(details[step]["png"]==identity(p/name),"actual screenshot digest mismatch: "+name)
        with Image.open(p/name) as im:
            im.load()
            check(im.format=="PNG" and im.size==(1600,1000),"actual screenshot not expected Chromium viewport image")
            screenshots[name]={**identity(p/name),"width":im.width,"height":im.height}
    with Image.open(p/"01-office-native-open.png") as a,Image.open(p/"02-office-highlight.png") as b:
        check(ImageChops.difference(a.convert("RGB"),b.convert("RGB")).getbbox() is not None,"actual screenshots identical despite highlighted renderer")
        # Crop actual perspective viewport away from menus, panel and status
        # icons. The renderer's yellow selection must appear in actual pixels.
        def yellow_count(image):
            color=image.convert("RGB").crop((80,160,1100,900))
            return sum(r>120 and g>100 and r>=g*.80 and b<100 and r-b>55 for r,g,b in color.getdata())
        yellow_before,yellow_after=yellow_count(a),yellow_count(b)
        check(yellow_after-yellow_before>1000,"actual viewport screenshot lacks visible yellow model highlight")
    production=dist_identity(dist)
    if before_dist is not None:check(production==before_dist,"production dist changed during formal browser run")
    return {"schema":"tomo.pack11.independent-browser-audit/1","status":"passed",
      "scope":r["scope"],"hostBinary":identity(binary),"productionDist":production,
      "distComparedBeforeAndAfter":before_dist is not None,"review":identity(p/"review.json"),
      "nativeTranscript":identity(p/"native-transcript.json"),"startedUtc":r["startedUtc"],"finishedUtc":r["finishedUtc"],
      "steps":len(STEP_NAMES),"stepWallSeconds":sum(s["wallSeconds"] for s in r["steps"]),"nativeCalls":len(t),
      "nativeCallCounts":dict(collections.Counter(q["command"] for q in t)),
      "actualSnapshots":len(snapshots),"zeroWritePairs":len(snapshots)//2,"originalBundleSha256":snapshots[0]["bundleSha256"],
      "immutablePacketFilesBefore":len(first_commits),"immutablePacketFilesAfter":len(snapshots[10]["commits"]),
      "reviewStoreFilesBefore":len(snapshots[4]["reviewFiles"]),"reviewStoreFilesAfter":len(snapshots[10]["reviewFiles"]),
      "actualProgramVolumeM3":office["measured"],"actualHighlight":{"before":before[0],"after":after[0],"viewportYellowPixelsBefore":yellow_before,"viewportYellowPixelsAfter":yellow_after},
      "initialVersionSha256":base_version,"publishedVersions":[v1["versionSha256"],v2["versionSha256"]],
      "finalHeadSha256":v2["headSha256"],"actualPreviewConflicts":len(original["preview"]["conflicts"]),
      "releaseReceipts":[{"number":f"BROWSER-R{i+1}","sha256":rr["releaseSha256"],"assetCount":len(rr["release"]["assets"]),
        "assetBytes":sum(a["byteLength"] for a in rr["release"]["assets"]),"meetingCount":len(rr["release"]["minutesChain"])} for i,rr in enumerate(releases)],
      "privateMovePlanningX":-18,"historicalR1PlanningX":-19,"lineageSplitVolumeM3":[48,72],"lineageShares":[.4,.6],
      "lineageGenerations":[m0["generation"],m1["generation"],m2["generation"]],
      "actualDialogCount":len(r["dialogs"]),"pageErrors":r["pageErrors"],"consoleErrors":r["consoleErrors"],
      "scopedUnrelatedTransportErrors":errors,"screenshots":screenshots}

def main():
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument("--evidence",type=Path);a.add_argument("--binary",type=Path)
    a.add_argument("--dist",required=True,type=Path);a.add_argument("--out",required=True,type=Path)
    a.add_argument("--dist-only",action="store_true");a.add_argument("--before-dist",type=Path)
    args=a.parse_args()
    if args.dist_only: data=dist_identity(args.dist)
    else:
        check(args.evidence and args.binary,"actual evidence and binary required")
        data=audit(args.evidence,args.binary,args.dist,read_json(args.before_dist) if args.before_dist else None)
    args.out.write_text(json.dumps(data,indent=2,allow_nan=False)+"\n")
    print(json.dumps({"status":data.get("status","dist captured"),"sha256":identity(args.out)["sha256"],
                      "steps":data.get("steps"),"nativeCalls":data.get("nativeCalls"),"dist":data.get("productionDist",data).get("treeSha256")}))
if __name__=="__main__":main()

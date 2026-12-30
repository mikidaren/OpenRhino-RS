import {describe,expect,it,vi} from "vitest";
import type {invoke} from "@tauri-apps/api/core";
import type {EngineeringScope,Manifest} from "./stageBridge";
import {
  PROFESSIONS,decodeAnchorInput,decodeBrief,decodeManifest,highlightNativeRoots,intervalText,
  manifestKey,requestBaseline,requestInspection,requestProgramBriefSet,requestProgramReport,targetText,
  type ProgramBrief,type ProgramReport,
} from "./programProfession";

// These are typed receipt fixtures for the UI port, not synthesized product
// dataset or proof of native geometry. The Pack5/6 native tests own that.
const uuid=(n:number)=>"00000000-0000-4000-8000-"+n.toString().padStart(12,"0");
const nativeScope=(revision=5):EngineeringScope=>({documentId:uuid(100),revision,ready:true});
const digest=(s:string)=>s.repeat(64);
const brief:ProgramBrief={schema:"tomo.program-brief/1",id:"brief",title:"Test",requirements:[
  {id:"R1",label:"Floor area",metric:"floorAreaM2",target:{min:100,max:110,tolerance:2},bindings:[{native:{kind:"object",id:"actual-root-a"}}]},
]};
const report=(revision=5):ProgramReport=>({schema:"tomo.program-report/1",briefId:"brief",revision,
  rows:[{requirementId:"R1",label:"Floor area",metric:"floorAreaM2",target:{min:100,max:110,tolerance:2},
    measured:{lower:98.9,upper:99.1},difference:{lower:-1.1,upper:-0.9},status:"pass",issues:[],
    rootIds:["actual-root-a"],sourceRefs:[]}],unlandedRequirements:[],unassignedNativeRoots:["actual-root-unassigned"],unassignedSpatial:[],unassignedSpaces:[]});
const manifest=():Manifest=>({schema:"tomo.profession-project/1",bundleId:uuid(1),generation:3,
  sections:PROFESSIONS.map((profession,i)=>({profession,projectId:uuid(i+2),byteLength:1200+i,sha256:digest(String(i+1))})),
  anchors:[{id:"anchor-1",sourceProfession:"architecture",sourceProjectId:uuid(3),sourceNativeId:"wall-root",
    targetProfession:"construction",targetProjectId:uuid(5),targetNativeId:"opening-root"}]});
const inspection=(m:Manifest)=>({manifest:m,sections:m.sections.map(s=>({...s,revision:2,historyDepths:[1,0],
  bodyCount:10,vertexCount:80,edgeCount:120,faceCount:60,shellCount:10,objectCount:10,instanceCount:0,definitionCount:0})),
  anchorEndpoints:[{id:"anchor-1",source:"verified",target:"verified"}]});
const asInvoke=(fn:unknown)=>fn as typeof invoke;

describe("native program and profession ports",()=>{
  it("reads exact current native report without manufacturing target/difference",async()=>{
    const scope=nativeScope(), raw=report();
    const call=vi.fn(async()=>raw);
    const out=await requestProgramReport(()=>scope,asInvoke(call));
    expect(call).toHaveBeenCalledTimes(1); expect(call).toHaveBeenCalledWith("project_library_program_report_v1",{documentId:scope.documentId,expectedRevision:5});
    expect(out.value.rows[0]).toEqual(raw.rows[0]);
    expect(out.value.rows[0].status).toBe("pass");
    expect(out.value.unassignedNativeRoots).toEqual(["actual-root-unassigned"]);
    expect(intervalText(out.value.rows[0].measured,"floorAreaM2")).toContain("m²");
    expect(targetText(raw.rows[0].target,"floorAreaM2")).toContain("±2");
  });
  it("refreshes a different live revision from the native receipt",async()=>{
    let scope=nativeScope(5);
    const call=vi.fn(async(_command:string,args:{expectedRevision:number})=>report(args.expectedRevision));
    const first=await requestProgramReport(()=>scope,asInvoke(call));
    scope=nativeScope(6);
    const next=await requestProgramReport(()=>scope,asInvoke(call));
    expect(first.pin.revision).toBe(5);expect(next.pin.revision).toBe(6);
    expect(call.mock.calls[1][1].expectedRevision).toBe(6);
  });
  it("rejects late report after actual document scope changes",async()=>{
    let scope=nativeScope();
    let complete:(value:ProgramReport)=>void=()=>{};
    const call=vi.fn(()=>new Promise<ProgramReport>(resolve=>{complete=resolve;}));
    const result=requestProgramReport(()=>scope,asInvoke(call));
    scope={...scope,documentId:uuid(777)};
    complete(report());
    await expect(result).rejects.toThrow("scope changed");
  });
  it("sends actual prior brief SHA and accepts only matching receipt",async()=>{
    const scope=nativeScope();
    const call=vi.fn(async()=>({brief,briefSha256:digest("b"),revision:scope.revision,professionManifest:manifest()}));
    const receipt=await requestProgramBriefSet(()=>scope,asInvoke(call),scope,brief,digest("a"));
    expect(call).toHaveBeenCalledTimes(1); expect(call).toHaveBeenCalledWith("project_library_program_brief_set_v1",{
      documentId:scope.documentId,expectedRevision:5,expectedBriefSha256:digest("a"),brief});
    expect(receipt.briefSha256).toBe(digest("b"));
    expect(receipt.professionManifest?.generation).toBe(3);
  });
  it("attaches first brief using null compare-and-swap digest",async()=>{
    const scope=nativeScope();
    const call=vi.fn(async()=>({brief,briefSha256:digest("c"),revision:5}));
    await requestProgramBriefSet(()=>scope,asInvoke(call),scope,decodeBrief(brief));
    expect(call.mock.calls).toContainEqual(["project_library_program_brief_set_v1",{
      documentId:scope.documentId,expectedRevision:5,expectedBriefSha256:null,brief}]);
  });
  it("never sends metadata write for a stale or busy native scope",async()=>{
    const expected=nativeScope(5),call=vi.fn();
    await expect(requestProgramBriefSet(()=>nativeScope(6),asInvoke(call),expected,brief)).rejects.toThrow("scope changed");
    await expect(requestProgramBriefSet(()=>({...expected,ready:false}),asInvoke(call),expected,brief)).rejects.toThrow("scope changed");
    expect(call).not.toHaveBeenCalled();
  });
  it("reads four SHA locked compartment rows by manifest-only command",async()=>{
    const m=manifest(),call=vi.fn(async()=>({manifest:m,manifestSha256:digest("a")}));
    const baseline=await requestBaseline(m.bundleId,asInvoke(call));
    expect(call).toHaveBeenCalledTimes(1); expect(call).toHaveBeenCalledWith("project_library_discipline_baseline_v1",{bundleId:m.bundleId});
    expect(baseline.manifest.sections).toEqual(m.sections);
    expect(baseline.manifestSha256).toBe(digest("a"));
  });
  it("accepts explicit read-only full inspection tied to identical four SHA rows and anchors",async()=>{
    const m=manifest(),actual=inspection(m),call=vi.fn(async()=>actual);
    const result=await requestInspection(m,asInvoke(call));
    expect(call).toHaveBeenCalledTimes(1); expect(call).toHaveBeenCalledWith("project_library_profession_inspect_v1",{bundleId:m.bundleId});
    expect(result.sections).toEqual(actual.sections);
    expect(result.anchorEndpoints[0].source).toBe("verified");
  });
  it("rejects stale generation and forged inspection anchor inventory",async()=>{
    const m=manifest(),other={...m,generation:4};
    await expect(requestInspection(m,asInvoke(vi.fn(async()=>inspection(other))))).rejects.toThrow("changed");
    const invalid={...inspection(m),anchorEndpoints:[{id:"not-an-anchor",source:"verified",target:"verified"}]};
    await expect(requestInspection(m,asInvoke(vi.fn(async()=>invalid)))).rejects.toThrow("anchor receipt");
  });
  it("compares manifest content independently of JSON object key spelling",()=>{
    const m=manifest();
    const order={bundleId:m.bundleId,anchors:m.anchors,sections:m.sections,generation:m.generation,schema:m.schema};
    expect(manifestKey(decodeManifest(order))).toBe(manifestKey(m));
    expect(manifestKey({...m,generation:4})).not.toBe(manifestKey(m));
  });
  it("uses only native root IDs for supported highlighting and respects refusal",async()=>{
    const scope=nativeScope(),actual=report(),highlight=vi.fn(async()=>true);
    expect(await highlightNativeRoots(()=>scope,scope,actual.rows[0].rootIds,highlight)).toBe(true);
    expect(highlight).toHaveBeenCalledTimes(1); expect(highlight).toHaveBeenCalledWith(scope,["actual-root-a"]);
    expect(await highlightNativeRoots(()=>scope,scope,[],highlight)).toBe(false);
    const unavailable=vi.fn(async()=>false);
    expect(await highlightNativeRoots(()=>scope,scope,actual.rows[0].rootIds,unavailable)).toBe(false);
  });
  it("does not call renderer for stale result and never accepts partial root lookup",async()=>{
    const scope=nativeScope(5),highlight=vi.fn(async()=>true);
    await expect(highlightNativeRoots(()=>nativeScope(6),scope,["actual-root-a"],highlight)).rejects.toThrow("scope changed");
    expect(highlight).not.toHaveBeenCalled();
  });
  it("accepts explicit anchors only against matching four app-owned project IDs",()=>{
    const m=manifest();
    const ids=Object.fromEntries(m.sections.map(s=>[s.profession,s.projectId])) as Record<typeof PROFESSIONS[number],string>;
    expect(decodeAnchorInput(JSON.stringify(m.anchors),ids)).toEqual(m.anchors);
    expect(decodeAnchorInput("[]",ids)).toEqual([]);
    expect(()=>decodeAnchorInput(JSON.stringify([...(m.anchors as object[]),{id:"bad",sourceProfession:"planning",
      sourceProjectId:uuid(999),targetProfession:"construction",targetProjectId:uuid(5),targetNativeId:"actual"}]),ids)).toThrow();
  });
});

import {expect,it,vi} from "vitest";
import type {MixedCadPayload,MixedCadWorkerCommand,MixedCadWorkerReply,MixedCadWorkerRequest} from "./mixedCadWorkerProtocol";
import fixture from "./fixtures/calibration-line-arc-text.dxf?raw";

const closed=(x:number,y:number,u:number,v:number)=>
  [0,"LINE",8,"PROFILE",10,x,20,y,30,750,11,u,21,v,31,750];
const entities=[...closed(8000,3500,14000,3500),...closed(14000,3500,14000,7500),
  ...closed(14000,7500,8000,7500),...closed(8000,7500,8000,3500)];
const drawing=fixture.replace("0\nENDTAB","0\nLAYER\n2\nPROFILE\n70\n0\n62\n1\n6\nCONTINUOUS\n0\nENDTAB")
  .replace("0\nTABLE\n2\nLAYER\n70\n3","0\nTABLE\n2\nLAYER\n70\n4")
  .replace("0\nENDSEC\n0\nEOF",[...entities,0,"ENDSEC",0,"EOF"].join("\n"));

it("real Worker handler reads a strict calibrated closed ring without consuming or mutating adoption",async()=>{
  const stub:{
    onmessage?: (event:{data:MixedCadWorkerRequest})=>Promise<void>;
    postMessage:(reply:MixedCadWorkerReply)=>void;
  }={postMessage:vi.fn()};
  const replies:MixedCadWorkerReply[]=[];
  stub.postMessage=reply=>replies.push(structuredClone(reply));
  vi.stubGlobal("self",stub);
  try {
    await import("./mixedCadCalibration.worker");
    let requestId=0;
    function send<K extends MixedCadWorkerCommand>(op:K,payload:MixedCadPayload<K>,draftRevision=0){
      const env={op,payload,documentLease:"strict-mixed-worker-fixture",sourceRevision:23,requestId:++requestId,draftRevision};
      return stub.onmessage!({data:env as MixedCadWorkerRequest}).then(()=>replies[replies.length-1]!);
    }
    const prepared=await send("prepare",{buffer:new TextEncoder().encode(drawing).buffer});
    if(prepared.op!=="prepare"||!prepared.ok||!prepared.value.eligibility.eligible) throw Error(JSON.stringify(prepared));
    const layers=prepared.value.eligibility.summary.layers.map(layer=>layer.key);
    expect(await send("contours",{reviewReceipt:"not-reviewed"})).toMatchObject({ok:false,reason:"CAD_MIXED_STALE"});
    const view={page:0,width:640,height:340};
    expect(await send("preview",{view})).toMatchObject({ok:true});
    const start=await send("pick",{view,slot:0,end:0}),end=await send("pick",{view,slot:0,end:1});
    if(start.op!=="pick"||!start.ok||!start.value.ok||end.op!=="pick"||!end.ok||!end.value.ok)
      throw Error(JSON.stringify([start,end]));
    const input={witnesses:[start.value.witness,end.value.witness] as const,layerKeys:layers,
      known:{confirmedByUser:true as const,basis:"drawing-dimension" as const,unit:"m" as const,value:6,
        reference:"synthetic stage reference omitted from evidence"}};
    const reviewed=await send("review",{input});
    if(reviewed.op!=="review"||!reviewed.ok) throw Error(JSON.stringify(reviewed));
    const reviewReceipt=reviewed.value.receipt;
    expect(await send("contours",{reviewReceipt:"fabricated"})).toMatchObject({ok:false,reason:"CAD_MIXED_STALE"});
    const read=await send("contours",{reviewReceipt});
    if(read.op!=="contours"||!read.ok) throw Error(JSON.stringify(read));
    expect(read.value.reviewReceipt).toEqual(reviewReceipt);
    const report=read.value.evidence;
    if(report.status!=="complete") throw Error(report.reason);
    const scope=report.scopes.find(s=>s.layer==="PROFILE");
    if(scope?.status!=="eligible") throw Error(JSON.stringify(scope));
    expect(scope.candidates[0]?.netAreaSquareMetres).toBeCloseTo(24,10);
    expect(scope.candidates[0]?.outer.edges.map(e=>e.source.record)).toEqual([4,5,6,7]);
    expect(report).toMatchObject({authority:"none",text:{recordCount:1,contentIncluded:false}});
    expect(JSON.stringify(report)).not.toMatch(/阶段|门|reference|positions|sceneCurves|command/);

    const readAgain=await send("contours",{reviewReceipt});
    if(readAgain.op!=="contours"||!readAgain.ok) throw Error(JSON.stringify(readAgain));
    expect(readAgain.value.evidence).toEqual(report);
    const adopted=await send("adopt",{receipt:reviewReceipt});
    if(adopted.op!=="adopt"||!adopted.ok) throw Error(JSON.stringify(adopted));
    expect(adopted.value.stats).toMatchObject({curves:6,annotations:1,meshes:0,scaleApplied:.001});
    expect(Object.keys(adopted.value).sort()).toEqual(["annotations","curves","layers","meshes","originOffset",
      "stats","warnings"].sort()); // no contour/candidate/cache in the existing import payload
    expect(await send("adopt",{receipt:reviewReceipt})).toMatchObject({ok:false,reason:"CAD_MIXED_STALE"});
    expect(await send("contours",{reviewReceipt})).toMatchObject({ok:false,reason:"CAD_MIXED_STALE"});

    const fresh=await send("review",{input});
    if(fresh.op!=="review"||!fresh.ok) throw Error(JSON.stringify(fresh));
    expect(await send("invalidate",{},1)).toMatchObject({ok:true});
    expect(await send("contours",{reviewReceipt:fresh.value.receipt},1)).toMatchObject({ok:false,reason:"CAD_MIXED_STALE"});
  } finally {vi.unstubAllGlobals();}
});

import {describe,it,expect} from "vitest";
import type {CurveData} from "../types/blueprint";
import {type PackedSnapLease} from "./packedEndMidSnap";
import {buildSnapCandidates} from "./osnap";
import {buildMixedCadIndex,issueMixedCadJob,mixedCadJobBuffers,mixedCadReplyBuffers,type MixedCadCanonicalInput} from "./packedCadMixedTransfer";

const line=(id:string,x:number,y:number,z=0):CurveData=>({
  id,kind:"Line",closed:false,points:[{x,y,z},{x:x+.4,y,z}],
});
const arc:CurveData={id:"a",kind:"Arc",closed:false,points:Array.from({length:33},(_,i)=>{
  const angle=i*Math.PI/64;
  return {x:2*Math.cos(angle),y:2*Math.sin(angle),z:2};
})};
const populate=()=>[...Array.from({length:512},(_,i)=>line("L"+i,4+i*.75,-3)),
  arc,line("duplicate visible end",2,0,2),line("duplicate location",4,-3)];
const snapshot=():PackedSnapLease=>({session:{},geometryRevision:2,visibility:{},visibilityRevision:3});
const scene=(hiddenIds:ReadonlySet<string>=new Set()):MixedCadCanonicalInput=>({
  curves:populate(),hiddenIds,source:{format:"editable-dxf",counts:{LINE:514,ARC:1,TEXT:1},
    meshCount:0,lockedCount:0,retainedCount:0,annotationKinds:["text"]},
});

describe("private canonical mixed LINE/ARC typed transfer",()=>{
  it("keeps every canonical candidate, 32 arc segment Mids, source identity and first exact dedupe leader",()=>{
    const lease=snapshot(),input=scene(),issue=issueMixedCadJob(1,lease,input,()=>lease)!;
    const copy=structuredClone(issue.job,{transfer:mixedCadJobBuffers(issue.job)});
    expect(issue.job.xyz.byteLength).toBe(0);
    const raw=buildMixedCadIndex(copy),reply=structuredClone(raw,{transfer:mixedCadReplyBuffers(raw)});
    expect(reply.status).toBe("ready");
    if(reply.status!=="ready")throw Error("expected packet");
    expect(issue.adoption(reply,()=>false)).toBe("validate-packed");
    expect(issue.observes(reply)).toBe(true);
    const old=buildSnapCandidates([],input.curves.slice(),new Set());
    const tags=["End","Point","Mid","Cen","Quad"];
    const arcMids=[];
    for(let i=0;i<old.length;i++){
      expect(reply.packet.tags[i]).toBe(tags.indexOf(old[i].kind));
      expect(Array.from(reply.packet.xyz.slice(i*3,i*3+3))).toEqual(old[i].point);
      const origin=issue.readSource(i,reply);
      if(origin?.sourceId==="a"&&origin.kind==="Mid")arcMids.push(origin.sampleOrdinal);
      if(old[i].kind==="End"&&old[i].point[0]===2&&old[i].point[1]===0)
        expect(origin).toMatchObject({sourceId:"a",curveKind:"Arc",endpoint:"start"});
      if(old[i].kind==="Mid"&&old[i].point[0]===4.2&&old[i].point[1]===-3)
        expect(origin).toMatchObject({sourceId:"L0",curveKind:"Line",sampleOrdinal:0});
    }
    expect(arcMids).toEqual(Array.from({length:32},(_,i)=>i));
    expect(old.some(row=>row.point.join(",")==="1,1,2")).toBe(false);
  });
  it("never lets an old document, visibility, or repeated app request counter authorize",()=>{
    let live=snapshot();
    const issuer=issueMixedCadJob(4,live,scene(),()=>live)!;
    const reply=buildMixedCadIndex(issuer.job);
    expect(issuer.adoption(reply,()=>false)).toBe("validate-packed");
    live={...live,visibility:{},visibilityRevision:4};
    expect(issuer.adoption(reply,()=>true)).toBe("stale");
    expect(issuer.readSource(0,reply)).toBeNull();
    expect(issuer.observes(reply)).toBe(false);
    const reissued=issueMixedCadJob(4,live,scene(new Set(["a"])),()=>live)!;
    const noArc=buildMixedCadIndex(reissued.job);
    expect(noArc.status).toBe("ready");
    expect(reissued.adoption(noArc,()=>true)).toBe("validate-packed");
    if(noArc.status!=="ready")throw Error("expected packet");
    const sources=Array.from(noArc.packet.tags.keys()).map(k=>reissued.readSource(k,noArc));
    expect(sources.some(s=>s?.sourceId==="a")).toBe(false);
    expect(sources.some(s=>s?.sourceId==="duplicate visible end")).toBe(true);
    live={...snapshot(),geometryRevision:2,visibilityRevision:3};
    const reopened=issueMixedCadJob(4,live,scene(),()=>live)!;
    // New document can reuse both numeric counters and request ID.
    expect(reopened.adoption(reply,()=>true)).toBe("stale");
    expect(reopened.readSource(0,reply)).toBeNull();
  });
  it("fails closed for unsupported raw inventory, partial conversion, locks, malformed geometry or wire",()=>{
    const lease=snapshot(),input=scene();
    for(const source of [
      {...input.source,counts:{...input.source.counts,XLINE:1}},
      {...input.source,counts:{...input.source.counts,ATTDEF:1}},
      {...input.source,counts:{...input.source.counts,INSERT:1}},
      {...input.source,counts:{...input.source.counts,ARC:2}},
      {...input.source,annotationKinds:["leader"]},
      {...input.source,lockedCount:1},{...input.source,meshCount:1},{...input.source,retainedCount:1},
    ])expect(issueMixedCadJob(1,lease,{...input,source},()=>lease)).toBeNull();
    const issue=issueMixedCadJob(9,lease,input,()=>lease)!;
    issue.job.curveKinds[0]=8;
    const malformed=buildMixedCadIndex(issue.job);
    expect(malformed.status).toBe("unsupported");
    expect(issue.observes(malformed)).toBe(false);
    expect(issue.observes({...malformed,status:"ready"} as typeof malformed)).toBe(false);
    expect(issue.adoption(malformed,()=>false)).toBe("waiting");
    expect(issue.adoption(malformed,state=>state===lease)).toBe("exact-legacy");
    const recovery=issueMixedCadJob(9,lease,input,()=>lease)!;
    const reply=buildMixedCadIndex(recovery.job);
    if(reply.status!=="ready")throw Error("expected packet");
    const tag=reply.packet.tags.findIndex(t=>t===0);
    reply.origins[2*tag]=999_999;
    expect(recovery.readSource(tag,reply)).toBeNull();
    const curves=input.curves.slice();
    curves[0]={...curves[0],points:[{x:NaN,y:0,z:0},curves[0].points[1]]};
    expect(issueMixedCadJob(1,lease,{...input,curves},()=>lease)).toBeNull();
  });
  it("keeps labels and selection/UI state outside geometry wire; preserves order and signed coordinates",()=>{
    const lease=snapshot(),one=scene();
    const left=issueMixedCadJob(1,lease,one,()=>lease)!;
    const withoutLabels={...one,source:{...one.source,annotationKinds:[],counts:{LINE:514,ARC:1,TEXT:0}}};
    const right=issueMixedCadJob(2,lease,withoutLabels,()=>lease)!;
    expect(right.job.xyz).toEqual(left.job.xyz);
    expect(right.job.curveKinds).toEqual(left.job.curveKinds);
    expect(right.job.sourceOrdinals).toEqual(left.job.sourceOrdinals);
    expect(Reflect.ownKeys(left.job)).not.toContain("annotations");
    expect(Reflect.ownKeys(left.job)).not.toContain("selection");
  });
});

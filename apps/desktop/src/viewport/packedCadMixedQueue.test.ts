import {describe,it,expect} from "vitest";
import type {CurveData} from "../types/blueprint";
import type {PackedSnapLease} from "./packedEndMidSnap";
import {buildMixedCadIndex,issueMixedCadJob,MixedCadPackQueue,mixedCadJobBuffers,type MixedCadCanonicalInput,
  type MixedCadPackTask} from "./packedCadMixedTransfer";

const meta=(curves:CurveData[],hiddenIds:ReadonlySet<string>=new Set()):MixedCadCanonicalInput=>({
  curves,hiddenIds,source:{format:"editable-dxf",counts:{LINE:curves.length-1,ARC:1,TEXT:2808},meshCount:0,
    retainedCount:0,lockedCount:0,annotationKinds:Array<string>(2808).fill("text")},
});
const fixture=()=>meta([
  ...Array.from({length:520},(_,i):CurveData=>({id:"L"+i,kind:"Line",closed:false,
    points:[{x:i,y:0,z:0},{x:i+.4,y:0,z:0}]})),
  {id:"long-arc",kind:"Arc",closed:false,points:Array.from({length:4097},(_,i)=>{
    const a=.5*i*Math.PI/4096;return {x:2*Math.cos(a),y:2*Math.sin(a),z:2};
  })},
]);
const snap=():PackedSnapLease=>({session:{},geometryRevision:1,visibility:{},visibilityRevision:1});
const pump=(task:MixedCadPackTask,budget=128)=>{
  let result=task.step(budget);
  for(let i=0;i<500&&result.phase!=="awaiting-transfer";i++)result=task.step(budget);
  expect(result.phase).toBe("awaiting-transfer");return result;
};

describe("cooperative mixed geometry packing",()=>{
  it("bounds work per turn, slices a single large arc, and emits the exact legacy packet with no TEXT geometry",()=>{
    const live=snap(),input=fixture();
    const q=new MixedCadPackQueue(()=>live,()=>0);
    const task=q.schedule(1,live,input)!;
    let previous=task.step(64),inArc=0,turns=0;
    for(let i=0;i<300&&previous.phase!=="awaiting-transfer";i++){
      const current=task.step(64);
      expect(current.operations).toBeLessThanOrEqual(64);
      expect(current.examinedAnnotations-previous.examinedAnnotations).toBeLessThanOrEqual(64);
      expect(current.examinedCurves-previous.examinedCurves).toBeLessThanOrEqual(64);
      expect(current.copiedSamples-previous.copiedSamples).toBeLessThanOrEqual(64);
      if(current.copiedSamples>1040&&current.copiedSamples<5137)inArc++;
      previous=current;turns++;
    }
    expect(previous.phase).toBe("awaiting-transfer");
    expect(previous.examinedAnnotations).toBe(2808);
    expect(previous.copiedSamples).toBe(5137);
    expect(turns).toBeGreaterThan(100);
    expect(inArc).toBeGreaterThan(60);
    const queued=task.take()!;
    const baseline=issueMixedCadJob(2,live,input,()=>live)!;
    for(const k of ["xyz","sourceOrdinals","curveKinds","offsets"] as const)expect(queued.job[k]).toEqual(baseline.job[k]);
    const wire=structuredClone(queued.job,{transfer:mixedCadJobBuffers(queued.job)});
    const old=buildMixedCadIndex(baseline.job),result=buildMixedCadIndex(wire);
    expect(queued.job.xyz.byteLength).toBe(0);
    expect(old.status).toBe("ready");
    expect(result.status).toBe("ready");
    if(old.status!=="ready"||result.status!=="ready")throw Error();
    expect(result.packet).toEqual(old.packet);
    expect(result.origins).toEqual(old.origins);
    expect(q.schedule(3,live,input)).toBe(task);
    expect(task.step().phase).toBe("awaiting-worker");
    expect(task.take()).toBeNull();
  });

  it("checks injected clock budgets and revokes a lease that changes midway through an emit step",()=>{
    let live=snap(),elapsed=0,epochCalls=-1;
    const input=fixture();
    const q=new MixedCadPackQueue(()=>live,()=>{
      if(epochCalls>=0&&++epochCalls===4)live={...live,visibility:{},visibilityRevision:2};
      return elapsed+=.15;
    });
    const task=q.schedule(9,live,input)!;
    let result=task.step(512,1);
    for(let i=0;i<2000&&result.copiedSamples<20;i++){
      expect(result.operations).toBeLessThanOrEqual(7);
      result=task.step(512,1);
    }
    expect(result.phase).toBe("emit");
    expect(result.copiedSamples).toBeGreaterThanOrEqual(20);
    epochCalls=0;
    expect(task.step(512,1).phase).toBe("stale");
    expect(task.take()).toBeNull();
    expect(task.pickWhilePending(()=>true)).toBe("stale");
    const replacement=q.schedule(10,live,{...input,hiddenIds:new Set(["long-arc"])})!;
    expect(replacement).not.toBe(task);
    q.cancel();
    expect(replacement.step().phase).toBe("cancelled");
    expect(replacement.take()).toBeNull();
  });

  it("revokes an issued Worker job even when explicit Cancel does not change the live scene",()=>{
    const live=snap(),input=fixture(),q=new MixedCadPackQueue(()=>live,()=>0);
    const task=q.schedule(12,live,input)!;
    pump(task);
    const abandoned=task.take()!;
    const actualReply=buildMixedCadIndex(abandoned.job);
    expect(abandoned.observes(actualReply)).toBe(true);
    q.cancel();
    expect(abandoned.observes(actualReply)).toBe(false);
    expect(abandoned.adoption(actualReply,()=>true)).toBe("stale");
    const restarted=q.schedule(12,live,input)!; // exact counters deliberately reused
    pump(restarted);
    const replacement=restarted.take()!;
    expect(replacement.adoption(actualReply,()=>true)).toBe("stale");
    expect(replacement.adoption(buildMixedCadIndex(replacement.job),()=>false)).toBe("validate-packed");
  });

  it("does not treat selection/camera or observed labels as scene changes and never calls an unfinished index ready",()=>{
    let live=snap();
    const input=fixture(),q=new MixedCadPackQueue(()=>live,()=>0);
    const task=q.schedule(11,live,input)!;
    const frames=[{selected:["long-arc"],pan:12},{selected:[],pan:-9},{selected:["L0"],pan:0}];
    let prior=task.step();
    for(const [i,frame] of frames.entries()){
      expect(frame.pan).toBeDefined();
      const result=q.schedule(12+i,live,{...input,source:{...input.source}})!;
      expect(result).toBe(task);
      const progress=result.step();
      expect(progress.examinedAnnotations).toBeGreaterThanOrEqual(prior.examinedAnnotations);
      prior=progress;
    }
    expect(q.schedule(15,live,{...input,curves:[...input.curves]})).toBeNull();
    expect(task.pickWhilePending(()=>false)).toBe("waiting");
    expect(task.pickWhilePending(candidate=>candidate===live)).toBe("exact-legacy");
    pump(task);
    expect(task.pickWhilePending(()=>false)).toBe("waiting");
    const queued=task.take()!,reply=buildMixedCadIndex(queued.job);
    expect(reply.status).toBe("ready");
    expect(task.pickWhilePending(()=>false)).toBe("waiting"); // external validation not supplied
    live={...live,session:{}}; // numbers deliberately reused
    expect(queued.observes(reply)).toBe(false);
    expect(task.pickWhilePending(()=>true)).toBe("stale");
  });
});

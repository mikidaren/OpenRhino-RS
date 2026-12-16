import * as THREE from "three";
import {describe,expect,it} from "vitest";
import {DEFAULT_AIDS} from "../app/constants";
import {serializeTomo3DProjectStrict} from "../core/projectIO";
import {computeInteractivePoint,findOsnapHit} from "./osnap";
import {PackedEndMidSnap,type PackedSnapLease,type PackedSnapResult,type PackedSnapWire} from "./packedEndMidSnap";

function lease():PackedSnapLease{return {session:{},geometryRevision:2,visibility:{},visibilityRevision:3};}
const NONE=0xffffffff;
function packet():PackedSnapWire{
  // 129 positions so the production S6 constructor would use an index.
  const xyz=new Float64Array(129*3),tags=new Uint8Array(129),order=Uint32Array.from(Array(129).keys());
  for(let i=0;i<129;i++){xyz[i*3]=i<3?0:100+i;xyz[i*3+2]=i===1?3:0;}
  xyz[6]=.06;tags[2]=2;
  return {
    xyz,tags,order,
    // Root, local leaf, far leaf.
    bounds:new Float64Array([0,0,0,228,0,3, 0,0,0,.06,0,3, 103,0,0,228,0,0]),
    links:new Uint32Array([0,129,1,2, 0,3,NONE,NONE, 3,129,NONE,NONE]),
  };
}
function context(){
  const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
  camera.position.z=15;camera.lookAt(0,0,0);camera.updateMatrixWorld();
  return {
    aids:{...DEFAULT_AIDS,osnapFilters:{
      end:true,mid:true,point:false,cen:false,int:false,perp:false,tan:false,quad:false,near:false,grid:false,
    }},
    panes:new Map([["top" as const,{camera,target:new THREE.Vector3()}]]),
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,
    layout:"single" as const,options:undefined,
    session:{commandName:"Line",stepIndex:1,pickConstraint:{kind:"cplane"},pickedPoints:[[1,0,0]]} as
      Parameters<typeof computeInteractivePoint>[4]["session"],
    ndcForClient:(x:number,y:number)=>new THREE.Vector2(x/500-1,1-y/500),
  } as const;
}
const prepare=(input=packet(),snapshot=lease())=>{
  let live:PackedSnapLease|null=snapshot;
  const advance=(m:PackedSnapLease|null)=>{live=m;};
  const gate=new PackedEndMidSnap(()=>live), id=gate.begin(snapshot);
  expect(gate.receive(id,snapshot,input)).toBe("pending");
  expect(input.xyz.byteLength).toBe(0);expect(input.order.byteLength).toBe(0);
  for(let i=0;i<100;i++){
    const phase=gate.validate(snapshot,7);
    expect(phase.examined).toBeLessThanOrEqual(7);
    if(phase.state!=="pending")return {gate,snapshot,state:phase.state,advance};
  }
  throw Error("validation never finished");
};
function ready(result:PackedSnapResult){
  if(result.state!=="ready")throw Error(result.state);
  return result.evidence;
}
describe("packed End/Mid receiver",()=>{
  it("never answers while unavailable or while partially validated",()=>{
    const v=lease(),gate=new PackedEndMidSnap(()=>v),ctx=context();
    expect(gate.query(v,ctx,500,500,"top")).toEqual({state:"stale"});
    const request=gate.begin(v);
    expect(gate.query(v,ctx,500,500,"top")).toEqual({state:"pending"});
    expect(gate.receive(request,v,packet())).toBe("pending");
    expect(gate.validate(v,10)).toEqual({state:"pending",examined:10});
    expect(gate.query(v,ctx,500,500,"top")).toEqual({state:"pending"});
  });
  it("yields when the independent time budget is hit and remains unavailable",()=>{
    const v=lease(),ctx=context();
    let clock=0;
    const gate=new PackedEndMidSnap(()=>v,()=>clock+=3);
    const req=gate.begin(v);
    expect(gate.receive(req,v,packet())).toBe("pending");
    expect(gate.validate(v,4096,2)).toEqual({state:"pending",examined:16});
    expect(gate.query(v,ctx,500,500,"top")).toEqual({state:"pending"});
    expect(gate.validate(v,4096,0)).toEqual({state:"pending",examined:0});
  });
  it("matches original End rank, same-screen depth, Mid, Planar output and saved project",()=>{
    const {gate,snapshot,state}=prepare(),ctx=context();
    expect(state).toBe("ready");
    const pointCandidates=[
      {point:[0,0,0] as [number,number,number],kind:"End" as const},
      {point:[0,0,3] as [number,number,number],kind:"End" as const},
      {point:[.06,0,0] as [number,number,number],kind:"Mid" as const},
    ];
    for(const [x,planar,mode] of [[500,false,"both"],[500,true,"both"],[506,false,"both"],[506,true,"mid"]] as const){
      const draft={...ctx,aids:{...ctx.aids,planar,osnapFilters:{...ctx.aids.osnapFilters,end:mode!=="mid"}}};
      const raw=findOsnapHit(x,500,"top",{...draft,snapCandidates:pointCandidates});
      const expected=computeInteractivePoint(x,500,"top",false,{...draft,findOsnapHit:()=>raw});
      const proof=ready(gate.query(snapshot,draft,x,500,"top"));
      expect(proof.raw).toEqual(raw);expect(proof.landed).toEqual(expected);
      expect(proof.candidatesVisited).toBe(3);
      const accepted=gate.authorize(proof,snapshot,draft.session);
      expect(accepted).toEqual(expected);
      expect(gate.authorize(proof,snapshot,draft.session)).toBeNull();
      const saved=(value:typeof accepted)=>serializeTomo3DProjectStrict({name:"Synthetic packed endpoint proof",
        meshes:[],curves:[{id:"new",kind:"Line",closed:false,
          points:[{x:1,y:0,z:0},{x:value!.point[0],y:value!.point[1],z:value!.point[2]}]}]});
      const {savedAt:acceptedTime,...acceptedModel}=JSON.parse(saved(accepted));
      const {savedAt:expectedTime,...expectedModel}=JSON.parse(saved(expected));
      expect(Number.isFinite(Date.parse(acceptedTime))).toBe(true);
      expect(Number.isFinite(Date.parse(expectedTime))).toBe(true);
      expect(acceptedModel).toEqual(expectedModel);
    }
  });
  it.each<Partial<PackedSnapLease>>([
    {session:{}},{geometryRevision:4},{visibility:{}},{visibilityRevision:99},
  ])("rejects a different lease for queries, validation, and earlier results (%j)",change=>{
    const {gate,snapshot,advance}=prepare(),ctx=context(),proof=ready(gate.query(snapshot,ctx,500,500,"top"));
    const next={...snapshot,...change};
    expect(gate.query(next,ctx,500,500,"top")).toEqual({state:"stale"});
    expect(gate.validate(next,500)).toEqual({state:"stale",examined:0});
    expect(gate.authorize(proof,next,ctx.session)).toBeNull();
    advance(next);
    // Even an old caller still holding the matching packet stamp cannot scan or commit.
    expect(gate.query(snapshot,ctx,500,500,"top")).toEqual({state:"stale"});
    expect(gate.authorize(proof,snapshot,ctx.session)).toBeNull();
    advance(snapshot); // an expired index stays revoked even if stale state is re-presented
    expect(gate.query(snapshot,ctx,500,500,"top")).toEqual({state:"stale"});
  });
  it("rejects earlier model command or renewed request against the same lease",()=>{
    const {gate,snapshot}=prepare(),ctx=context(),proof=ready(gate.query(snapshot,ctx,500,500,"top"));
    expect(gate.authorize(proof,snapshot,context().session)).toBeNull();
    const old=gate.begin(snapshot);gate.begin(snapshot);
    expect(gate.receive(old,snapshot,packet())).toBe("stale");
    expect(gate.authorize(proof,snapshot,ctx.session)).toBeNull();
  });
  it("does not accept Near, missing/default filters, mixed Int, or ready misses as an object-snap receipt",()=>{
    const {gate,snapshot}=prepare(),ctx=context();
    for(const kind of ["near","int","point"] as const){
      const draft={...ctx,aids:{...ctx.aids,osnapFilters:{...ctx.aids.osnapFilters,[kind]:true}}};
      expect(gate.query(snapshot,draft,520,500,"top")).toEqual({state:"unsupported"});
    }
    const miss=ready(gate.query(snapshot,ctx,800,800,"top"));
    expect(miss.raw).toBeNull();
    expect(gate.authorize(miss,snapshot,ctx.session)).toBeNull();
  });
  it.each([
    (p:PackedSnapWire)=>{p.xyz[12]=NaN;},
    (p:PackedSnapWire)=>{p.xyz[12]=99;},
    (p:PackedSnapWire)=>{p.tags[4]=12;},
    (p:PackedSnapWire)=>{p.order[5]=500;},
    (p:PackedSnapWire)=>{p.order[5]=4;},
    (p:PackedSnapWire)=>{p.bounds[0]=Infinity;},
    (p:PackedSnapWire)=>{p.links[2]=0;},
    (p:PackedSnapWire)=>{p.links[6]=2;},
    (p:PackedSnapWire)=>{p.links[5]=4;},
  ])("rejects corrupted or incomplete buffers without entering ready",corrupt=>{
    const p=packet();corrupt(p);
    const {gate,snapshot,state}=prepare(p);
    expect(state).toBe("invalid");
    expect(gate.query(snapshot,context(),500,500,"top")).toEqual({state:"invalid"});
  });
  it("rejects trailing/truncated subarray views at the ownership boundary",()=>{
    const p=packet(),v=lease(),gate=new PackedEndMidSnap(()=>v),req=gate.begin(v);
    expect(gate.receive(req,v,{...p,tags:p.tags.subarray(1)})).toBe("invalid");
  });
});

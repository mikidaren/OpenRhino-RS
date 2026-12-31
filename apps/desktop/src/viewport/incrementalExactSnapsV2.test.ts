import {expect,it} from "vitest";
import {OrthographicCamera,Vector3} from "three";
import {DEFAULT_AIDS} from "../app/constants";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {appendExactSnapsV2} from "./exactInteractionV2";
import {pickPencilReferences,resolvePencilReference} from "./exactPencilReferenceV2";
import {buildCurveSegments,buildSnapCandidates,findOsnapHit,type SnapCandidate,type SnapSegment} from "./osnap";
import {prepareSegmentIndex} from "./snapSegmentIndex";
import {prepareSnapPointIndex} from "./snapPointIndex";
import {syncOsnapCandidates} from "./sceneSync";
import type {CurveData,OsnapFilters} from "../types/blueprint";

const placement=(x:number,y=0)=>({origin:{x,y,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}});
const body=(bodyId:string,x:number,native=true):KernelRenderCacheV2=>({bodyId,placement:placement(x),positions:[[0,0,0],[2,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],triangleFaceIds:["face"],edges:[[0,0,0],[2,0,0]],edgeSegmentIds:["edge"],
  ...(native?{topologyVertices:[{id:"a",position:[0,0,0] as const},{id:"b",position:[2,0,0] as const}],
    topologyEdgeSnaps:[{id:"edge",start:"a",end:"b",midpoint:[1,0,0] as const}]}:{})});
const base:KernelReadProjectionV2={documentId:"snap-doc",revision:1,undoDepth:1,redoDepth:0,unavailable:[],
  caches:Array.from({length:80},(_,i)=>body("body"+i,i===40?0:i*10,i!==40)),
  pointCaches:[{entityId:"point",point:{x:2,y:0,z:0}}],
  curveCaches:[{entityId:"native-curve",representation:"line",placement:placement(-10),positions:[[0,0,0],[2,0,0]]}]};
const ordinary:CurveData={id:"ordinary",kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:2,y:0,z:0}]};
function fixture(){
  const snapCandidatesRef={current:[] as SnapCandidate[]},snapSegmentsRef={current:[] as SnapSegment[]};
  const ctx={snapCandidatesRef,snapSegmentsRef,packedMixedHeld:{current:null},packedProofHeld:{current:null},
    packedProofLegacy:{current:null},packedProofRead:{current:()=>null},packedProofSupports:false,extraMeshes:[],
    extraCurves:[] as CurveData[],hiddenMeshIds:[] as string[],hiddenCurveIds:[] as string[],result:null};
  function sync(view:KernelReadProjectionV2|undefined,visible:(id:string)=>boolean=()=>true){
    syncOsnapCandidates({...ctx,exactViewV2:view,exactVisibleV2:visible});
    const expectedPoints=buildSnapCandidates([],ctx.extraCurves,new Set(ctx.hiddenMeshIds),new Set(ctx.hiddenCurveIds));
    const expectedSegments=buildCurveSegments(ctx.extraCurves,new Set(ctx.hiddenCurveIds));
    if(view)appendExactSnapsV2(expectedPoints,expectedSegments,view,visible,new Set(ctx.hiddenMeshIds),new Set(ctx.hiddenCurveIds));
    prepareSnapPointIndex(expectedPoints);prepareSegmentIndex(expectedSegments);
    expect(snapCandidatesRef.current).toEqual(expectedPoints);
    expect(snapSegmentsRef.current).toEqual(expectedSegments);
    return {points:snapCandidatesRef.current,segments:snapSegmentsRef.current,expectedPoints,expectedSegments};
  }
  return {ctx,sync};
}
function query(points:SnapCandidate[],segments:SnapSegment[],position:[number,number,number],filter:OsnapFilters){
  const camera=new OrthographicCamera(-3,3,3,-3,.1,100);
  camera.position.set(position[0],position[1],position[2]+10);camera.lookAt(...position);camera.updateMatrixWorld();
  return findOsnapHit(300,300,"top",{aids:{...DEFAULT_AIDS,osnap:true,osnapFilters:{end:false,point:false,mid:false,near:false,cen:false,int:false,perp:false,tan:false,quad:false,node:false,vertex:false,grid:false,...filter}},
    panes:new Map([["top",{camera,target:new Vector3(...position)}]]),
    canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:600,height:600})} as HTMLDivElement,layout:"single",options:undefined,
    snapCandidates:points,snapSegments:segments});
}

it("keeps cross-chunk duplicate kind/source precedence and matches the direct native route through move, insert, delete, hide, reorder and Undo/Redo",()=>{
  const f=fixture(),first=f.sync(base);
  const retained=first.points.find(c=>c.kind==="Mid"&&c.point[0]===701);
  const before=first.points.find(c=>c.kind==="End"&&c.point[0]===0);
  expect(before?.nativeTopology).toBe(true);
  expect(first.points.some(c=>c.kind==="Vertex"&&c.point[0]===0)).toBe(true);
  const moved={...base,revision:2,caches:[{...base.caches[0],placement:placement(5)},...base.caches.slice(1)]};
  const after=f.sync(moved);
  expect(after.points.find(c=>c.kind==="Mid"&&c.point[0]===701)).toBe(retained);
  expect(first.points.find(c=>c.kind==="End"&&c.point[0]===0)).toBe(before);
  expect(after.points.find(c=>c.kind==="End"&&c.point[0]===0)?.nativeTopology).toBeUndefined();
  expect(after.points.some(c=>c.kind==="Vertex"&&c.point[0]===0)).toBe(false);
  for(const [p,filter] of [[[5,0,0],{end:true}],[[6,0,0],{mid:true}],[[5.25,0,0],{near:true}]] as const){
    const point=[...p] as [number,number,number];
    expect(query(after.points,after.segments,point,filter)).toEqual(query(after.expectedPoints,after.expectedSegments,point,filter));
  }
  const inserted={...moved,revision:3,caches:[...moved.caches.slice(0,23),body("insert",3),...moved.caches.slice(23)]};
  expect(f.sync(inserted).points.find(c=>c.kind==="Mid"&&c.point[0]===701)).toBe(retained);
  const deleted={...inserted,revision:4,caches:inserted.caches.filter(c=>c.bodyId!=="body20"&&c.bodyId!=="insert")};
  expect(f.sync(deleted).points.find(c=>c.kind==="Mid"&&c.point[0]===701)).toBe(retained);
  f.ctx.hiddenMeshIds=["body0"];f.sync(deleted);
  f.ctx.hiddenMeshIds=[];f.sync(deleted,id=>id!=="body40"&&id!=="native-curve");
  f.sync({...base,revision:5,undoDepth:1,redoDepth:1});
  f.sync({...moved,revision:6,undoDepth:2,redoDepth:0});
  f.sync({...base,revision:7,caches:[base.caches[40],...base.caches.filter((_,i)=>i!==40)]});
  f.ctx.extraCurves=[ordinary];
  const mixed=f.sync(base);
  expect(mixed.points.find(c=>c.kind==="End"&&c.point[0]===0)?.nativeTopology).toBeUndefined();
  expect(mixed.points.some(c=>c.kind==="Vertex"&&c.point[0]===0)).toBe(true);
  f.ctx.hiddenCurveIds=["ordinary"];f.sync(base);
});

it("retires a prior document/Block edit scope and remints Pencil donors while keeping current Near geometry",()=>{
  const f=fixture();
  const first=f.sync(base),camera=new OrthographicCamera(-2,2,2,-2,.1,100);
  camera.position.set(1,0,10);camera.lookAt(1,0,0);camera.updateMatrixWorld();
  const pointer={camera,cursor:{x:0,y:0},size:{width:600,height:600}};
  const prior=pickPencilReferences(first.segments,pointer,()=>true);
  expect(prior.map(p=>p.id)).toEqual([JSON.stringify(["body0","edge"]),JSON.stringify(["body40","edge"])]);
  const again=f.sync({...base,revision:2});
  for(const p of prior)expect(resolvePencilReference(again.segments,p.id,p.edge.source)).toBeNull();
  const current=pickPencilReferences(again.segments,pointer,()=>true);
  expect(current.map(p=>p.id)).toEqual(prior.map(p=>p.id));
  expect(resolvePencilReference(again.segments,current[0].id,current[0].edge.source)).toBe(current[0].edge);
  const blockView={...base,caches:[body("instance/path/edge",1)],pointCaches:[],curveCaches:[]};
  const block=f.sync(blockView);
  expect(pickPencilReferences(block.segments,pointer,()=>true).map(p=>p.id)).toEqual([JSON.stringify(["instance/path/edge","edge"])]);
  f.sync(base);
  f.sync({...base,documentGraph:{status:"unavailable",code:"invalid"}});
  f.sync({...base,documentId:"different-doc",revision:1,caches:[body("body0",80)],pointCaches:[],curveCaches:[]});
  f.sync(undefined);
});
it("keeps the entire sampled native curve queryable when an unrelated body changes",()=>{
  const f=fixture();
  const curve={entityId:"long",representation:"nurbs_polyline" as const,placement:placement(0,20),
    positions:Array.from({length:4101},(_,i)=>[i*.01,0,0] as const)};
  const view={...base,caches:[base.caches[0]],pointCaches:[],curveCaches:[curve]};
  function publish(v:KernelReadProjectionV2){
    syncOsnapCandidates({...f.ctx,exactViewV2:v,exactVisibleV2:()=>true});
    const oldPoints:SnapCandidate[]=[],oldSegments:SnapSegment[]=[];
    appendExactSnapsV2(oldPoints,oldSegments,v,()=>true,new Set(),new Set());
    prepareSnapPointIndex(oldPoints);prepareSegmentIndex(oldSegments);
    const points=f.ctx.snapCandidatesRef.current,segments=f.ctx.snapSegmentsRef.current;
    expect(segments).toHaveLength(4101);
    expect(points).toEqual(oldPoints);
    expect(query(points,segments,[29.255,20,0],{near:true})).toEqual(query(oldPoints,oldSegments,[29.255,20,0],{near:true}));
    expect(query(points,segments,[29.255,20,0],{near:true})?.kind).toBe("Near");
    return segments;
  }
  const before=publish(view);
  const after=publish({...view,revision:2,caches:[{...view.caches[0],placement:placement(10)}]});
  expect(after[3000]).toBe(before[3000]);
});
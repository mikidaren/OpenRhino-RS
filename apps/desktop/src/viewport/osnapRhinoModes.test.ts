import {expect,it} from "vitest";
import {PerspectiveCamera,Vector2,Vector3} from "three";
import {DEFAULT_AIDS} from "../app/constants";
import {startInteractiveSession} from "../rhino/interactive";
import type {CurveData,OsnapFilters,TriMeshData} from "../types/blueprint";
import {projectKernelBodyDisplayV2,type KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {syncOsnapCandidates} from "./sceneSync";
import {cplaneFromPoints,cplanePointToWorld,cplaneZAxis,type CPlanePt} from "./cplane";
import {buildSnapCandidates,computeInteractivePoint,findOsnapHit,projectToContainer,type SnapCandidate,type SnapSegment} from "./osnap";

const only = (overrides:OsnapFilters):OsnapFilters => ({
  end:false, near:false, point:false, mid:false, cen:false, int:false, perp:false,
  tan:false, quad:false, node:false, vertex:false, grid:false, ...overrides,
});
const curve = (id:string,kind:CurveData["kind"], ps:CPlanePt[]):CurveData => ({
  id,kind,closed:false,points:ps.map(([x,y,z])=>({x,y,z})),
});
const mesh = (id:string,positions:CPlanePt[]):TriMeshData => ({
  id, name:id, layer:"default", color:[0,0,0], positions, edges:[], indices:[], normals:[],
});
const paneRect = {left:0,top:0,width:600,height:600};
const host = {getBoundingClientRect:()=>paneRect} as HTMLDivElement;

function resolve(source:CPlanePt, filters:OsnapFilters, candidates:ReturnType<typeof buildSnapCandidates>,
    {project=false,osnap=true,planar=false,gridSnap=false,acceptCandidate}:{project?:boolean;osnap?:boolean;planar?:boolean;gridSnap?:boolean;acceptCandidate?:(c:SnapCandidate)=>boolean}={}) {
  const cplane = cplaneFromPoints([2,3,4],[3,3,4],[2,4,5])!;
  const camera = new PerspectiveCamera(50,1,.01,500);
  camera.position.set(11,-10,18);camera.lookAt(...source);camera.updateMatrixWorld();
  const panes = new Map([["perspective" as const,{camera,target:new Vector3(...source)}]]);
  const aids = {...DEFAULT_AIDS,osnap,osnapFilters:filters,osnapProject:project,planar,gridSnap,gridSnapStep:1};
  const session = startInteractiveSession("Line",{},[],null);
  if (planar) session.pickedPoints=[new Vector3(...cplanePointToWorld(cplane,1,1)).addScaledVector(new Vector3(...cplaneZAxis(cplane)),2).toArray()];
  const ctx = {aids,panes,canvasWrapEl:host,layout:"single" as const,options:undefined};
  const pick = computeInteractivePoint(300,300,"perspective",false,{
    ...ctx,cplane,session,ndcForClient:()=>new Vector2(),
    findOsnapHit:(x,y,preset)=>findOsnapHit(x,y,preset,{...ctx,snapCandidates:candidates,acceptCandidate}),
  });
  return {pick,cplane,camera};
}

it("uses actual piecewise joins for Node, not spline samples, endpoints or hidden knots",()=>{
  const knot:CPlanePt=[4,5,7];
  const parts:CPlanePt[]=[[3,1,6],knot,[2,10,4]];
  const ordinary=buildSnapCandidates([],[
    curve("broken","Polyline",parts),curve("sampled","Nurbs",[[2,6,1],[4,6,4],[7,4,2]]),
    curve("hidden","Polyline",[[0,1,0],[1,4,0],[3,1,0]]),
  ],new Set(),new Set(["hidden"]));
  expect(ordinary.filter(c=>c.kind==="Node")).toEqual([{kind:"Node",point:knot}]);
  expect(resolve(knot,only({node:true}),ordinary).pick?.snap).toMatchObject({kind:"Node",point:knot});
  expect(resolve(knot,only({}),ordinary).pick?.snap).toBeNull();
});

it("uses visible authored Mesh/SubD vertices without admitting smooth SubD display samples",()=>{
  const vertex:CPlanePt=[1,4,8], cage:CPlanePt=[5,3,1];
  const points=buildSnapCandidates([
    mesh("mesh",[vertex]),mesh("subd",[[7,9,3]]),mesh("hidden",[[9,7,5]]),
  ],[],new Set(["hidden"]),new Set(),{subdControlPoints:{subd:[cage]}});
  expect(points.filter(c=>c.kind==="Vertex").map(c=>c.point)).toEqual([vertex,cage]);
  expect(resolve(cage,only({vertex:true}),points).pick?.snap?.kind).toBe("Vertex");
});

it("acquires the original world point, then projects marker and modeled point together onto a translated tilted CPlane",()=>{
  const source:CPlanePt=[5,4,9], candidates=[{kind:"End" as const,point:source}];
  const original=resolve(source,only({end:true}),candidates);
  expect(original.pick?.point).toEqual(source);
  const {pick,cplane,camera}=resolve(source,only({end:true}),candidates,{project:true});
  expect(pick?.snap?.sourcePoint).toEqual(source);
  expect(pick?.snap?.sourceScreen?.x).toBeCloseTo(300,8);
  expect(pick?.snap?.sourceScreen?.y).toBeCloseTo(300,8);
  expect(pick?.point).toEqual(pick?.snap?.point);
  const normal = new Vector3(...cplaneZAxis(cplane));
  expect(new Vector3(...pick!.point).sub(new Vector3(...cplane.origin)).dot(normal)).toBeCloseTo(0,10);
  const projected=projectToContainer(new Vector3(...pick!.point),camera,paneRect);
  expect(pick?.snap?.screenX).toBeCloseTo(projected!.x,10);
  expect(pick?.snap?.screenY).toBeCloseTo(projected!.y,10);
  expect(Math.abs(projected!.x-300)+Math.abs(projected!.y-300)).toBeGreaterThan(12);
  const {pick:planar}=resolve(source,only({end:true}),candidates,{project:true,planar:true});
  expect(new Vector3(...planar!.point).sub(new Vector3(...cplane.origin)).dot(normal)).toBeCloseTo(2,10);
});

it("Disable suppresses object snaps while independent Grid Snap still quantizes",()=>{
  const source:CPlanePt=[5,4,9], filters=only({end:true});
  const points=[{kind:"End" as const,point:source}];
  const disabled=resolve(source,filters,points,{project:true,osnap:false,gridSnap:true});
  expect(disabled.pick?.snap).toBeNull();
  expect(disabled.pick?.gridAdjusted).toBe(true);
  expect(resolve(source,filters,points).pick?.point).toEqual(source);
});

it("keeps exact endpoints discoverable in a mixed snapshot with a dense ordinary point index",()=>{
  const source:CPlanePt=[5,4,9];
  const exactViewV2:KernelReadProjectionV2={documentId:"d",revision:2,undoDepth:1,redoDepth:0,unavailable:[],caches:[],
    curveCaches:[{entityId:"exact",representation:"line",positions:[[0,0,0],[7,0,0]],
      placement:{origin:{x:5,y:4,z:9},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}}]};
  const snapCandidatesRef={current:[] as SnapCandidate[]},snapSegmentsRef={current:[] as SnapSegment[]};
  const lines=Array.from({length:180},(_,i)=>curve(`line-${i}`,"Line",[[i+100,50,0],[i+100,55,0]]));
  syncOsnapCandidates({snapCandidatesRef,snapSegmentsRef,packedMixedHeld:{current:null},packedProofHeld:{current:null},
    packedProofLegacy:{current:null},packedProofRead:{current:()=>null},packedProofSupports:false,
    extraMeshes:[],extraCurves:lines,hiddenMeshIds:[],hiddenCurveIds:[],result:null,
    exactViewV2,exactVisibleV2:()=>true});
  expect(snapCandidatesRef.current.length).toBeGreaterThan(128);
  expect(resolve(source,only({end:true}),snapCandidatesRef.current).pick?.snap).toMatchObject({kind:"End",point:source});
  const projected=resolve(source,only({end:true}),snapCandidatesRef.current,{project:true}).pick?.snap;
  expect(projected?.sourcePoint).toEqual(source);
  expect(projected?.point).not.toEqual(source);
});

it("resolves native body corner and edge midpoint through actual Line point acquisition, independent of wire sampling",()=>{
  const vertices=[{id:"v0",position:[0,0,0]},{id:"v1",position:[4,0,0]},{id:"v2",position:[0,3,0]},{id:"v3",position:[4,3,0]},
    {id:"v4",position:[0,0,2]},{id:"v5",position:[4,0,2]},{id:"v6",position:[0,3,2]},{id:"v7",position:[4,3,2]}];
  const ids=[[0,1],[0,2],[1,3],[2,3],[4,5],[4,6],[5,7],[6,7],[0,4],[1,5],[2,6],[3,7]];
  const topologyEdgeSnaps=ids.map(([a,b],i)=>({id:"e"+i,start:"v"+a,end:"v"+b,midpoint:vertices[a].position.map((n,j)=>(n+vertices[b].position[j])/2)}));
  const raw={kind:"body",status:"ready",positions:[[0,0,0],[4,0,0],[0,3,0]],normals:[[0,0,-1],[0,0,-1],[0,0,-1]],indices:[0,1,2],triangleFaceIds:["face"],
    edges:[],edgeSegmentIds:[],topologyVertices:vertices,topologyEdgeSnaps,
    placement:{origin:{x:5,y:6,z:7},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}}};
  const cache=projectKernelBodyDisplayV2("box",raw)!;
  const snapCandidatesRef={current:[] as SnapCandidate[]},snapSegmentsRef={current:[] as SnapSegment[]};
  const view:KernelReadProjectionV2={documentId:"box-doc",revision:5,undoDepth:1,redoDepth:0,unavailable:[],caches:[cache]};
  const ctx={snapCandidatesRef,snapSegmentsRef,packedMixedHeld:{current:null},packedProofHeld:{current:null},
    packedProofLegacy:{current:null},packedProofRead:{current:()=>null},packedProofSupports:false,
    extraMeshes:[],extraCurves:[],hiddenMeshIds:[],hiddenCurveIds:[],result:null,exactViewV2:view,exactVisibleV2:()=>true};
  syncOsnapCandidates(ctx);
  const snaps=snapCandidatesRef.current,corner:CPlanePt=[5,6,7],mid:CPlanePt=[5,8,7];
  expect(snaps.filter(p=>p.kind==="End")).toHaveLength(8);
  expect(snaps.filter(p=>p.kind==="Mid")).toHaveLength(12);
  expect(snaps.filter(p=>p.kind==="Vertex")).toHaveLength(8);
  expect(resolve(corner,only({end:true}),snaps).pick?.snap).toMatchObject({kind:"End",point:corner});
  expect(resolve(corner,only({vertex:true}),snaps).pick?.snap).toMatchObject({kind:"Vertex",point:corner});
  expect(resolve(mid,only({mid:true}),snaps).pick?.snap).toMatchObject({kind:"Mid",point:mid});
  expect(resolve(mid,only({end:true}),snaps).pick?.snap).toBeNull();
  expect(resolve(corner,only({}),snaps).pick?.snap).toBeNull();
  expect(resolve(corner,only({end:true}),snaps,{acceptCandidate:c=>!c.nativeTopology}).pick?.snap).toBeNull();
  syncOsnapCandidates({...ctx,exactVisibleV2:()=>false});
  expect(snapCandidatesRef.current).toEqual([]);
});

import {describe,expect,it,vi} from "vitest";
import * as THREE from "three";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {appendExactSnapsV2,beginExactGumballSnapshot} from "./exactInteractionV2";
import {buildGumballTransformDelta} from "./gumball";
import {syncOsnapCandidates} from "./sceneSync";
import {gridStrips} from "./gridStrips";
import type {SnapCandidate,SnapSegment} from "./osnap";

const placement={origin:{x:8,y:-5,z:12},x_axis:{x:0,y:1,z:0},y_axis:{x:-1,y:0,z:0},normal:{x:0,y:0,z:1}};
const body:KernelRenderCacheV2={bodyId:"roof",placement,positions:[],indices:[],triangleFaceIds:[],normals:[],
  edges:[[0,0,0],[1,0,0],[1,0,0],[2,0,0],[2,0,0],[2,0,2]],edgeSegmentIds:["edge:A","edge:A","edge:B"]};
const view:KernelReadProjectionV2={documentId:"d",revision:2,undoDepth:1,redoDepth:0,unavailable:[],caches:[body],
  curveCaches:[{representation:"line",entityId:"ruler",placement,positions:[[0,0,0],[0,2,0]]}]};
function collect(v:KernelReadProjectionV2, visible=(id:string)=>!!id,hiddenBodies:string[]=[],hiddenCurves:string[]=[]){
  const points:SnapCandidate[]=[],segs:SnapSegment[]=[];
  appendExactSnapsV2(points,segs,v,visible,new Set(hiddenBodies),new Set(hiddenCurves));
  return {points,segs};
}
describe("exact interaction: committed world-space geometry only",()=>{
  it("places analytic rim quadrants independently of tessellation and vertex picks",()=>{
    const v={...view,caches:[{...body,rimQuadrants:[[0,-10,20] as const]}]};
    const mark=[18,-5,32];
    expect(collect(v).points.filter(p=>p.kind==="Quad")).toEqual([{kind:"Quad",point:mark}]);
    expect(collect(v,()=>false).points).toEqual([]);
  });
  it("uses native double vertices for endpoints, midpoints and the entire snap segment",()=>{
    const a=[-20.552922837780336,-14.698664184968727,0] as const;
    const b=[16.182758093624667,22.668364041038213,0] as const;
    const packed=(p:readonly number[])=>p.map(Math.fround) as [number,number,number];
    const {points,segs}=collect({...view,curveCaches:[],caches:[{...body,
      edges:[packed(a),packed(b)],edgeSegmentIds:["rim"],
      topologyVertices:[{id:"v1",position:a},{id:"v2",position:b}]}]});
    const start=[8-a[1],-5+a[0],12],end=[8-b[1],-5+b[0],12];
    expect(segs[0]).toMatchObject({a:start,b:end});
    expect(points.filter(p=>p.kind==="End").map(p=>p.point)).toEqual([start,end]);
    expect(points.find(p=>p.kind==="Mid")?.point).toEqual(start.map((x,i)=>(x+end[i]!)/2));
  });
  it("reuses immutable strip segments across a delta but retires invisible and changed rows",()=>{
    const positions=Array.from({length:4100},(_,i)=>[i,0,0] as const);
    const strip={entityId:"trace",representation:"nurbs_polyline" as const,positions,placement};
    const first=collect({...view,curveCaches:[strip]});
    const next=collect({...view,revision:3,curveCaches:[...view.curveCaches!,strip]});
    expect(first.segs.length).toBe(4100);
    expect(next.segs.length).toBe(4101);
    expect(next.segs[4000]).toBe(first.segs[3999]);
    expect(collect({...view,curveCaches:[strip]},id=>id!=="trace").segs.length).toBe(3);
    const changed=collect({...view,curveCaches:[{...strip,positions:positions.slice(1)}]});
    expect(changed.segs[3999]).not.toBe(first.segs[3999]);
  });
  it("deduplicates placed body and curve end points, not tessellation junctions",()=>{
    const {points,segs}=collect(view);
    expect(segs).toHaveLength(4);
    expect(points.filter(p=>p.kind==="End").map(p=>p.point)).toEqual([[8,-5,12],[8,-3,12],[8,-3,14],[6,-5,12]]);
    expect(points.filter(p=>p.kind==="Mid").map(p=>p.point)).toEqual([[8,-3,13],[7,-5,12]]);
    expect(points.filter(p=>p.kind==="Point")).toHaveLength(4);
    expect(segs[1]).toMatchObject({a:[8,-4,12],b:[8,-3,12]});
  });
  it("does not expose hidden curves, hidden/layer-suppressed bodies, or unavailable graph data",()=>{
    expect(collect(view, id=>id!=="roof",[],["ruler"])).toEqual({points:[],segs:[]});
    expect(collect(view,()=>true,["roof"]).segs).toHaveLength(1);
    expect(collect({...view,documentGraph:{status:"unavailable",code:"invalid"}})).toEqual({points:[],segs:[]});
  });
  it("updates the real viewport snap buffers on read, native visibility, and document retirement",()=>{
    const snapCandidatesRef={current:[] as SnapCandidate[]},snapSegmentsRef={current:[] as SnapSegment[]};
    const ctx={snapCandidatesRef,snapSegmentsRef,packedMixedHeld:{current:null},packedProofHeld:{current:null},
      packedProofLegacy:{current:null},packedProofRead:{current:()=>null},packedProofSupports:false,
      extraMeshes:[],extraCurves:[],hiddenMeshIds:[],hiddenCurveIds:[],result:null};
    const visible=vi.fn((id:string)=>id==="ruler");
    syncOsnapCandidates({...ctx,exactViewV2:view,exactVisibleV2:visible});
    expect(visible.mock.calls.map(c=>c[0])).toEqual(["roof","ruler"]);
    expect(snapSegmentsRef.current).toEqual([{a:[8,-5,12],b:[6,-5,12],closedCurve:false}]);
    expect(snapCandidatesRef.current).toContainEqual({kind:"End",point:[6,-5,12]});
    syncOsnapCandidates({...ctx,exactViewV2:{...view,documentGraph:{status:"unavailable",code:"invalid"}},exactVisibleV2:visible});
    expect(snapCandidatesRef.current).toEqual([]);expect(snapSegmentsRef.current).toEqual([]);
    syncOsnapCandidates({...ctx,exactViewV2:view,exactVisibleV2:()=>true});
    expect(snapSegmentsRef.current).toHaveLength(4);
    syncOsnapCandidates(ctx);
    expect(snapCandidatesRef.current).toEqual([]);expect(snapSegmentsRef.current).toEqual([]);
  });
  it("seats one-shot exact transforms on the current lease without mutating display geometry",()=>{
    const p=new THREE.Object3D();p.position.set(37,2,-7);
    for(const kind of ["move","rotate","scale"] as const){
      const submit=vi.fn(()=>true),begin=vi.fn(()=>submit);
      const drag=beginExactGumballSnapshot("roof",kind,p,begin,()=>true)!;
      expect(drag.snapshot.originals).toHaveLength(0);
      if(kind==="move")p.position.y+=3;else if(kind==="rotate")p.rotateZ(Math.PI/4);else p.scale.multiplyScalar(2);
      const delta=buildGumballTransformDelta(drag.snapshot,p,false)!;
      expect(submit).not.toHaveBeenCalled();
      expect(drag.finish(delta)).toBe(true);expect(drag.finish(delta)).toBe(false);
      expect(submit).toHaveBeenCalledTimes(1);expect(submit).toHaveBeenCalledWith(delta);expect(begin).toHaveBeenCalledWith("roof");
    }
  });
  it("rejects unsupported grips and stale drag releases without leaking a write",()=>{
    const p=new THREE.Object3D(),submit=vi.fn(()=>true),begin=vi.fn(()=>submit);let current=true;
    expect(beginExactGumballSnapshot("roof","extrude",p,begin,()=>true)).toBeUndefined();
    expect(begin).not.toHaveBeenCalled();
    for(const copy of [true,false]){
      current=true;const drag=beginExactGumballSnapshot("roof","move",p,begin,()=>current)!;
      p.position.z++;current=false;
      expect(drag.finish(buildGumballTransformDelta(drag.snapshot,p,copy)!)).toBe(false);
    }
    expect(submit).not.toHaveBeenCalled();
  });
  it("feeds the strip shader each pane's physical width and height using its own material variant",()=>{
    const mesh=gridStrips(100,2,0xabcdef),cam=new THREE.PerspectiveCamera(55,1,0.1,1e3);
    cam.position.set(0,10,10);cam.lookAt(0,0,0);cam.updateMatrixWorld();
    const shader={uniforms:{},vertexShader:"#include <project_vertex>"};
    mesh.material.onBeforeCompile(shader as Parameters<typeof mesh.material.onBeforeCompile>[0],{} as THREE.WebGLRenderer);
    const uniform=(shader.uniforms as {gridViewportSlope:{value:THREE.Vector4}}).gridViewportSlope;
    for(const [w,h] of [[400,300],[800,600]]){
      const renderer={getCurrentViewport:(v:THREE.Vector4)=>v.set(0,0,w,h)} as THREE.WebGLRenderer;
      mesh.onBeforeRender(renderer,new THREE.Scene(),cam,mesh.geometry,mesh.material,new THREE.Group());
      expect(uniform.value.toArray().slice(0,2)).toEqual([w,h]);
    }
    expect(mesh.material.customProgramCacheKey()).toBe("tomo-grid-strips-v1");expect(mesh.frustumCulled).toBe(false);
    mesh.material.dispose();mesh.geometry.dispose();
  });
  it("emits End and Mid snaps on sharp corners of exact nurbs_polyline rectangles and L-polylines, not smooth splines",()=>{
    const id={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    const smoothPositions=Array.from({length:25},(_,i)=>{
      const t=i/24, ang=t*Math.PI*0.6;
      return [Math.cos(ang)*10,Math.sin(ang)*10,0] as [number,number,number];
    });
    const curveView:KernelReadProjectionV2={
      documentId:"d",revision:3,undoDepth:1,redoDepth:0,unavailable:[],caches:[],
      curveCaches:[
        {representation:"nurbs_polyline",entityId:"rect1",placement:id,positions:[[0,0,5],[4,0,5],[4,2,5],[0,2,5],[0,0,5]]},
        {representation:"nurbs_polyline",entityId:"lpoly",placement:id,positions:[[10,0,3],[14,0,3],[14,3,3]]},
        {representation:"nurbs_polyline",entityId:"smooth",placement:id,positions:smoothPositions},
      ],
    };
    const {points}=collect(curveView);
    const ends=points.filter(p=>p.kind==="End").map(p=>p.point);
    const mids=points.filter(p=>p.kind==="Mid").map(p=>p.point);
    // Rectangle: 4 corners + 4 midpoints.
    expect(ends).toContainEqual([0,0,5]);
    expect(ends).toContainEqual([4,0,5]);
    expect(ends).toContainEqual([4,2,5]);
    expect(ends).toContainEqual([0,2,5]);
    expect(mids).toContainEqual([2,0,5]);
    expect(mids).toContainEqual([4,1,5]);
    expect(mids).toContainEqual([2,2,5]);
    expect(mids).toContainEqual([0,1,5]);
    // Open L-polyline: 3 ends (including interior corner) + 2 midpoints.
    expect(ends).toContainEqual([10,0,3]);
    expect(ends).toContainEqual([14,0,3]);
    expect(ends).toContainEqual([14,3,3]);
    expect(mids).toContainEqual([12,0,3]);
    expect(mids).toContainEqual([14,1.5,3]);
    // Smooth curve: ONLY start and end (no fake interior End or Mid snaps).
    expect(ends).toHaveLength(9);
    expect(mids).toHaveLength(6);
  });
});

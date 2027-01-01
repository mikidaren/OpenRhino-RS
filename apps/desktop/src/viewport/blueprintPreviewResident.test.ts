import * as T from "three";
import {describe,expect,it,vi} from "vitest";
import type {EvaluationResult,TriMeshData} from "../types/blueprint";
import {CurveDisplayPrefix} from "./curveDisplayPrefix";
import {ExactMeshPass} from "./exactMeshPass";
import {idleCurveSelectionStamp} from "./idleCurveSelection";
import {selectionUpdater,type MeshRecord} from "./materials";
import {MultiViewModel} from "./multiViewModel";
import {createRectangleRegionPickReceipts} from "./rectangleRegionPickReceipt";
import {syncModelGeometry} from "./sceneSync";

const ref=<T,>(current:T)=>({current});
const mesh=(id:string,z=0):TriMeshData=>({id,name:id,layer:"Default",color:[100,120,170],
  positions:[[0,0,z],[1,0,z],[0,1,z]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,z],[1,0,z],[1,0,z],[0,1,z],[0,1,z],[0,0,z]]});
const result=(meshes:TriMeshData[],complete=true):EvaluationResult=>({
  meshes,curves:[],diagnostics:[],timings:[],total_duration_ms:0,freecad_sync_requested:false,
  exactBlueprint:{complete,pins:[],visuals:meshes.map(m=>({entityId:m.id,node:"roof",port:"geometry"}))}
});
function harness(){
  const model=new MultiViewModel(),records=ref<MeshRecord[]>([]),rectangle=ref(createRectangleRegionPickReceipts<T.Mesh>());
  const ctx={
    modelRef:ref(model),extraMeshes:[] as TriMeshData[],extraCurves:[],hiddenMeshIds:[] as string[],hiddenCurveIds:[],
    lockedMeshIds:[] as string[],lockedCurveIds:[],dimmedMeshIds:[] as string[],displayMode:"shaded",
    curveDisplay:new CurveDisplayPrefix(),exactMeshPass:new ExactMeshPass(),
    staticOrbitKey:ref(undefined),subObjectDragRef:ref({edit:null}),faceMask:ref(null),
    gumballDraggingRef:ref(false),gumballSnapshotRef:ref(null),optionsRef:ref({displayOverrides:{edgeOpacity:.85,showEdges:true}}),
    archPropsMapRef:ref({} as Record<string,object>),recordsRef:records,rectangleHitReceipts:rectangle,denseOrbit:ref(null),
    previewOrbit:ref(null),idleMeshIds:ref(undefined),sunOrbitModel:ref(false),
    curveRecordsRef:ref([]),pickCurvesRef:ref([]),appliedIdleCurveSelection:ref(null),
    updateMeshSelection:ref(null),updateCurveSelection:ref(null),selectedRef:ref([]),selectedCurveRef:ref([]),
    selectionUpdater,idleCurveSelectionStamp,applyClippingToModel:()=>{},
  };
  return {ctx,model,records,rectangle,sync:(rows:TriMeshData[],complete=true)=>{
    ctx.lockedMeshIds=rows.map(m=>m.id);
    syncModelGeometry({...ctx,result:result(rows,complete)});
    return records.current.slice();
  }};
}
describe("native Blueprint resident reuse",()=>{
  it("retains unchanged ordered prefixes and reuses all unchanged GPU buffers past a dirty row",()=>{
    const h=harness(),a=mesh("a"),b=mesh("b"),c=mesh("c"),d=mesh("d"),fresh=mesh("e"),rows=[a,b,c,d];
    const first=h.sync(rows), disposes=first.map(r=>[vi.spyOn(r.object.geometry,"dispose"),vi.spyOn(r.displayEdge!.geometry,"dispose")]);
    const replacement=mesh("b",1);
    const next=h.sync([a,replacement,d,c,fresh]);
    expect(next[0].object).toBe(first[0].object);
    expect(next[0].displayEdge).toBe(first[0].displayEdge);
    for(const [now,old] of [[2,3],[3,2]]){
      expect(next[now].object).not.toBe(first[old].object);
      expect(next[now].object.geometry).toBe(first[old].object.geometry);
      expect(next[now].displayEdge!.geometry).toBe(first[old].displayEdge!.geometry);
      expect(next[now].object.userData.meshIndex).toBe(now);
    }
    expect(next[1].object.geometry).not.toBe(first[1].object.geometry);
    expect(disposes.map(pair=>pair.map(spy=>spy.mock.calls.length))).toEqual([[0,0],[1,1],[0,0],[0,0]]);
    expect(next.map(r=>(r.object.material as T.Material).id)).toEqual(next.map(r=>(r.object.material as T.Material).id).sort((a,b)=>a-b));
    expect(next.map(r=>r.displayEdge!.id)).toEqual(next.map(r=>r.displayEdge!.id).sort((a,b)=>a-b));
    expect(h.rectangle.current.front([{object:next[2].object,faceIndex:0}],id=>[a,replacement,d,c,fresh].find(m=>m.id===id),()=>true)).toEqual({kind:"denied"});
    h.sync([a,replacement,d,fresh]);
    expect(disposes[2].map(spy=>spy.mock.calls.length)).toEqual([1,1]);
  });
  it("rebuilds changed appearance and invalidates removed or no-longer-certified preview owners",()=>{
    const h=harness(),a=mesh("a"),b=mesh("b");
    const first=h.sync([a,b]);
    const before=vi.spyOn(first[0].object.geometry,"dispose");
    h.ctx.optionsRef.current={displayOverrides:{edgeOpacity:.25,showEdges:true}};
    const next=h.sync([a,b]);
    expect(next[0].object).not.toBe(first[0].object);
    expect((next[0].displayEdge!.material as T.LineBasicMaterial).opacity).toBe(.25);
    expect(next[0].object.geometry).toBe(first[0].object.geometry);
    expect(before).not.toHaveBeenCalled();
    const edgeDispose=vi.spyOn(next[0].displayEdge!.geometry,"dispose");
    h.ctx.optionsRef.current={displayOverrides:{edgeOpacity:.25,showEdges:false}};
    const noEdge=h.sync([a,b]);
    expect(noEdge[0].object.geometry).toBe(first[0].object.geometry);
    expect(noEdge[0].displayEdge).toBeUndefined();
    expect(edgeDispose).toHaveBeenCalledTimes(1);
    const restored=h.sync([a,b],false);
    expect(restored[0].object.geometry).not.toBe(first[0].object.geometry);
    expect(before).toHaveBeenCalledTimes(1);
  });
  it("keeps current source geometry after hide/show, same-ID replacement, and ordinary CAD coexistence",()=>{
    const h=harness(),a=mesh("a"),b=mesh("b"),cad=mesh("ordinary-cad");
    h.ctx.extraMeshes=[cad];
    const first=h.sync([a,b]);
    const hiddenDispose=vi.spyOn(first[0].object.geometry,"dispose");
    const ordinaryDispose=vi.spyOn(first[2].object.geometry,"dispose");
    h.ctx.hiddenMeshIds=[a.id];
    const hidden=h.sync([a,b]);
    expect(hidden.map(r=>r.id)).toEqual([b.id,cad.id]);
    expect(hidden[0].object.geometry).toBe(first[1].object.geometry);
    expect(hidden[1].object.geometry).not.toBe(first[2].object.geometry);
    expect(hiddenDispose).toHaveBeenCalledTimes(1);
    expect(ordinaryDispose).toHaveBeenCalledTimes(1);
    h.ctx.hiddenMeshIds=[];
    const shown=h.sync([a,b]);
    expect(shown[0].object.geometry).not.toBe(first[0].object.geometry);
    const sameId=mesh(b.id,3);
    const next=h.sync([a,sameId]);
    expect(next[1].object.geometry).not.toBe(shown[1].object.geometry);
    expect(next[1].object.geometry.getAttribute("position").getZ(0)).toBe(3);
    expect(h.rectangle.current.front([{object:next[1].object,faceIndex:0}],id=>id===b.id?sameId:a,()=>false))
      .toEqual({kind:"bound",source:sameId,triangle:0});
  });
});

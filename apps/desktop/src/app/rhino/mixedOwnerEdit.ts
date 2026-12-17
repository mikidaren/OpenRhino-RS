import type {CurveData,SubObjectSelection,TriMeshData} from "../../types/blueprint";
import type {DocumentStore} from "../documentStore";
import type {DocSnapshot,LayerState} from "../types";

type WorldDelta=readonly [number,number,number];
type Component=Pick<SubObjectSelection,"kind"|"meshId"|"triangleIndices"|"controlComponent"|"chainSeed">;
type MoveDelete="move"|"delete";
type Patch=Pick<DocSnapshot,"sceneMeshes"|"sceneCurves"|"selectedMeshIds"|"selectedCurveIds"> & Partial<Pick<DocSnapshot,"deletedMeshIds">>;
export type MixedEditScope=Readonly<{
  scene:ReturnType<DocumentStore<unknown>["getSnapshot"]>;
  session:object;revision:number;marker:number;viewport:number;
  // Live UI references; a selection-only change does not always touch the Store.
  meshIds:readonly string[];curveIds:readonly string[];
  component:Component|null;otherSelection:boolean;
  busy:boolean;unsupportedOwnerContext:boolean;
  lockedIds:ReadonlySet<string>;previewIds:ReadonlySet<string>;layers:readonly LayerState[];
}>;
type BlockedReason="busy"|"component"|"mixed-ownership"|"invalid-owner"|"unavailable"|"exact-batch";
type Route={kind:"unchanged"}|{kind:"empty"}|{kind:"blocked";reason:BlockedReason}|
  {kind:"exact";shellId:string}|{kind:"exact-face";shellId:string;faceId:string}|
  {kind:"ordinary";meshes:readonly TriMeshData[];curves:readonly CurveData[]};

const stop=(reason:BlockedReason)=>({kind:"blocked",reason} as const);
const unique=(ids:readonly string[])=>ids.every(Boolean)&&new Set(ids).size===ids.length;

function classify(s:MixedEditScope):Route {
  const {scene,meshIds,curveIds,component}=s,registry=scene.exactRegistry;
  if(registry?.scope!=="mixed")return {kind:"unchanged"};
  if(s.busy)return stop("busy");
  if(s.otherSelection||s.unsupportedOwnerContext)return stop("unavailable");
  if(!unique([...meshIds,...curveIds]))return stop("invalid-owner");
  if(!meshIds.length&&!curveIds.length&&!component)return {kind:"empty"};
  const meshes=new Map<string,TriMeshData>(),curves=new Map<string,CurveData>();
  let paired=0;
  for(const m of scene.sceneMeshes){
    if(!m.id||meshes.has(m.id))return stop("invalid-owner");
    meshes.set(m.id,m);
    const owned=registry.get(m.id);
    if(!owned)continue;
    if(owned.archive.version!=="canonical"||m.bakeSource||owned.triangleFaceIds.length*3!==m.indices.length)
      return stop("invalid-owner");
    paired++;
  }
  for(const c of scene.sceneCurves){
    if(!c.id)continue;
    if(meshes.has(c.id)||curves.has(c.id))return stop("invalid-owner");
    curves.set(c.id,c);
  }
  if(paired!==registry.size)return stop("invalid-owner");
  const available=(o:TriMeshData|CurveData|undefined,curve:boolean)=>{
    if(!o?.id||o.bakeSource||s.lockedIds.has(o.id)||s.previewIds.has(o.id)||scene.deletedMeshIds.includes(o.id)||
        (curve?scene.hiddenCurveIds:scene.hiddenMeshIds).includes(o.id))return false;
    const all=s.layers.filter(l=>l.name===(o.layer||"Default"));
    return all.length===1&&![all[0]!.layerLocked,all[0]!.layerHidden].some(m=>m?.[curve?"curveIds":"meshIds"].includes(o.id!));
  };
  if(component){
    if(meshIds.length||curveIds.length||component.kind!=="face"||component.controlComponent||component.chainSeed)
      return stop("component");
    const {meshId,triangleIndices}=component, owner=registry.get(meshId);
    if(!owner||!available(meshes.get(meshId),false))return stop("component");
    const ids=triangleIndices.map(i=>Number.isSafeInteger(i)&&i>=0?owner.triangleFaceIds[i]:undefined);
    const [faceId]=ids;
    if(!faceId||new Set(triangleIndices).size!==triangleIndices.length||ids.some(id=>id!==faceId))return stop("component");
    // This classification cannot authorize whole-solid Move/Delete.
    return {kind:"exact-face",shellId:meshId,faceId};
  }
  if(meshIds.some(id=>!available(meshes.get(id),false))||curveIds.some(id=>!available(curves.get(id),true)))
    return stop("unavailable");
  const canonical=meshIds.filter(id=>!!registry.get(id));
  if(canonical.length){
    if(canonical.length!==meshIds.length||curveIds.length)return stop("mixed-ownership");
    if(canonical.length!==1)return stop("exact-batch");
    return {kind:"exact",shellId:canonical[0]!};
  }
  return {kind:"ordinary",meshes:meshIds.map(id=>meshes.get(id)!),curves:curveIds.map(id=>curves.get(id)!)};
}

function shifted<T extends readonly [number,number,number]>(points:readonly T[],delta:WorldDelta) {
  const next=points.map(([x,y,z])=>[x+delta[0],y+delta[1],z+delta[2]] as [number,number,number]);
  return next.every(p=>p.every(Number.isFinite))?next:undefined;
}
const moves=(old:readonly WorldDelta[],next:readonly WorldDelta[])=>
  next.some((p,i)=>p.some((v,k)=>v!==old[i]![k]));
const same=<T,>(expected:readonly T[],live:readonly T[])=>expected.length===live.length&&expected.every((o,i)=>o===live[i]);

/** Only admitted ordinary objects can stage a patch. Host must call stage
 * immediately before its existing synchronous publish/Undo transaction,
 * not pass the selected IDs back to a generic legacy command dispatcher. */
export function admitMixedOwnerEdit(start:MixedEditScope,command:MoveDelete){
  const route=classify(start);
  if(route.kind!=="ordinary")return route;
  const meshIds=[...start.meshIds],curveIds=[...start.curveIds];
  return {
    kind:"ordinary" as const,
    stage(live:MixedEditScope,delta?:WorldDelta):Patch|undefined{
      if(live.scene!==start.scene||live.session!==start.session||live.revision!==start.revision||
          live.marker!==start.marker||live.viewport!==start.viewport||
          live.meshIds!==start.meshIds||live.curveIds!==start.curveIds||
          !same(meshIds,live.meshIds)||!same(curveIds,live.curveIds))return;
      const target=classify(live);
      if(target.kind!=="ordinary"||!same(target.meshes,route.meshes)||!same(target.curves,route.curves))return;
      const {scene}=live;
      const meshes=new Set(target.meshes),curves=new Set(target.curves);
      if(command==="delete"){
        if(delta!==undefined)return;
        return {
          sceneMeshes:meshes.size?scene.sceneMeshes.filter(m=>!meshes.has(m)):scene.sceneMeshes,
          sceneCurves:curves.size?scene.sceneCurves.filter(c=>!curves.has(c)):scene.sceneCurves,
          deletedMeshIds:meshes.size?[...scene.deletedMeshIds,...meshIds]:scene.deletedMeshIds,
          selectedMeshIds:[],selectedCurveIds:[],
        };
      }
      if(!delta||delta.length!==3||!delta.every(Number.isFinite)||!delta.some(n=>n!==0))return;
      const movedMeshes=new Map<TriMeshData,TriMeshData>(),movedCurves=new Map<CurveData,CurveData>();
      for(const m of meshes){
        const positions=shifted(m.positions,delta),edges=shifted(m.edges,delta);
        if(!positions||!edges||!moves(m.positions,positions))return;
        movedMeshes.set(m,{...structuredClone(m),positions,edges});
      }
      for(const c of curves){
        const old=c.points.map(p=>[p.x,p.y,p.z] as const), positions=shifted(old,delta);
        if(!positions||!moves(old,positions))return;
        movedCurves.set(c,{...structuredClone(c),points:positions.map(([x,y,z])=>({x,y,z}))});
      }
      return {
        sceneMeshes:meshes.size?scene.sceneMeshes.map(m=>movedMeshes.get(m)??m):scene.sceneMeshes,
        sceneCurves:curves.size?scene.sceneCurves.map(c=>movedCurves.get(c)??c):scene.sceneCurves,
        selectedMeshIds:[...meshIds],selectedCurveIds:[...curveIds],
      };
    },
  };
}

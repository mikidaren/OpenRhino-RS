import type {TriMeshData,Vec3} from "../../types/blueprint";
import type {Tomo3DProjectState} from "../../core/projectIO";
import {readySketchRectangleProjectCodec} from "../sketchRectangleProjectCodec";
import {partitionRectangleInset} from "../../core/geometry/rectangleInset";
import {rectangleInsetGeometry} from "../../core/geometry/rectangleInsetPull";
import type {DocumentStore} from "../documentStore";
import type {DocSnapshot} from "../types";
import {
  buildSketchRectangleMesh,decodeSketchRectangleOwners,encodeSketchRectangleOwners,sketchRectangleRegionAt,
  type SketchRectangleOwner,sketchRectangleOwnerFormat,
} from "../sketchRectangleOwners";
export interface RectangleRegionTarget<Owner> {
  /** Immutable current authority object, not a newly built adapter record. */
  owner: Owner;
  meshId: string;
  corners: readonly Vec3[];
  inset?: number;
  height?: number;
  sourceRegionId: string;
  centerRegionId?: string;
  /** Set by the host from the same current mesh, layer and document revision. */
  editable: boolean;
}
export type RectangleRegionEdit<Owner> = { operation: "offset" | "centerPull"; owner: Owner; meshId: string; inset: number; height: number; geometry: NonNullable<ReturnType<typeof rectangleInsetGeometry>> };

type Scene=ReturnType<DocumentStore<unknown>["getSnapshot"]>;
interface Host<E> {
  store:DocumentStore<E>;
  enabled():boolean;
  editable(source:TriMeshData):boolean;
  allocateId():string;
  /** Uses the same full metadata as product Save. */
  project(meshes:TriMeshData[]):Tomo3DProjectState;
  capture():E;
  publish(patch:Partial<DocSnapshot>,next:Scene):void;
}
function pair(scene:Scene,meshId:string) {
  const owner=scene.sketchRectangleOwners.find(o=>o.meshId===meshId),mesh=scene.sceneMeshes.find(m=>m.id===meshId);
  return owner&&mesh?{owner,mesh}:undefined;
}
function validScene(scene:Scene){return !scene.exactRegistry&&!scene.cadLineReferences.length;}

/** Known owners never fall back to the generic coplanar flood. */
export function pickSketchRectangleRegion(scene:Scene,mesh:TriMeshData,triangle:number) {
  const p=pair(scene,mesh.id);
  if(!p)return {kind:"ordinary"} as const;
  if(p.mesh!==mesh)return {kind:"denied"} as const;
  const id=sketchRectangleRegionAt(p.owner,p.mesh,triangle);
  if(!id)return {kind:"denied"} as const;
  if(p.owner.divider)return {kind:"denied"} as const; // V3 only through its region editor.
  if(!p.owner.inset)return {kind:"source",id} as const;
  if(id===p.owner.inset.regionId)return {kind:"center",id} as const;
  if(id===p.owner.outer.regionId)return {kind:"ring",id} as const;
  return {kind:"wall",id} as const;
}

export function createSketchRectangleRegionStore<E>(host:Host<E>) {
  const {store}=host;
  const key=()=>({scene:store.getSnapshot(),session:store.session,revision:store.revision,marker:store.marker});
  const unchanged=(old:ReturnType<typeof key>)=>host.enabled()&&old.scene===store.getSnapshot()&&
    old.session===store.session&&old.revision===store.revision&&old.marker===store.marker;
  const four=()=>[host.allocateId(),host.allocateId(),host.allocateId(),host.allocateId()] as const;
  function target(meshId:string):RectangleRegionTarget<SketchRectangleOwner>|undefined {
    const scene=store.getSnapshot(),p=pair(scene,meshId);
    if(!p||!host.enabled()||!validScene(scene))return;
    return {owner:p.owner,meshId,editable:host.editable(p.mesh),sourceRegionId:p.owner.outer.regionId,
      corners:p.owner.outer.boundary.corners.map(([x,y,z])=>({x,y,z})),
      inset:p.owner.inset?.distance,height:p.owner.lift?.height,centerRegionId:p.owner.inset?.regionId};
  }
  function commitPair(old:ReturnType<typeof key>,shape:SketchRectangleOwner,source:TriMeshData,mint=false) {
    let patch:Partial<DocSnapshot>;
    try {
      if(!unchanged(old)||!validScene(old.scene))return false;
      const prior=old.scene.sketchRectangleOwners;
      const staged=mint?[...prior,shape]:prior.map(o=>o.meshId===shape.meshId?shape:o);
      const owners=decodeSketchRectangleOwners({format:sketchRectangleOwnerFormat(staged),owners:staged});
      const owner=owners.find(o=>o.meshId===source.id);
      if(!owner)return false;
      const mesh=buildSketchRectangleMesh(owner,source);
      const sceneMeshes=mint?[...old.scene.sceneMeshes,mesh]:old.scene.sceneMeshes.map(m=>m===source?mesh:m);
      const codec=readySketchRectangleProjectCodec();
      if(!codec)return false;
      const wire=codec.serializeSketchRectangleProject(host.project(sceneMeshes),owners);
      const opened=codec.deserializeSketchRectangleProject(wire);
      if(!opened.ok||JSON.stringify(encodeSketchRectangleOwners(opened.owners))!==
        JSON.stringify(encodeSketchRectangleOwners(owners))||!unchanged(old))return false;
      patch={sceneMeshes,sketchRectangleOwners:owners,selectedMeshIds:[source.id],selectedCurveIds:[]};
    } catch {return false;}
    return store.commit(patch,host.capture,next=>host.publish(patch,next),"record");
  }
  function mint(corners:readonly Vec3[],source:TriMeshData) {
    const old=key();
    if(!unchanged(old)||!validScene(old.scene)||corners.length!==4||old.scene.sceneMeshes.some(m=>m.id===source.id))return false;
    const [a,b,c,d]=corners;
    const pt=({x,y,z}:Vec3):[number,number,number]=>[x,y,z];
    return commitPair(old,{meshId:source.id,outer:{regionId:host.allocateId(),boundary:{
      corners:[pt(a),pt(b),pt(c),pt(d)],edgeIds:four(),
    }}},source,true);
  }
  const commit=(edit:RectangleRegionEdit<SketchRectangleOwner>)=>{
    const old=key(),p=pair(old.scene,edit.meshId);
    if(!p||p.owner!==edit.owner||!host.editable(p.mesh))return false;
    const points=p.owner.outer.boundary.corners.map(([x,y,z])=>({x,y,z}));
    let next:SketchRectangleOwner;
    if(edit.operation==="offset") {
      if(p.owner.inset||p.owner.lift||edit.height!==0)return false;
      const partition=partitionRectangleInset(points,edit.inset);
      if(!partition)return false;
      next={...p.owner,inset:{distance:edit.inset,regionId:host.allocateId(),
        boundary:{corners:partition.inner,edgeIds:four()}}};
    } else {
      if(!p.owner.inset||p.owner.lift||edit.height===0||edit.inset!==p.owner.inset.distance)return false;
      const geometry=rectangleInsetGeometry(points,edit.inset,edit.height);
      if(!geometry)return false;
      next={...p.owner,lift:{height:edit.height,top:{corners:geometry.centerBoundary,edgeIds:four()},
        wallRegionIds:four(),riserEdgeIds:four()}};
    }
    return commitPair(old,next,p.mesh);
  };
  return {mint,target,commit};
}

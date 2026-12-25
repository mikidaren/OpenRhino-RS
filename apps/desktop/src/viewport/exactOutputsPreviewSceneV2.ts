import {boundOffsetBaseMatchesV2} from "../app/boundOffsetBindingV2";
import * as THREE from "three";
import type {ExactPreviewOutputsLeaseV2} from "../app/exactAuthoringV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {buildKernelViewportResidentV2} from "../app/kernelViewportV2";

export type OutputDisplayScopeV2 =
  | Readonly<{lease:ExactPreviewOutputsLeaseV2;layerRead?:never}>
  | Readonly<{lease?:never;layerRead:Pick<ExactPreviewOutputsLeaseV2,"documentId"|"revision"|"outputs">}>;
type OutputDrawingV2=Readonly<{
  projection:KernelReadProjectionV2;
  /** Optional renderer for native bodies whose full curved wire as well as surface must paint. */
  certifiedBody?:Readonly<{mount(scene:THREE.Scene,camera:THREE.Camera|undefined,surface:THREE.Material,wire:THREE.Material,invalidate:()=>void):boolean;unmount():void}>;
  rendered(ids:readonly string[],projection:KernelReadProjectionV2):void;
}>;
/** Existing Array/Offset consumers always own a genuine native commit token. */
export type ExactOutputsPreviewV2=OutputDrawingV2 & Extract<OutputDisplayScopeV2,{lease:ExactPreviewOutputsLeaseV2}>;
/** Only presentation can also receive an already-retired authored-layer peek. */
export type ExactOutputPresentationV2=OutputDrawingV2 & OutputDisplayScopeV2;
type Draw=Readonly<{id:string;root:THREE.Object3D;drawable:THREE.Object3D;dispose():void}>;

/** Listen only to real onscreen draws, never picking/target passes. All
 * expected outputs must draw before the live mount acknowledges the lease. */
function watchDraws(draws:readonly Draw[],rendered:(ids:readonly string[])=>void){
  const missing=new Set(draws.map(d=>d.id));
  let live=true;
  for(const {id,drawable} of draws){
    drawable.onAfterRender=(renderer)=>{
      if(!live||renderer.getRenderTarget()||renderer.getContext().isContextLost()||!missing.delete(id))return;
      drawable.onAfterRender=()=>{};
      if(!missing.size)queueMicrotask(()=>{
        if(live)rendered(Object.freeze(draws.map(d=>d.id)));
      });
    };
  }
  return ()=>{
    live=false;
    for(const {drawable} of draws)drawable.onAfterRender=()=>{};
  };
}

/** Draw only complete, detached exact outputs. No resident belongs to the
 * committed pick set. Geometry-only output preview supports new loose
 * entities, not deletions, replacement masks, or new block occurrences. */
export function mountExactOutputsPreviewV2(scene:THREE.Scene|null,committed:KernelReadProjectionV2|undefined,
    overlay:ExactOutputPresentationV2|undefined,invalidate:()=>void){
  if(!scene||!committed||!overlay)return;
  const {lease,projection}=overlay,{documentId,revision,outputs}=lease??overlay.layerRead;
  if(lease?.boundOffset&&!boundOffsetBaseMatchesV2(committed,lease.boundOffset))return;
  if(committed.documentId!==documentId||committed.revision!==revision||
     projection.documentId!==documentId||projection.revision!==revision||projection.unavailable.length||
     projection.documentGraph||!outputs.length)return;
  const bodyById=new Map(projection.caches.map(c=>[c.bodyId,c]));
  const curveById=new Map(projection.curveCaches?.map(c=>[c.entityId,c]));
  const pointById=new Map(projection.pointCaches?.map(p=>[p.entityId,p]));
  if(pointById.size!==(projection.pointCaches?.length??0)||bodyById.size!==projection.caches.length||curveById.size!==(projection.curveCaches?.length??0)||
     bodyById.size+curveById.size+pointById.size!==outputs.length||new Set(outputs.map(o=>o.id)).size!==outputs.length)return;
  const occupied=new Set([...committed.caches.map(c=>c.bodyId),
    ...(committed.curveCaches?.map(c=>c.entityId)??[]),
    ...(committed.pointCaches?.map(p=>p.entityId)??[]),...committed.unavailable.map(c=>c.entityId)]);
  if(outputs.some(({id,kind})=>occupied.has(id)||(kind==="body"?!bodyById.has(id):kind==="curve"?!curveById.has(id):!pointById.has(id))))return;

  const surface=new THREE.MeshStandardMaterial({color:0x1e90ff,transparent:true,opacity:0.68,depthWrite:false,
    polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
  const wire=new THREE.LineBasicMaterial({color:0x8ff6ff});
  if(overlay.certifiedBody){
    if(outputs.length!==1||outputs[0].kind!=="body"||!overlay.certifiedBody.mount(scene,undefined,surface,wire,invalidate)){
      surface.dispose();wire.dispose();return;
    }
    return ()=>{overlay.certifiedBody!.unmount();surface.dispose();wire.dispose();};
  }
  const dots=pointById.size?{
    geometry:new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([0,0,0],3)),
    material:new THREE.PointsMaterial({color:wire.color,size:7,sizeAttenuation:false,depthWrite:false}),
  }:undefined;
  const draws:Draw[]=[];
  const dispose=()=>{
    for(const draw of draws)draw.dispose();
    surface.dispose();wire.dispose();dots?.geometry.dispose();dots?.material.dispose();
  };
  for(const {id,kind} of outputs){
    if(kind==="body"){
      const resident=buildKernelViewportResidentV2(bodyById.get(id)!,surface,wire);
      if(!resident){dispose();return;}
      draws.push({id,root:resident.root,drawable:resident.surface,dispose:resident.dispose});
    }else if(kind==="point"&&dots){
      const {point:{x,y,z}}=pointById.get(id)!;
      if([x,y,z].some(n=>!Number.isFinite(Math.fround(n)))){dispose();return;}
      const point=new THREE.Points(dots.geometry,dots.material);
      point.position.set(x,y,z);
      point.raycast=()=>{};
      draws.push({id,root:point,drawable:point,dispose(){point.removeFromParent();}});
    }else{
      const cache=curveById.get(id)!;
      const positions=new Float32Array(cache.positions.length*3);
      for(let i=0;i<cache.positions.length;i++)positions.set(cache.positions[i],i*3);
      if(cache.positions.length<2||positions.some(n=>!Number.isFinite(n))){dispose();return;}
      const geometry=new THREE.BufferGeometry().setAttribute("position",new THREE.BufferAttribute(positions,3));
      const curve=cache.representation==="line"?new THREE.LineSegments(geometry,wire):new THREE.Line(geometry,wire);
      const {origin}=cache.placement; // The native curve display chart is world-aligned.
      curve.position.set(origin.x,origin.y,origin.z);
      draws.push({id,root:curve,drawable:curve,dispose(){curve.removeFromParent();geometry.dispose();}});
    }
  }
  const group=new THREE.Group();
  group.add(...draws.map(d=>d.root));
  const unwatch=watchDraws(draws,ids=>overlay.rendered(ids,projection));
  scene.add(group);
  invalidate();
  return ()=>{unwatch();group.removeFromParent();dispose();invalidate();};
}

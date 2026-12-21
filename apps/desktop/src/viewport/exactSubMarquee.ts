import * as THREE from "three";
import type {KernelViewportV2Binding} from "./kernelReadDisplay";
import type {KernelDisplayPickV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {marqueeRectFromState,segmentIntersectsMarquee,type MarqueeState} from "./marqueeSelect";
import {marqueeProjection,triangleCrossesFrustum} from "./marqueeMesh";
import type {PaneRect} from "./osnap";

type Resident={surface:THREE.Mesh;wire:THREE.LineSegments;cache:KernelRenderCacheV2};

/** Window means all the display primitives belonging to an authored ID; crossing means any.
 * Geometry and native placement come from the visible resident, edit receipts only from its binding. */
export function collectExactSubMarquee(binding:KernelViewportV2Binding,residents:Iterable<Resident>,area:MarqueeState,
    camera:THREE.Camera,pane:PaneRect,allow:(id:string)=>boolean,visible:(o:THREE.Object3D)=>boolean):KernelDisplayPickV2[]{
  const hits:KernelDisplayPickV2[]=[],rect=marqueeRectFromState(area);
  camera.updateWorldMatrix(true,false);
  const projection=marqueeProjection(camera,pane,{...rect,left:Math.max(rect.left,pane.left),right:Math.min(rect.right,pane.left+pane.width),
    top:Math.max(rect.top,pane.top),bottom:Math.min(rect.bottom,pane.top+pane.height)});
  if(!projection)return hits;
  const volume=new THREE.Frustum(),matrix=new THREE.Matrix4(),a=new THREE.Vector3(),b=new THREE.Vector3(),c=new THREE.Vector3();
  for(const {surface,wire,cache} of residents){
    if(!allow(cache.bodyId))continue;
    for(const kind of ["face","edge"] as const){
      const isFace=kind==="face",object=isFace?surface:wire;
      if(!visible(object))continue;
      object.updateWorldMatrix(true,false);
      volume.setFromProjectionMatrix(matrix.multiplyMatrices(projection,object.matrixWorld));
      const geometry=object.geometry,position=geometry.getAttribute("position"),index=geometry.index;
      if(!position)continue;
      const per=isFace?3:2,ids=isFace?cache.triangleFaceIds:cache.edgeSegmentIds;
      if(ids.length*per!==(index?.count??position.count))continue;
      const load=(out:THREE.Vector3,i:number)=>out.fromBufferAttribute(position,index?index.getX(i):i);
      const groups=new Map<string,{ordinal:number;hit:boolean}>();
      for(let i=0;i<ids.length;i++){
        const id=ids[i];if(!id)continue;
        const old=groups.get(id);
        if(old&&old.hit!==rect.windowSelect)continue;
        load(a,per*i);load(b,per*i+1);if(isFace)load(c,per*i+2);
        const hit=rect.windowSelect?volume.containsPoint(a)&&volume.containsPoint(b)&&(!isFace||volume.containsPoint(c)):
          isFace?triangleCrossesFrustum(a,b,c,volume.planes):segmentIntersectsMarquee(a,b,volume);
        groups.set(id,{ordinal:old?.ordinal??i,hit});
      }
      for(const {ordinal,hit} of groups.values())if(hit){
        const pick=binding.resolve(cache,kind,ordinal);
        if(pick)hits.push(pick);
      }
    }
  }
  return hits;
}

import * as THREE from "three";
import {nativeDocumentDisplayV2} from "./nativeDocumentDisplayV2";
import {buildKernelViewportResidentV2} from "../app/kernelViewportV2";
import {computeMarqueeCurveSelection,marqueeRectFromState,type MarqueeState} from "./marqueeSelect";
import {meshMarqueeTest} from "./marqueeMesh";
import type {PaneRect} from "./osnap";
import type {PointerFlowHost} from "./viewportPointerPorts";
import type {NativeBatchGhostV2} from "./nativeBatchGhostV2";
import {selectedReviewRoot,type NativeAppendReview,type ReviewRoot} from "../app/nativeTomoAiRootReview";

/** Detached ray index owned by a review token. No object names, live modeling
 * selection, authoring meshes, or committed graph are read or updated. */
export function createNativeReviewPickIndex(ghost:NativeBatchGhostV2,review:NativeAppendReview){
  const surface=new THREE.MeshStandardMaterial({side:THREE.DoubleSide}),wire=new THREE.LineBasicMaterial(),dot=new THREE.PointsMaterial();
  const cleanup:(()=>void)[]=[()=>surface.dispose(),()=>wire.dispose(),()=>dot.dispose()];
  const meshes:{id:string;object:THREE.Mesh;box:THREE.Box3}[]=[],curves:{id:string;object:THREE.Line|THREE.Points;points:readonly (readonly [number,number,number])[]}[]=[];
  const rows=review.rows.filter(r=>selectedReviewRoot(review.roots,r)),byEntity=new Map(rows.filter(r=>r.kind==="object").map(r=>[r.entityId,r.id]));
  for(const cache of ghost.bodies){const id=byEntity.get(cache.bodyId),r=buildKernelViewportResidentV2(cache,surface,wire);if(!r)continue;cleanup.push(r.dispose);if(!id)continue;r.surface.geometry.computeBoundingBox();meshes.push({id,object:r.surface,box:r.surface.geometry.boundingBox!});}
  for(const c of ghost.curves){const id=byEntity.get(c.entityId);if(!id)continue;const geo=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute(c.positions.flatMap(p=>[...p]),3));const o=c.representation==="line"?new THREE.LineSegments(geo,wire):new THREE.Line(geo,wire),{origin:p,x_axis:x,y_axis:y,normal:z}=c.placement;
    o.matrixAutoUpdate=false;o.matrix.set(x.x,y.x,z.x,p.x,x.y,y.y,z.y,p.y,x.z,y.z,z.z,p.z,0,0,0,1);o.updateMatrixWorld(true);curves.push({id,object:o,points:c.positions});cleanup.push(()=>geo.dispose());}
  for(const p of ghost.points){const id=byEntity.get(p.entityId);if(!id)continue;const geo=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([0,0,0],3)),o=new THREE.Points(geo,dot);o.position.set(p.point.x,p.point.y,p.point.z);o.updateMatrixWorld(true);curves.push({id,object:o,points:[[0,0,0]]});cleanup.push(()=>geo.dispose());}
  const graph=ghost.graph?nativeDocumentDisplayV2(ghost.graph,surface,wire):undefined;
  graph?.root.updateMatrixWorld(true);if(graph)cleanup.push(graph.dispose);
  const loose=[...meshes,...curves],objects=loose.map(row=>row.object);
  const byObject=new Map(loose.map(r=>[r.object as THREE.Object3D,r.id]));
  function rowsFor(ids:readonly string[]):ReviewRoot[]{const wanted=new Set(ids);return rows.filter(r=>wanted.has(r.id));}
  return {
    pick(ray:THREE.Raycaster,camera:THREE.OrthographicCamera|THREE.PerspectiveCamera,radius:number){
      const block=graph?.pickInstance(ray,camera,objects,radius);
      if(block?.pick)return rowsFor([block.pick.instanceId]);
      if(block)return [];
      const line=ray.params.Line.threshold,point=ray.params.Points.threshold;ray.params.Line.threshold=radius;ray.params.Points.threshold=radius;
      try{const hit=ray.intersectObjects(objects,false).find(h=>Math.abs(h.point.clone().project(camera).z)<=1);const id=hit&&byObject.get(hit.object);return id?rowsFor([id]):[];}
      finally{ray.params.Line.threshold=line;ray.params.Points.threshold=point;}
    },
    marquee(area:MarqueeState,camera:THREE.Camera,pane:PaneRect){
      const test=meshMarqueeTest(camera,pane,marqueeRectFromState(area));
      return rowsFor([...meshes.filter(m=>test(m)).map(m=>m.id),...computeMarqueeCurveSelection(curves,area,camera,pane,new Set()),...(graph?.drawingMarquee(area,camera,pane)??[])]);
    },
    dispose(){cleanup.forEach(fn=>fn());}
  };
}
type Active={ghost:NativeBatchGhostV2;review:NativeAppendReview;remove:(rows:readonly ReviewRoot[])=>void;index:ReturnType<typeof createNativeReviewPickIndex>};
let active:Active|undefined;
export function openNativeReviewPicking(ghost:NativeBatchGhostV2,review:NativeAppendReview,remove:Active["remove"]){
  const value={ghost,review,remove,index:createNativeReviewPickIndex(ghost,review)};
  active?.index.dispose();active=value;
  return ()=>{if(active===value){active=undefined;value.index.dispose();}};
}
export function bindNativeReviewPointer(host:PointerFlowHost,wrap:HTMLDivElement){
  let down:{active:Active;id:number;x:number;y:number;pane:NonNullable<ReturnType<PointerFlowHost["paneAtClient"]>>}|undefined;
  const matches=(a:Active)=>{const view=host.exactBinding.current?.view;return view?.documentId===a.ghost.lease.documentId&&view.revision===a.ghost.lease.revision&&!host.sessionRef.current;};
  const relative=(x:number,y:number)=>{const r=wrap.getBoundingClientRect();return [x-r.left,y-r.top] as const;};
  const area=(e:PointerEvent)=>{const [startX,startY]=relative(down!.x,down!.y),[curX,curY]=relative(e.clientX,e.clientY);return {startX,startY,curX,curY};};
  function cancel(){down=undefined;host.setMarquee(null);}
  return {
    down(e:PointerEvent){if(!active||!matches(active)||e.button!==0||e.target!==host.rendererRef.current?.domElement||host.pointerOwner.mode!=="idle")return false;
      const pane=host.paneAtClient(e.clientX,e.clientY);if(!pane)return false;
      down={active,id:e.pointerId,x:e.clientX,y:e.clientY,pane};e.preventDefault();e.stopPropagation();return true;},
    move(e:PointerEvent){if(down?.id!==e.pointerId)return false;if(Math.hypot(e.clientX-down.x,e.clientY-down.y)>4)host.setMarquee(area(e));return true;},
    up(e:PointerEvent,cancelled=false){if(down?.id!==e.pointerId)return false;const d=down,a=area(e);cancel();
      if(cancelled||active!==d.active||!matches(d.active)||host.paneAtClient(e.clientX,e.clientY)!==d.pane)return true;
      const state=host.panesRef.current.get(d.pane);if(!state)return true;
      const {w,h}=host.containerSize(),pane=host.paneRectForPreset(d.pane,w,h),{camera,target}=state;
      const ray=host.modelRayAt(e.clientX,e.clientY,d.pane);if(!ray)return true;
      const radius=8*(camera instanceof THREE.OrthographicCamera?(camera.top-camera.bottom)/camera.zoom:2*camera.position.distanceTo(target)*Math.tan(camera.fov*Math.PI/360)/camera.zoom)/Math.max(1,pane.height);
      const rows=Math.hypot(e.clientX-d.x,e.clientY-d.y)>4?d.active.index.marquee(a,camera,pane):d.active.index.pick(ray,camera,radius);
      if(rows.length)d.active.remove(rows);return true;
    },cancel
  };
}

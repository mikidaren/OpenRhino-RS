import * as THREE from "three";
import {nativeDocumentDisplayV2,type DisplayGraphV2} from "./nativeDocumentDisplayV2";
import {buildKernelViewportResidentV2} from "../app/kernelViewportV2";
import type {KernelCurveRenderCacheV2,KernelPointCacheV2,KernelReadLeaseV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

/** Only already-projected, staged Rust display data. Never a selection or write payload. */
export type NativeBatchGhostV2=Readonly<{pencil?:boolean;lease:KernelReadLeaseV2;bodies:readonly KernelRenderCacheV2[];
  curves:readonly KernelCurveRenderCacheV2[];points:readonly KernelPointCacheV2[];curveSeam?:string;graph?:DisplayGraphV2;rendered?():void}>;

export function createNativeGhostSurfaceV2(){
  // Same construction-guide styling as the existing native solid preview.
  return new THREE.MeshStandardMaterial({color:0x1e90ff,transparent:true,opacity:.68,depthWrite:false,
    side:THREE.DoubleSide,polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
}

export function createNativeGhostWireV2(){
  return new THREE.LineBasicMaterial({color:0x8ff6ff,depthWrite:false});
}

export function mountNativeBatchGhostV2(parent:THREE.Group,ghost:NativeBatchGhostV2,planes:THREE.Plane[]|null,
  borrowedSurface?:THREE.MeshStandardMaterial){
  if(!(ghost.bodies.length+ghost.curves.length+ghost.points.length+(ghost.graph?.instances.length??0)))return;
  const root=new THREE.Group(),cleanup:(()=>void)[]=[];
  root.name="exact-native-batch-preview";
  const surface=borrowedSurface??createNativeGhostSurfaceV2();
  const wire=createNativeGhostWireV2();
  const dot=new THREE.PointsMaterial({color:0x8ff6ff,size:7,sizeAttenuation:false,depthWrite:false});
  let live=true,seen=false;
  let graphDisplay:ReturnType<typeof nativeDocumentDisplayV2>|undefined;
  function clipping(p:THREE.Plane[]|null){for(const material of [surface,wire,dot])material.clippingPlanes=p;graphDisplay?.setClipping(p??[]);}
  clipping(planes);
  function dispose(){
    if(!live)return;
    live=false;graphDisplay?.dispose();root.removeFromParent();for(const fn of cleanup)fn();
    root.clear();if(!borrowedSurface)surface.dispose();wire.dispose();dot.dispose();
  }
  const prepare=(o:THREE.Mesh|THREE.Line|THREE.Points)=>{
    o.raycast=()=>{};
    o.onAfterRender=renderer=>{
      if(!live||seen||renderer.getRenderTarget())return;
      seen=true;queueMicrotask(()=>{if(live)ghost.rendered?.();});
    };
  };
  if(ghost.graph){
    // Staged translucent roots retain their own draw order and paint witnesses.
    graphDisplay=nativeDocumentDisplayV2(ghost.graph,surface,wire,"shaded",undefined,false);
    if(!graphDisplay.complete){dispose();return;}
    graphDisplay.root.traverse(o=>{o.raycast=()=>{};if(o instanceof THREE.Mesh||o instanceof THREE.Line||o instanceof THREE.Points){prepare(o);for(const material of Array.isArray(o.material)?o.material:[o.material]){if("color" in material&&material.color instanceof THREE.Color)material.color.setHex(o instanceof THREE.Mesh?0x1e90ff:0x8ff6ff);material.transparent=true;material.opacity=.68;material.depthWrite=false;}}});
    graphDisplay.setClipping(planes??[]);root.add(graphDisplay.root);
  }
  for(const cache of ghost.bodies){
    const r=buildKernelViewportResidentV2(cache,surface,wire);
    if(!r){dispose();return;}
    r.root.name="preview-body:"+cache.bodyId;prepare(r.surface);prepare(r.wire);
    root.add(r.root);cleanup.push(r.dispose);
  }
  for(const curve of ghost.curves){
    const values=new Float32Array(curve.positions.length*3);
    for(let i=0;i<curve.positions.length;i++){
      values.set(curve.positions[i],i*3);
      if(!Number.isFinite(values[i*3])||!Number.isFinite(values[i*3+1])||!Number.isFinite(values[i*3+2])){dispose();return;}
    }
    const geometry=new THREE.BufferGeometry().setAttribute("position",new THREE.BufferAttribute(values,3));
    const line=curve.representation==="line"?new THREE.LineSegments(geometry,wire):new THREE.Line(geometry,wire);
    const {origin:o,x_axis:x,y_axis:y,normal:z}=curve.placement;
    line.matrixAutoUpdate=false;line.matrix.set(x.x,y.x,z.x,o.x,x.y,y.y,z.y,o.y,x.z,y.z,z.z,o.z,0,0,0,1);
    if(ghost.pencil&&curve.representation==="line"){
      // The endpoints are the actual split positions from the kernel.
      const ends=new THREE.Points(geometry,dot);
      ends.matrixAutoUpdate=false;ends.matrix.copy(line.matrix);
      prepare(ends);root.add(ends);
    }
    line.name="preview-curve:"+curve.entityId;prepare(line);root.add(line);cleanup.push(()=>geometry.dispose());
    if(ghost.curveSeam===curve.entityId&&curve.positions.length){
      const seamGeometry=new THREE.BufferGeometry().setAttribute("position",new THREE.BufferAttribute(values.slice(0,3),3));
      const seam=new THREE.Points(seamGeometry,dot);
      seam.name="preview-seam:"+curve.entityId;seam.matrixAutoUpdate=false;seam.matrix.copy(line.matrix);
      prepare(seam);root.add(seam);cleanup.push(()=>seamGeometry.dispose());
    }
  }
  if(ghost.points.length){
    const geometry=new THREE.BufferGeometry().setAttribute("position",new THREE.Float32BufferAttribute([0,0,0],3));
    cleanup.push(()=>geometry.dispose());
    for(const {entityId,point:{x,y,z}} of ghost.points){
      const p=new THREE.Points(geometry,dot);
      p.name="preview-point:"+entityId;p.position.set(x,y,z);prepare(p);root.add(p);
    }
  }
  parent.add(root);return {dispose,clipping};
}

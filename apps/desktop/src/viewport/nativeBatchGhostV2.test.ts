import * as THREE from "three";
import {describe,expect,it,vi} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {NativeBatchGhostV2} from "./nativeBatchGhostV2";

const p=(x:number,y:number,z:number)=>({x,y,z});
const view:KernelReadProjectionV2={documentId:"doc",revision:4,undoDepth:1,redoDepth:0,caches:[],unavailable:[]};
const placement={origin:p(5,2,0),x_axis:p(0,1,0),y_axis:p(-1,0,0),normal:p(0,0,1)};
const rendered=()=>vi.fn();
const ghost=(paint:()=>void):NativeBatchGhostV2=>({lease:view,rendered:paint,bodies:[{bodyId:"a",placement,
  positions:[[0,0,0],[1,0,0],[0,1,0]],indices:[0,1,2],normals:[[0,0,1],[0,0,1],[0,0,1]],
  triangleFaceIds:["f"],edges:[[0,0,0],[1,0,0]],edgeSegmentIds:["e"]}],
  curves:[{entityId:"c",representation:"line",placement,positions:[[0,0,0],[2,0,0]]}],
  points:[{entityId:"p",point:p(1e9+.125,5,1)}]});
describe("native multi-output overlay",()=>{
  it("presents transformed Rust output without exposing pick, snap, or committed resident geometry",()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);d.setNativeBatchGhost(view,ghost(rendered()));
    const overlay=d.group.getObjectByName("exact-native-batch-preview")!;
    expect(overlay.children.map(c=>c.name)).toEqual(["preview-body:a","preview-curve:c","preview-point:p"]);
    const line=overlay.children[1],point=overlay.children[2];d.group.updateMatrixWorld(true);
    expect(line.localToWorld(new THREE.Vector3(2,0,0)).toArray()).toEqual([5,4,0]);
    expect(point.getWorldPosition(new THREE.Vector3()).toArray()).toEqual([1e9+.125,5,1]);
    const ray=new THREE.Raycaster(new THREE.Vector3(5,2,5),new THREE.Vector3(0,0,-1));
    expect(ray.intersectObject(overlay,true)).toEqual([]);
    expect(d.isExactVisibleV2(view,"a")).toBe(false);expect(d.pointDisplay.object("p")).toBeUndefined();
    expect(d.selectedBodyBoundsV2(view,"a")).toBeNull();expect(view.caches).toEqual([]);
    const material=(line as THREE.Line).material as THREE.Material;
    d.clip([new THREE.Plane(new THREE.Vector3(1,0,0),1)]);expect(material.clippingPlanes).toHaveLength(1);
    const freed=vi.fn();(line as THREE.Line).geometry.addEventListener("dispose",freed);
    d.setNativeBatchGhost(view,{...ghost(rendered()),lease:{...view,revision:3}});
    expect(d.group.getObjectByName(overlay.name)).toBeUndefined();expect(freed).toHaveBeenCalledTimes(1);
    d.dispose();
  });
  it("draws a nonpickable seam marker at the first position of the native curve receipt",()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);
    const curve={entityId:"loop",representation:"nurbs_polyline" as const,placement,
      positions:[[.25,.5,3],[2,0,0],[.25,.5,3]] as const};
    d.setNativeBatchGhost(view,{lease:view,bodies:[],curves:[curve],points:[],curveSeam:curve.entityId});
    const seam=d.group.getObjectByName("preview-seam:loop") as THREE.Points;
    const local=new THREE.Vector3().fromBufferAttribute(seam.geometry.getAttribute("position"),0);
    expect(seam.localToWorld(local).toArray()).toEqual([4.5,2.25,3]);
    const ray=new THREE.Raycaster(new THREE.Vector3(4.5,2.25,5),new THREE.Vector3(0,0,-1));
    expect(ray.intersectObject(seam)).toEqual([]);
    expect(d.pointDisplay.object("loop")).toBeUndefined();
    d.setNativeBatchGhost(view);
    expect(d.group.getObjectByName("preview-seam:loop")).toBeUndefined();
    d.dispose();
  });
  it("retires queued screen acknowledgements with their overlay and never counts scratch rendering",async()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);
    const screen=(r:THREE.Object3D,target:unknown)=>(r.onAfterRender as Function)({getRenderTarget:()=>target});
    const a=rendered(),b=rendered();d.setNativeBatchGhost(view,ghost(a));
    const old=d.group.getObjectByName("preview-curve:c")!;
    screen(old,{});await Promise.resolve();expect(a).not.toHaveBeenCalled();
    screen(old,null);d.setNativeBatchGhost(view,ghost(b));await Promise.resolve();expect(a).not.toHaveBeenCalled();
    const next=d.group.getObjectByName("preview-point:p")!;
    screen(next,null);screen(next,null);await Promise.resolve();expect(b).toHaveBeenCalledTimes(1);
    d.sync(undefined,{...view,revision:5});expect(d.group.getObjectByName("exact-native-batch-preview")).toBeUndefined();
    d.dispose();
  });

  it("draws Trim survivors and a complete removal without hiding either source from physical re-picks",()=>{
    const identity={origin:p(0,0,0),x_axis:p(1,0,0),y_axis:p(0,1,0),normal:p(0,0,1)};
    const source={entityId:"source",representation:"line" as const,placement:identity,positions:[[-4,0,0],[4,0,0]] as const};
    const cutter={...source,entityId:"cutter",positions:[[2,-3,0],[2,3,0]] as const};
    const frame={...view,curveCaches:[source,cutter]};
    const d=new KernelReadDisplay();d.sync(undefined,frame);
    const [original,knife]=d.group.children.filter(x=>x instanceof THREE.Line) as THREE.Line<THREE.BufferGeometry,THREE.LineBasicMaterial>[];
    const resting=original.material;
    const camera=new THREE.OrthographicCamera(-5,5,5,-5,.1,100);
    camera.position.set(0,0,10);camera.lookAt(0,0,0);camera.updateMatrixWorld();
    const ray=new THREE.Raycaster();ray.setFromCamera(new THREE.Vector2(-.6,0),camera);
    const previous=d.pickExactCurveV2(frame,()=>frame,ray,camera,[],true,.15)?.pick;
    expect(previous?.entityId).toBe("source");
    const gone={lease:frame,trimSources:["source"],bodies:[],curves:[],points:[]};
    d.setNativeBatchGhost(frame,{...gone,curves:[{...source,entityId:"survivor",positions:[[2,0,0],[4,0,0]]}]});
    expect(d.group.getObjectByName("preview-curve:survivor")).toBeDefined();
    expect(original.material.colorWrite).toBe(false);
    expect(knife.material.colorWrite).toBe(true);
    d.setNativeBatchGhost(frame,gone);
    expect(d.group.getObjectByName("preview-curve:survivor")).toBeUndefined();
    expect(original.material.colorWrite).toBe(false);
    expect(d.ownsExactCurvePickV2(frame,()=>frame,previous)).toBe(true);
    expect(d.pickExactCurveV2(frame,()=>frame,ray,camera,[],true,.15)?.pick?.entityId).toBe("source");
    d.setExactCurveHighlightV2(frame,()=>frame,previous);
    expect(original.material.colorWrite).toBe(false);
    d.setNativeBatchGhost(frame);
    expect(original.material.colorWrite).toBe(true);
    d.setExactCurveHighlightV2();
    expect(original.material).toBe(resting);
    d.dispose();
  });
});

describe("single-body native ghost material ownership",()=>{
  const single=(lease=view,bodyId="a",paint=rendered(),width=1):NativeBatchGhostV2=>{
    const g=ghost(paint);
    return {lease,rendered:paint,bodies:[{...g.bodies[0]!,bodyId,positions:[[0,0,0],[width,0,0],[0,1,0]]}],curves:[],points:[]};
  };
  const body=(d:KernelReadDisplay,id="a")=>d.group.getObjectByName("preview-body:"+id)?.children[0] as
    THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>;
  const disposal=(material:THREE.Material)=>{const fn=vi.fn();material.addEventListener("dispose",fn);return fn;};
  it("reuses only the surface between heights but draws new geometry with a fresh receipt",async()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);
    const a=rendered(),b=rendered();d.setNativeBatchGhost(view,single(view,"a",a));
    const first=body(d),wire=first.parent!.children[1] as THREE.Line;
    const freed=disposal(first.material),freedWire=disposal(wire.material as THREE.Material),freedGeometry=vi.fn();
    first.geometry.addEventListener("dispose",freedGeometry);
    const draw=(r:THREE.Object3D)=>(r.onAfterRender as Function)({getRenderTarget:()=>null});
    draw(first);d.setNativeBatchGhost();expect(body(d)).toBeUndefined();
    d.setNativeBatchGhost(view,single(view,"a",b,2));
    const next=body(d);expect(next.material).toBe(first.material);
    expect(next.parent!.children[1]).not.toBe(wire);expect(freedWire).toHaveBeenCalledTimes(1);
    expect(next.geometry).not.toBe(first.geometry);
    expect(next.geometry.getAttribute("position").getX(1)).toBe(2);
    expect(freedGeometry).toHaveBeenCalledTimes(1);
    const plane=new THREE.Plane(new THREE.Vector3(0,0,1),.1);d.clip([plane]);
    expect(next.material.clippingPlanes).toEqual([plane]);
    expect(d.isExactVisibleV2(view,"a")).toBe(false);
    draw(next);await Promise.resolve();expect(a).not.toHaveBeenCalled();expect(b).toHaveBeenCalledTimes(1);
    expect(freed).not.toHaveBeenCalled();
    d.setNativeBatchGhost();expect(body(d)).toBeUndefined();
    await Promise.resolve();expect(freed).toHaveBeenCalledTimes(1);
    d.dispose();expect(freed).toHaveBeenCalledTimes(1);
  });
  it("isolates viewport, lease reference, body identity, and view reference",async()=>{
    const a=new KernelReadDisplay(),b=new KernelReadDisplay();
    a.sync(undefined,view);b.sync(undefined,view);
    a.setNativeBatchGhost(view,single());b.setNativeBatchGhost(view,single());
    const other=body(b).material;expect(body(a).material).not.toBe(other);
    const old=disposal(body(a).material),nextLease={...view};
    a.setNativeBatchGhost(view,single(nextLease));expect(old).toHaveBeenCalledTimes(1);
    const diffId=disposal(body(a).material);
    a.setNativeBatchGhost(view,single(nextLease,"b"));expect(diffId).toHaveBeenCalledTimes(1);
    const frame={...view},diffView=disposal(body(a,"b").material);
    a.sync(undefined,frame);expect(diffView).toHaveBeenCalledTimes(1);
    a.setNativeBatchGhost(frame,single(nextLease,"b"));
    const last=disposal(body(a,"b").material);
    a.dispose();await Promise.resolve();expect(last).toHaveBeenCalledTimes(1);
    expect(body(b).material).toBe(other);b.dispose();
  });
  it("does not borrow for mixed or masked previews and retires after an invalid successor",()=>{
    const d=new KernelReadDisplay();d.sync(undefined,view);d.setNativeBatchGhost(view,single());
    const first=disposal(body(d).material);
    d.setNativeBatchGhost(view,ghost(rendered()));expect(first).toHaveBeenCalledTimes(1);
    const mixed=disposal(body(d).material);
    d.setNativeBatchGhost(view,{...single(),trimSources:["source"]});expect(mixed).toHaveBeenCalledTimes(1);
    const masked=disposal(body(d).material);
    d.setNativeBatchGhost(view,single());expect(masked).toHaveBeenCalledTimes(1);
    const valid=disposal(body(d).material),broken=single();
    d.setNativeBatchGhost(view,{...broken,bodies:[{...broken.bodies[0]!,positions:[[NaN,0,0]]}]});
    expect(body(d)).toBeUndefined();expect(valid).toHaveBeenCalledTimes(1);d.dispose();
  });
});

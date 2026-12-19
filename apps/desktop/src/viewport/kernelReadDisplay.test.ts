import * as THREE from "three";
import {expect,it,vi} from "vitest";
import type {KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";
import {kernelDisplayPick} from "../app/kernelReadProjection";
import {projectKernelReadReplyV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {KernelReadDisplay,type KernelViewportBinding} from "./kernelReadDisplay";

const cache:KernelRenderCache={shellId:"opaque-shell",
  positions:[[0,0,0],[2,0,0],[2,2,0],[0,2,0]],
  normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2,0,2,3],triangleFaceIds:["opaque-first","opaque-second"],
  edges:[[0,0,0],[2,0,0],[0,2,0],[0,0,0]],edgeSegmentIds:["opaque-base","opaque-left"]};
function setup() {
  const view:KernelReadProjection={documentId:"rust-only",revision:13,caches:[cache]};
  const display=new KernelReadDisplay(),camera=new THREE.OrthographicCamera(-1,3,3,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const resolve=vi.fn((...args:Parameters<KernelViewportBinding["resolve"]>)=>kernelDisplayPick(view,...args));
  const binding={view,resolve,picked:vi.fn()};
  display.sync(view);
  function ray(x:number,y:number) {
    const r=new THREE.Raycaster();
    r.setFromCamera(new THREE.Vector2((x-1)/2,(y-1)/2),camera);
    return r;
  }
  return {view,display,camera,resolve,binding,ray};
}
it("reads real indexed Three hit ordinals from the exact same cache and document; does not pick a tessellation diagonal",()=>{
  const t=setup();
  expect(t.display.pick(t.binding,t.ray(.65,1.8),t.camera,[],true,.05)?.pick)
    .toEqual({documentId:"rust-only",revision:13,shellId:"opaque-shell",kind:"face",id:"opaque-second"});
  expect(t.resolve).toHaveBeenLastCalledWith(cache,"face",1);
  expect(t.display.pick(t.binding,t.ray(.025,1),t.camera,[],true,.05)?.pick?.id).toBe("opaque-left");
  expect(t.resolve).toHaveBeenLastCalledWith(cache,"edge",1);
  expect(t.display.pick(t.binding,t.ray(1,1),t.camera,[],true,.05)?.pick?.kind).toBe("face");
  expect(t.display.pick(t.binding,t.ray(.01,.01),t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.dispose();
});
it("refuses receipts for stale view, late gesture, mismatched document, or a clipped frame",()=>{
  const t=setup(),r=t.ray(1,.4);
  expect(t.display.pick({...t.binding,view:{...t.view,revision:14}},r,t.camera,[],true,.05)?.pick).toBeUndefined();
  expect(t.display.pick(t.binding,r,t.camera,[],false,.05)?.pick).toBeUndefined();
  expect(t.resolve).not.toHaveBeenCalled();
  const wrong={...t.binding,resolve:()=>({...kernelDisplayPick(t.view,cache,"face",0)!,documentId:"old"})};
  expect(t.display.pick(wrong,r,t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),1)]);
  expect(t.display.pick(t.binding,r,t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.dispose();
});
it("does not reach through a visible ordinary foreground or choose a coincident owner",()=>{
  const t=setup(),r=t.ray(1,.4),mat=new THREE.MeshBasicMaterial(),geo=new THREE.PlaneGeometry(2,2);
  const ordinary=new THREE.Mesh(geo,mat);
  ordinary.position.set(1,1,.4);ordinary.updateMatrixWorld();
  expect(t.display.pick(t.binding,r,t.camera,[ordinary],true,.05)).toBeUndefined();
  ordinary.position.z=0;ordinary.updateMatrixWorld();
  expect(t.display.pick(t.binding,r,t.camera,[ordinary],true,.05)).toEqual({claimed:true});
  ordinary.visible=false;
  expect(t.display.pick(t.binding,r,t.camera,[ordinary],true,.05)?.pick?.id).toBe("opaque-first");
  t.display.sync({...t.view,caches:[cache,{...cache,shellId:"coincident"}]});
  expect(t.display.pick(t.binding,r,t.camera,[],true,.05)?.pick).toBeUndefined();
  t.display.dispose();geo.dispose();mat.dispose();
});

function v2Setup() {
  const t=setup(),lease={documentId:"v2-scene",revision:5};
  const faces=cache.positions.map(([x,y,z])=>[x,y,z] as const);
  const v2Cache={bodyId:"real-v2-owner",placement:{
    origin:{x:5,y:2,z:0.25},x_axis:{x:0,y:-1,z:0},y_axis:{x:1,y:0,z:0},normal:{x:0,y:0,z:1}
  },positions:faces,normals:cache.normals,indices:cache.indices,edges:cache.edges,
    triangleFaceIds:["v2-f1","v2-f2"],edgeSegmentIds:["v2-e1","v2-e2"]};
  const view={...lease,undoDepth:1,redoDepth:0,unavailable:[],caches:[v2Cache]};
  let live:typeof lease|undefined=lease;
  const binding={...bindKernelViewportV2(view,()=>live),picked:vi.fn()};
  const render=t.display;
  const sync=(legacy:KernelReadProjection|undefined=t.view)=>render.sync(legacy,view);
  const hit=(x:number,y:number,mode:"body"|"subObject",ordinary:THREE.Object3D[]=[],allow=true)=>
    render.pickV2(binding,t.ray(x,y),t.camera,ordinary,allow,mode==="body"?0:.05);
  return {t,lease,binding,render,sync,hit,discard(){live=undefined;}};
}

it("places v2 geometry inside the existing renderer and preserves body-qualified face and edge hit identity",()=>{
  const x=v2Setup();
  x.sync();
  const face=x.hit(5.5,1.95,"body")?.pick;
  expect(face).toEqual({...x.lease,bodyId:"real-v2-owner",kind:"face",id:"v2-f2"});
  expect(x.binding.faceEditSelection([face!])?.targets).toEqual([{kind:"face",bodyId:"real-v2-owner",faceId:"v2-f2"}]);
  expect(x.hit(5.01,1.2,"subObject")?.pick?.id).toBe("v2-e1");
  expect(x.t.display.pick(x.t.binding,x.t.ray(.65,1.8),x.t.camera,[],true,.05)?.pick?.id).toBe("opaque-second");
  expect(x.hit(5.5,1.95,"body",[],false)).toEqual({claimed:true});
  x.discard();
  expect(x.hit(5.5,1.95,"body")).toEqual({claimed:true});
  x.render.dispose();
});

it("arbitrates v2, v1 and ordinary geometry together without reaching through foreground or clipping",()=>{
  const x=v2Setup();
  x.sync();
  const mat=new THREE.MeshBasicMaterial(),geo=new THREE.PlaneGeometry(2,2),ordinary=new THREE.Mesh(geo,mat);
  ordinary.position.set(6,1,.5);ordinary.updateMatrixWorld();
  expect(x.hit(5.5,1.95,"body",[ordinary])).toBeUndefined();
  ordinary.position.z=.25;ordinary.updateMatrixWorld();
  expect(x.hit(5.5,1.95,"body",[ordinary])).toEqual({claimed:true});
  ordinary.visible=false;
  expect(x.hit(5.5,1.95,"body",[ordinary])?.pick?.id).toBe("v2-f2");
  const p0InFront:KernelReadProjection={...x.t.view,caches:[{...cache,positions:cache.positions.map(([a,b])=>[a+5,b,.5])}]};
  x.sync(p0InFront);
  expect(x.hit(5.5,1.95,"body")).toEqual({claimed:true});
  x.sync();
  x.render.clip([new THREE.Plane(new THREE.Vector3(1,0,0),1)]);
  expect(x.hit(5.5,1.95,"body")?.pick).toBeUndefined();
  geo.dispose();mat.dispose();x.render.dispose();
});

it("displays an anchored exact line, clips it, and never mints a body pick",()=>{
  const lease={documentId:"line-session",revision:1};
  const view=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{
    op:"read",undoDepth:1,redoDepth:0,views:[{entityId:"survey-line",display:{
      kind:"curve",status:"ready",representation:"line",
      placement:{origin:{x:40_000_000,y:-5_000_000,z:3},
        x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
      positions:[[0,0,0],[0.125,-0.25,0.5]],
    }}],
  }},lease)!;
  const display=new KernelReadDisplay();
  display.sync(undefined,view);
  expect(display.group.children).toHaveLength(1);
  const line=display.group.children[0] as THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>;
  expect(line.isLineSegments).toBe(true);
  expect(Array.from(line.geometry.getAttribute("position").array)).toEqual([0,0,0,0.125,-0.25,0.5]);
  expect(line.localToWorld(new THREE.Vector3(0.125,-0.25,0.5)).toArray())
    .toEqual([40_000_000.125,-5_000_000.25,3.5]);
  const camera=new THREE.OrthographicCamera(-1,1,1,-1,0.1,20);
  camera.position.set(40_000_000,-5_000_000,8);camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const ray=new THREE.Raycaster(new THREE.Vector3(40_000_000,-5_000_000,8),new THREE.Vector3(0,0,-1));
  const binding={...bindKernelViewportV2(view,()=>lease),picked:vi.fn()};
  expect(display.pickV2(binding,ray,camera,[],true,.1)).toBeUndefined();
  const planes=[new THREE.Plane(new THREE.Vector3(1,0,0),0)];
  display.clip(planes);
  expect(line.material.clippingPlanes).toBe(planes);
  const dispose=vi.spyOn(line.geometry,"dispose");
  display.sync(undefined,view);
  expect(display.group.children[0]).toBe(line);
  display.sync(undefined,{...view,revision:2,curveCaches:undefined});
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(display.group.children).toEqual([]);
  display.dispose();
});

const lineLease={documentId:"line-pick",revision:7};
function curvePickView(rows:readonly {id:string;y:number;z:number}[]){
  return projectKernelReadReplyV2({protocolVersion:2,ok:true,...lineLease,result:{
    op:"read",undoDepth:1,redoDepth:0,views:rows.map(row=>({entityId:row.id,display:{
      kind:"curve",status:"ready",representation:"line",
      placement:{origin:{x:-.5,y:row.y,z:row.z},
        x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
      positions:[[0,0,0],[1,0,0]],
    }})),
  }},lineLease)!;
}
function curvePicker(rows=[{id:"rust-line",y:0,z:0}]){
  let live:typeof lineLease|undefined=lineLease;
  const camera=new THREE.OrthographicCamera(-1,1,1,-1,.1,20);
  camera.position.z=10;camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const renderer=new KernelReadDisplay(),view=curvePickView(rows);
  const lease=()=>live;
  renderer.sync(undefined,view);
  function ray(x:number,y:number){
    const raycaster=new THREE.Raycaster();
    raycaster.setFromCamera(new THREE.Vector2(x,y),camera);
    return raycaster;
  }
  const pick=(x=0,y=0,ordinary:THREE.Object3D[]=[],allow=true,frame=view)=>
    renderer.pickExactCurveV2(frame,lease,ray(x,y),camera,ordinary,allow,.2);
  return {camera,renderer,view,lease,ray,pick,
    retire(){live={...lineLease,revision:8};}};
}
function ordinaryOccluder(y:number,z:number,height=.08){
  const geometry=new THREE.PlaneGeometry(.3,height),material=new THREE.MeshBasicMaterial(),mesh=new THREE.Mesh(geometry,material);
  mesh.position.set(0,y,z);mesh.updateMatrixWorld();
  return {mesh,dispose(){geometry.dispose();material.dispose();}};
}

it("mints a separate curve receipt only for a live exact line hit, invalidating copied or replacement frames",()=>{
  const h=curvePicker(),r=h.ray(0,0);
  r.params.Line.threshold=.31;
  const hit=h.renderer.pickExactCurveV2(h.view,h.lease,r,h.camera,[],true,.2);
  expect(r.params.Line.threshold).toBe(.31);
  const pick=hit?.pick;
  expect(pick).toEqual({kind:"curve",entityId:"rust-line",...lineLease});
  expect(Object.isFrozen(pick)).toBe(true);
  expect(h.renderer.ownsExactCurvePickV2(h.view,h.lease,pick)).toBe(true);
  expect(h.renderer.ownsExactCurvePickV2(h.view,h.lease,{...pick})).toBe(false);
  const other=new KernelReadDisplay();other.sync(undefined,h.view);
  expect(other.ownsExactCurvePickV2(h.view,h.lease,pick)).toBe(false);other.dispose();
  expect(h.pick(0,0,[],false)).toEqual({claimed:true});
  const newFrame={...h.view};
  h.renderer.sync(undefined,newFrame);
  expect(h.renderer.ownsExactCurvePickV2(newFrame,h.lease,pick)).toBe(false);
  expect(h.pick(0,0,[],true,h.view)).toEqual({claimed:true});
  const renewed=h.pick(0,0,[],true,newFrame)?.pick;
  expect(renewed).toEqual(pick);
  h.renderer.clip([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);
  expect(h.renderer.ownsExactCurvePickV2(newFrame,h.lease,renewed)).toBe(false);
  h.renderer.clip([]);
  expect(h.renderer.ownsExactCurvePickV2(newFrame,h.lease,renewed)).toBe(false);
  expect(h.pick(0,0,[],true,newFrame)?.pick).toEqual(pick);
  h.retire();
  expect(h.pick(0,0,[],true,newFrame)).toEqual({claimed:true});
  h.renderer.dispose();
});

it("rejects curve hits behind ordinary geometry and off-cursor occluders using actual Three depth",()=>{
  const foreground=ordinaryOccluder(0,2);
  const direct=curvePicker();
  expect(direct.pick(0,0,[foreground.mesh])).toBeUndefined();
  foreground.mesh.position.z=-2;foreground.mesh.updateMatrixWorld();
  expect(direct.pick(0,0,[foreground.mesh])?.pick?.entityId).toBe("rust-line");
  foreground.mesh.position.z=0;foreground.mesh.updateMatrixWorld();
  expect(direct.pick(0,0,[foreground.mesh])).toEqual({claimed:true});
  foreground.dispose();direct.renderer.dispose();

  const offset=curvePicker([{id:"occluded-curve",y:.16,z:0}]);
  const targetCover=ordinaryOccluder(.16,2);
  expect(offset.ray(0,0).intersectObject(targetCover.mesh)).toEqual([]);
  expect(offset.pick()?.pick?.entityId).toBe("occluded-curve");
  expect(offset.pick(0,0,[targetCover.mesh])).toEqual({claimed:true});
  targetCover.dispose();offset.renderer.dispose();
});

it("rejects ambiguous parallel lines, active clipping and invisible exact residents",()=>{
  const overlap=curvePicker([{id:"one",y:0,z:0},{id:"two",y:.02,z:0}]);
  expect(overlap.pick()).toEqual({claimed:true});overlap.renderer.dispose();
  const single=curvePicker();
  single.renderer.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-0.1)]);
  expect(single.pick()).toEqual({claimed:true});
  single.renderer.clip([]);
  single.renderer.group.children[0].visible=false;
  expect(single.pick()).toBeUndefined();
  single.renderer.dispose();
});

it("lets the nearer actual exact body occlude a curve and never treats an ordinary line as exact",()=>{
  const h=curvePicker();
  const body={...cache, bodyId:"covering-body",
    placement:{origin:{x:-1,y:-1,z:1},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}};
  const frame={...h.view,caches:[body]};
  h.renderer.sync(undefined,frame);
  expect(h.pick(0,0,[],true,frame)).toBeUndefined();
  const v2={...bindKernelViewportV2(frame,h.lease),picked:vi.fn()};
  expect(h.renderer.pickV2(v2,h.ray(.2,0),h.camera,[],true,0)?.pick?.bodyId).toBe("covering-body");
  const none={...h.view,curveCaches:undefined};
  h.renderer.sync(undefined,none);
  const geometry=new THREE.BufferGeometry().setFromPoints([new THREE.Vector3(-.4,0,0),new THREE.Vector3(.4,0,0)]);
  const material=new THREE.LineBasicMaterial(),ordinary=new THREE.LineSegments(geometry,material);
  ordinary.updateMatrixWorld();
  expect(h.pick(0,0,[ordinary],true,none)).toBeUndefined();
  geometry.dispose();material.dispose();h.renderer.dispose();
});

it("tints only the minted curve and restores its resting material when selection clears",()=>{
  const h=curvePicker();
  const wire=h.renderer.group.children[0] as THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>;
  const resting=wire.material;
  const pick=h.pick()?.pick;
  expect(pick?.entityId).toBe("rust-line");
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,{...pick});
  expect(wire.material).toBe(resting);
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,pick);
  expect(wire.material.color.getHex()).toBe(0x11bde8);
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,undefined);
  expect(wire.material).toBe(resting);
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,pick);
  h.renderer.clip([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);
  expect(wire.material).toBe(resting);
  h.renderer.dispose();
});

it("picks a later rational-curve segment, including its shared endpoint, as one exact entity",()=>{
  const h=curvePicker();
  const display={
    kind:"curve",status:"ready",representation:"nurbs_polyline",
    placement:{origin:{x:-.4,y:0,z:0},
      x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[.4,0,0],[.4,.4,0],[.8,.4,0]],
  };
  const view=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lineLease,result:{
    op:"read",undoDepth:1,redoDepth:0,views:[{entityId:"rational",display}],
  }},lineLease);
  expect(view).toBeDefined();
  h.renderer.sync(undefined,view);
  expect(h.pick(.3,.4,[],true,view)?.pick?.entityId).toBe("rational");
  expect(h.pick(0,.4,[],true,view)?.pick?.entityId).toBe("rational");
  // Connecting only disjoint vertex pairs would miss this middle segment.
  expect(h.pick(0,.2,[],true,view)?.pick?.entityId).toBe("rational");
  h.renderer.dispose();
});

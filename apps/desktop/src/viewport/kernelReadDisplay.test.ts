import {registerNativeCurvatureReadV2} from "../app/kernelSurfaceCurvatureV2";
import {projectKernelBodyDisplayV2} from "../app/kernelReadProjectionV2";
import {exactSubGripFrameV2} from "../app/exactSubGripFrameV2";
import * as THREE from "three";
import {expect,it,vi} from "vitest";
import type {KernelReadProjection,KernelRenderCache} from "../app/kernelReadProjection";
import {kernelDisplayPick} from "../app/kernelReadProjection";
import {projectKernelReadReplyV2,type KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {bindExactSubobjectEditV2} from "../app/exactSubobjectEditV2";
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
  const viewport=bindKernelViewportV2(view,()=>live);
  const binding={...viewport,...bindExactSubobjectEditV2(viewport,()=>live),picked:vi.fn()};
  const render=t.display;
  const sync=(legacy:KernelReadProjection|undefined=t.view)=>render.sync(legacy,view);
  const hit=(x:number,y:number,mode:"body"|"subObject",ordinary:THREE.Object3D[]=[],allow=true)=>
    render.pickV2(binding,t.ray(x,y),t.camera,ordinary,allow,mode==="body"?0:.05);
  return {t,lease,binding,render,sync,hit,discard(){live=undefined;}};
}

it("resolves adjacent chords and a shared corner, but never coincident bodies",()=>{
  const t=setup(), lease={documentId:"chain-stock",revision:4};
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const face={bodyId:"beam",placement,positions:cache.positions,normals:cache.normals,
    indices:cache.indices,triangleFaceIds:cache.triangleFaceIds,
    edges:[[.7,.9,0],[1,1,0],[1,1,0],[1.3,.9,0]] as const,edgeSegmentIds:["round","round"]};
  function pick(ids:string[],overlap=false) {
    const row={...face,edgeSegmentIds:ids};
    const view={...lease,undoDepth:0,redoDepth:0,unavailable:[],caches:overlap?[row,{...row,bodyId:"other"}]:[row]};
    t.display.sync(undefined,view);
    const viewport=bindKernelViewportV2(view,()=>lease);
    const binding={...viewport,...bindExactSubobjectEditV2(viewport,()=>lease),picked:vi.fn()};
    return t.display.pickV2(binding,t.ray(1,1),t.camera,[],true,.05);
  }
  try {
    expect(pick(["round","round"])?.pick).toEqual({...lease,kind:"edge",bodyId:"beam",id:"round"});
    expect(pick(["round","end"])?.pick).toMatchObject({kind:"edge",id:"end"});
    expect(pick(["round","round"],true)).toEqual({claimed:true});
  } finally {t.display.dispose();}
});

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
it("draws the exact corner projection without turning it into a committed pick target",()=>{
  const h=curvePicker(),line=h.view.curveCaches![0]!;
  const cache={...line,entityId:"draft",placement:{...line.placement,origin:{x:-.5,y:.6,z:0}}};
  h.renderer.setCornerPreview(h.view,{lease:lineLease,cache});
  expect(h.renderer.group.getObjectByName("exact-corner-preview")).toBeDefined();
  expect(h.pick(0,.6)).toBeUndefined();
  expect(h.pick(0,0)?.pick?.entityId).toBe("rust-line");
  h.renderer.setCornerPreview(h.view,{lease:{...lineLease,revision:8},cache});
  expect(h.renderer.group.getObjectByName("exact-corner-preview")).toBeUndefined();
  h.renderer.dispose();
});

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
  expect(wire.material.color.getHex()).toBe(0xffd43b);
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

it("picks a curve coplanar with an exact surface in Top and tilted Perspective views, while leaving away clicks to the body",()=>{
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const plane={bodyId:"plane",placement,
    positions:[[-2,-2,0],[2,-2,0],[2,2,0],[-2,2,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],
    indices:[0,1,2,0,2,3],edges:[[-2,-2,0],[2,-2,0]] as [number,number,number][],
    triangleFaceIds:["face","face"],edgeSegmentIds:["edge"]};
  const curve={entityId:"line-on-plane",representation:"line" as const,placement:{...placement,origin:{x:-2,y:0,z:0}},
    positions:[[0,0,0],[4,0,0]] as const};
  const view:KernelReadProjectionV2={...lineLease,undoDepth:1,redoDepth:0,unavailable:[],caches:[plane],curveCaches:[curve]};
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const ortho=new THREE.OrthographicCamera(-3,3,3,-3,.1,50);
  ortho.position.set(0,0,10);ortho.lookAt(0,0,0);ortho.updateProjectionMatrix();ortho.updateMatrixWorld();
  const rayAt=(cam:THREE.Camera,x:number,y:number)=>{const r=new THREE.Raycaster();r.setFromCamera(new THREE.Vector2(x,y),cam);return r;};
  expect(display.pickExactCurveV2(view,()=>view,rayAt(ortho,0,0),ortho,[],true,.2)?.pick?.entityId).toBe("line-on-plane");
  expect(display.pickExactCurveV2(view,()=>view,rayAt(ortho,0,.04),ortho,[],true,.2)?.pick?.entityId).toBe("line-on-plane");
  expect(display.pickExactCurveV2(view,()=>view,rayAt(ortho,0,.5),ortho,[],true,.2)).toBeUndefined();
  const binding={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};
  expect(display.pickV2(binding,rayAt(ortho,0,.5),ortho,[],true,0)?.pick?.bodyId).toBe("plane");

  const persp=new THREE.PerspectiveCamera(45,1.5,.1,200);
  persp.position.set(0,-6,6);persp.lookAt(0,0,0);persp.updateProjectionMatrix();persp.updateMatrixWorld();
  const aperture={px:8,paneHeight:800};
  const mid=new THREE.Vector3(0,0,0).project(persp);
  const pxToNdcY=2/aperture.paneHeight;
  expect(display.pickExactCurveV2(view,()=>view,rayAt(persp,mid.x,mid.y),persp,[],true,.2,aperture)?.pick?.entityId).toBe("line-on-plane");
  // Near-miss on both the near side (below) and far side (above) of the tilted plane must still pick the curve.
  expect(display.pickExactCurveV2(view,()=>view,rayAt(persp,mid.x,mid.y-5*pxToNdcY),persp,[],true,.2,aperture)?.pick?.entityId).toBe("line-on-plane");
  expect(display.pickExactCurveV2(view,()=>view,rayAt(persp,mid.x,mid.y+5*pxToNdcY),persp,[],true,.2,aperture)?.pick?.entityId).toBe("line-on-plane");
  // A curve behind a foreground exact surface stays occluded.
  const front={...plane,bodyId:"front",placement:{...placement,origin:{x:0,y:0,z:1}}};
  const occludedView={...view,caches:[front]};display.sync(undefined,occludedView);
  expect(display.pickExactCurveV2(occludedView,()=>occludedView,rayAt(ortho,0,0),ortho,[],true,.2)).toBeUndefined();
  display.dispose();
});

it("resolves intersecting curves cleanly and separates double-line parallel curves beyond sub-pixel ties",()=>{
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const crossView:KernelReadProjectionV2={...lineLease,undoDepth:1,redoDepth:0,unavailable:[],caches:[],curveCaches:[
    {entityId:"horiz",representation:"line",placement:{...placement,origin:{x:-1,y:0,z:0}},positions:[[0,0,0],[2,0,0]]},
    {entityId:"vert",representation:"line",placement:{...placement,origin:{x:0,y:-1,z:0}},positions:[[0,0,0],[0,2,0]]},
  ]};
  const display=new KernelReadDisplay();display.sync(undefined,crossView);
  const ortho=new THREE.OrthographicCamera(-1,1,1,-1,.1,20);
  ortho.position.z=10;ortho.updateProjectionMatrix();ortho.updateMatrixWorld();
  const rayAt=(x:number,y:number)=>{const r=new THREE.Raycaster();r.setFromCamera(new THREE.Vector2(x,y),ortho);return r;};
  // Directly on the intersection picks deterministically instead of dropping into a dead zone.
  expect(display.pickExactCurveV2(crossView,()=>crossView,rayAt(0,0),ortho,[],true,.2)?.pick?.entityId).toBe("horiz");
  // Slightly off the crossing toward one line selects the closer line.
  expect(display.pickExactCurveV2(crossView,()=>crossView,rayAt(.1,.02),ortho,[],true,.2)?.pick?.entityId).toBe("horiz");
  expect(display.pickExactCurveV2(crossView,()=>crossView,rayAt(.02,.1),ortho,[],true,.2)?.pick?.entityId).toBe("vert");

  const wallView=curvePickView([{id:"one",y:0,z:0},{id:"two",y:.08,z:0}]);
  display.sync(undefined,wallView);
  expect(display.pickExactCurveV2(wallView,()=>wallView,rayAt(0,0),ortho,[],true,.2)?.pick?.entityId).toBe("one");
  expect(display.pickExactCurveV2(wallView,()=>wallView,rayAt(0,.08),ortho,[],true,.2)?.pick?.entityId).toBe("two");
  display.dispose();
});

it("keeps a constant screen-space pick aperture for distant Perspective curves and clips behind the near plane",()=>{
  const placement={origin:{x:-5,y:0,z:-70},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const view:KernelReadProjectionV2={...lineLease,undoDepth:1,redoDepth:0,unavailable:[],caches:[],curveCaches:[
    {entityId:"distant",representation:"line",placement,positions:[[0,0,0],[10,0,0]]},
    {entityId:"spanning",representation:"line",placement:{...placement,origin:{x:-1,y:2,z:-12}},positions:[[0,0,0],[0,0,25]]},
  ]};
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const persp=new THREE.PerspectiveCamera(45,1.5,.5,200);
  persp.position.set(0,0,10);persp.lookAt(0,0,0);persp.updateProjectionMatrix();persp.updateMatrixWorld();
  const aperture={px:8,paneHeight:800},pxToNdcY=2/aperture.paneHeight;
  const rayAt=(x:number,y:number)=>{const r=new THREE.Raycaster();r.setFromCamera(new THREE.Vector2(x,y),persp);return r;};
  const targetHit=new THREE.Vector3(0,0,-70).project(persp);
  expect(display.pickExactCurveV2(view,()=>view,rayAt(targetHit.x,targetHit.y+6*pxToNdcY),persp,[],true,.05,aperture)?.pick?.entityId).toBe("distant");
  expect(display.pickExactCurveV2(view,()=>view,rayAt(targetHit.x,targetHit.y+12*pxToNdcY),persp,[],true,.05,aperture)).toBeUndefined();
  // Line spanning past the camera near plane remains pickable on its visible segment.
  const midSpan=new THREE.Vector3(-1,2,-2).project(persp);
  expect(display.pickExactCurveV2(view,()=>view,rayAt(midSpan.x,midSpan.y),persp,[],true,.05,aperture)?.pick?.entityId).toBe("spanning");
  display.dispose();
});

it("picks multi-segment nurbs_polyline and conic_polyline curves lying on an exact surface",()=>{
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const plane={bodyId:"sheet",placement,
    positions:[[-2,-2,0],[2,-2,0],[2,2,0],[-2,2,0]] as [number,number,number][],
    normals:[[0,0,1],[0,0,1],[0,0,1],[0,0,1]] as [number,number,number][],
    indices:[0,1,2,0,2,3],edges:[[-2,-2,0],[2,-2,0]] as [number,number,number][],
    triangleFaceIds:["face","face"],edgeSegmentIds:["edge"]};
  const view:KernelReadProjectionV2={...lineLease,undoDepth:1,redoDepth:0,unavailable:[],caches:[plane],curveCaches:[
    {entityId:"nurbs-on-plane",representation:"nurbs_polyline",placement:{...placement,origin:{x:-.5,y:.5,z:0}},positions:[[0,0,0],[.5,0,0],[1,.4,0]]},
    {entityId:"arc-on-plane",representation:"conic_polyline",placement:{...placement,origin:{x:-.5,y:-.5,z:0}},positions:[[0,0,0],[.5,-.2,0],[1,0,0]]},
  ]};
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const ortho=new THREE.OrthographicCamera(-2,2,2,-2,.1,20);
  ortho.position.z=10;ortho.updateProjectionMatrix();ortho.updateMatrixWorld();
  const rayAt=(x:number,y:number)=>{const r=new THREE.Raycaster();r.setFromCamera(new THREE.Vector2(x/2,y/2),ortho);return r;};
  expect(display.pickExactCurveV2(view,()=>view,rayAt(.25,.7),ortho,[],true,.2)?.pick?.entityId).toBe("nurbs-on-plane");
  expect(display.pickExactCurveV2(view,()=>view,rayAt(0,-.7),ortho,[],true,.2)?.pick?.entityId).toBe("arc-on-plane");
  display.dispose();
});

it("renders and picks open exact surfaces double-sidedly from both above and below",()=>{
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  // Downward-facing (-Z normal / clockwise) open sheet
  const backSheet={bodyId:"cw-srfpt",placement,
    positions:[[-2,-2,0],[2,-2,0],[2,2,0],[-2,2,0]] as [number,number,number][],
    normals:[[0,0,-1],[0,0,-1],[0,0,-1],[0,0,-1]] as [number,number,number][],
    indices:[0,2,1,0,3,2],edges:[[-2,-2,0],[2,-2,0]] as [number,number,number][],
    triangleFaceIds:["face","face"],edgeSegmentIds:["edge"]};
  const view:KernelReadProjectionV2={...lineLease,undoDepth:1,redoDepth:0,unavailable:[],caches:[backSheet]};
  const display=new KernelReadDisplay();display.sync(undefined,view);
  const binding={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};

  const above=new THREE.OrthographicCamera(-3,3,3,-3,.1,30);
  above.position.set(0,0,10);above.lookAt(0,0,0);above.updateProjectionMatrix();above.updateMatrixWorld();
  const rAbove=new THREE.Raycaster();rAbove.setFromCamera(new THREE.Vector2(0,0),above);
  expect(display.pickV2(binding,rAbove,above,[],true,0)?.pick?.bodyId).toBe("cw-srfpt");

  const below=new THREE.OrthographicCamera(-3,3,3,-3,.1,30);
  below.position.set(0,0,-10);below.lookAt(0,0,0);below.updateProjectionMatrix();below.updateMatrixWorld();
  const rBelow=new THREE.Raycaster();rBelow.setFromCamera(new THREE.Vector2(0,0),below);
  expect(display.pickV2(binding,rBelow,below,[],true,0)?.pick?.bodyId).toBe("cw-srfpt");

  const root=display.group.children.find(x=>x instanceof THREE.Group) as THREE.Group;
  const mesh=root.children.find(x=>x instanceof THREE.Mesh) as THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>;
  expect(mesh.material.side).toBe(THREE.DoubleSide);
  display.dispose();
});

const pane={left:0,top:0,width:400,height:400};
const allow=()=>true;
it("uses rotated/translated resident geometry and six camera planes for Window versus Crossing",()=>{
  const h=v2Setup(),{render,binding}=h;
  h.sync();
  // The local [0,2] square is at world [5,7] x [0,2] after a quarter-turn.
  const camera=new THREE.OrthographicCamera(4,8,3,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const hits=(startX:number,startY:number,curX:number,curY:number,body=allow)=>
    render.computeExactMarqueeSelection(binding,{startX,startY,curX,curY},camera,pane,body,allow).bodies;
  expect(hits(90,90,310,310).map(x=>x.bodyId)).toEqual(["real-v2-owner"]);
  expect(hits(180,180,220,220)).toEqual([]); // Window only surrounds face interior.
  const interior=hits(220,180,180,220);
  expect(interior.map(x=>x.bodyId)).toEqual(["real-v2-owner"]); // Crossing wholly inside triangle.
  expect(binding.ownsBody(interior[0]!)).toBe(true);
  expect(binding.bodyEditSelection(interior[0]!)?.targets).toEqual([{kind:"body",bodyId:"real-v2-owner"}]);
  expect(binding.owns(interior[0]!)).toBe(true); // same combined binding the App uses
  expect(binding.owns({...interior[0]!})).toBe(false);
  expect(binding.faceEditSelection(interior)).toBeUndefined();
  expect(binding.prepare("OffsetFace","Distance=1","m",{intent:"subObject",picks:interior}))
    .toEqual({kind:"rejected",reason:"foreignPick"}); // a marquee never certifies a face
  expect(hits(90,90,310,310,()=>false)).toEqual([]);
  const worldBox=render.selectedBodyBoundsV2(binding.view,"real-v2-owner")!;
  expect(worldBox.min.toArray()).toEqual([5,0,.25]);expect(worldBox.max.toArray()).toEqual([7,2,.25]);
  expect(worldBox.getCenter(new THREE.Vector3()).toArray()).toEqual([6,1,.25]);
  // Camera is now in front of the body but looking away from it.
  camera.position.z=-1;camera.updateMatrixWorld();
  expect(hits(310,90,90,310)).toEqual([]);
  camera.position.z=100;camera.updateMatrixWorld(); // beyond far plane
  expect(hits(310,90,90,310)).toEqual([]);
  camera.position.z=8;camera.updateMatrixWorld();
  h.discard();expect(hits(90,90,310,310)).toEqual([]);
  expect(binding.ownsBody(interior[0]!)).toBe(false);expect(binding.owns(interior[0]!)).toBe(false);
  render.dispose();
});

it("rejects false positive triangle bounding boxes and uses tight world bounds after an ancestor move",()=>{
  const h=v2Setup(),base=h.binding.view;
  const triangle={...base.caches[0]!,indices:[0,1,2],triangleFaceIds:["face"]};
  const view={...base,caches:[triangle]},binding={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};
  h.render.sync(undefined,view);
  const camera=new THREE.OrthographicCamera(4,8,3,-1,.1,20);camera.position.z=8;camera.updateMatrixWorld();
  // Upper-right corner of 2D bbox is outside the diagonal of the single face.
  const hits=h.render.computeExactMarqueeSelection(binding,{startX:290,startY:110,curX:280,curY:120},camera,pane,allow,allow);
  expect(hits.bodies).toEqual([]);
  h.render.group.position.z=10;
  expect(h.render.selectedBodyBoundsV2(view,triangle.bodyId)!.min.z).toBe(10.25);
  h.render.dispose();
});

it("restores original body materials and shares, clips and disposes the two highlight materials exactly once",()=>{
  const h=v2Setup(),first=h.binding.view.caches[0]!;
  const view={...h.binding.view,caches:[first,{...first,bodyId:"other"}]};
  h.render.sync(undefined,view);
  const binding=bindKernelViewportV2(view,()=>view);
  const picks=view.caches.map(c=>binding.resolve(c,"face",0)!);
  const layers=h.render.group.children.map(r=>r.children as [THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>,THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>]);
  const originals=layers.map(([surface,wire])=>[surface.material,wire.material]);
  h.render.setExactSelectionV2(view,picks[0],{bodies:picks,curves:[]});
  const [gold,line]=layers[0]!.map(o=>o.material);
  expect(gold).not.toBe(originals[0]![0]);
  expect(gold.color.getHex()).toBe(0xffd43b);
  expect(layers[1]![0].material).toBe(gold);expect(layers[1]![1].material).toBe(line);
  const disposed=[vi.fn(),vi.fn()];
  gold.addEventListener("dispose",disposed[0]);line.addEventListener("dispose",disposed[1]);
  h.render.setExactSelectionV2(view);
  layers.forEach(([surface,wire],i)=>{expect(surface.material).toBe(originals[i]![0]);expect(wire.material).toBe(originals[i]![1]);});
  h.render.setExactSelectionV2(view,picks[1]);
  expect(layers[1]![0].material).toBe(gold);
  const planes=[new THREE.Plane(new THREE.Vector3(1,0,0),2)];
  h.render.clip(planes);expect(gold.clippingPlanes).toBe(planes);expect(line.clippingPlanes).toBe(planes);
  h.render.sync(undefined);expect(disposed[0]).not.toHaveBeenCalled();
  h.render.dispose();for(const fn of disposed)expect(fn).toHaveBeenCalledTimes(1);
});

it("mints live marquee curve receipts, highlights multiple curves and rejects stale, hidden or filtered geometry",()=>{
  const h=curvePicker([{id:"east",y:0,z:0},{id:"west",y:.1,z:0}]);
  const binding={...bindKernelViewportV2(h.view,h.lease),picked:vi.fn(),curve:{readLease:h.lease,picked:vi.fn()}};
  const small={startX:170,startY:170,curX:230,curY:215},cross={...small,startX:230,curX:170};
  const run=(area:typeof small,filter:(id:string)=>boolean=allow)=>
    h.renderer.computeExactMarqueeSelection(binding,area,h.camera,pane,allow,filter).curves;
  expect(run(small)).toEqual([]); // both lines extend beyond window
  const hits=run(cross);expect(hits.map(c=>c.entityId)).toEqual(["east","west"]);
  for(const c of hits){
    expect(h.renderer.ownsExactCurvePickV2(h.view,h.lease,c)).toBe(true);
    expect(binding.ownsCurve(c)).toBe(true);expect(binding.ownsCurve({...c})).toBe(false);
  }
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,undefined,hits);
  const wires=h.renderer.group.children as THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>[];
  expect(wires.every(w=>w.material.color.getHex()===0xffd43b)).toBe(true);
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,hits[0]);
  expect(wires[0].material.color.getHex()).toBe(0xffd43b);
  expect(wires[1].material.color.getHex()).not.toBe(0xffd43b);
  expect(run(cross,id=>id==="east").map(c=>c.entityId)).toEqual(["east"]);
  wires[0].visible=false;
  expect(run(cross).map(c=>c.entityId)).toEqual(["west"]);expect(h.renderer.isExactVisibleV2(h.view,"east")).toBe(false);
  expect(binding.ownsCurve(hits[0]!)).toBe(false);expect(binding.ownsCurve(hits[1]!)).toBe(true);
  h.renderer.clip([new THREE.Plane(new THREE.Vector3(1,0,0),0)]);
  expect(binding.ownsCurve(hits[1]!)).toBe(false);
  h.renderer.clip([]);
  expect(binding.ownsCurve(hits[1]!)).toBe(false); // clip epoch retired the original proof
  const renewed=run(cross);expect(binding.ownsCurve(renewed[0]!)).toBe(true);
  h.retire();expect(run(cross)).toEqual([]);expect(binding.ownsCurve(renewed[0]!)).toBe(false);
  h.renderer.dispose();
});

it("skips bodies on nested hidden/locked native layers and an unavailable graph",()=>{
  const h=v2Setup(),base=h.binding.view;
  const color=[255,255,255,0] as const;
  const layer=(id:string,parent:string|null,visible:boolean,locked:boolean)=>({id,name:id,parent,visible,locked,material:null,color,plot_color:color,plot_weight_mm:0,expanded:true});
  const row=(id:string,layer:string)=>({id,name:id,entityId:id,owner:{kind:"model" as const},mode:"normal" as const,layer,material:null,material_source:"layer" as const});
  const caches=["allowed","hidden","locked"].map(bodyId=>({...base.caches[0]!,bodyId}));
  const view={...base,caches,documentGraph:{status:"ready" as const,metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],definitions:[],instances:[],definitionViews:[],
    layers:[layer("ok",null,true,false),layer("secret",null,false,false),layer("protected",null,true,true),layer("childA","secret",true,false),layer("childB","protected",true,false)],
    objects:[row("allowed","ok"),row("hidden","childA"),row("locked","childB")]}};
  const camera=new THREE.OrthographicCamera(4,8,3,-1,.1,20);camera.position.z=8;camera.updateMatrixWorld();
  const area={startX:90,startY:90,curX:310,curY:310};
  const binding={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};
  h.render.sync(undefined,view);
  expect(h.render.computeExactMarqueeSelection(binding,area,camera,pane,allow,allow).bodies.map(p=>p.bodyId)).toEqual(["allowed"]);
  expect(h.render.isExactVisibleV2(view,"locked")).toBe(true);
  expect(h.render.isExactVisibleV2(view,"hidden")).toBe(false);
  const bad={...view,documentGraph:{status:"unavailable" as const,code:"invalidDocumentGraphDisplay"}};
  h.render.sync(undefined,bad);
  const unavailable={...bindKernelViewportV2(bad,()=>bad),picked:vi.fn()};
  expect(h.render.computeExactMarqueeSelection(unavailable,area,camera,pane,allow,allow)).toEqual({bodies:[],curves:[]});
  expect(h.render.isExactVisibleV2(bad,"allowed")).toBe(false);
  h.render.dispose();
});


it("reads staged tight bounds without scanning geometry, keeps caller mutations private, and refreshes changed bases",()=>{
  const h=v2Setup(),view=h.binding.view;
  // The final unused vertex is deliberately outside the authored triangles.
  const first=view.caches[0]!,body={...first,positions:[...first.positions,[999,999,999] as const],
    normals:[...first.normals,[0,0,1] as const]};
  const frame={...view,caches:[body]};h.render.sync(undefined,frame);
  const mesh=h.render.group.children[0].children[0] as THREE.Mesh;
  const reads=vi.spyOn(mesh.geometry.getAttribute("position"),"getX");
  const extent=()=>h.render.selectedBodyBoundsV2(frame,body.bodyId)!;
  const a=extent();expect(a.min.toArray()).toEqual([5,0,.25]);expect(a.max.toArray()).toEqual([7,2,.25]);
  a.makeEmpty();expect(extent().getCenter(new THREE.Vector3()).toArray()).toEqual([6,1,.25]);
  h.render.group.position.z=10;expect(extent().max.z).toBe(10.25);
  expect(reads).not.toHaveBeenCalled();
  h.render.group.rotation.z=Math.PI/2;
  const rotated=extent();expect(rotated.min.x).toBeCloseTo(-2);expect(rotated.max.y).toBeCloseTo(7);
  expect(reads).toHaveBeenCalled();
  reads.mockClear();expect(extent().equals(rotated)).toBe(true);expect(reads).not.toHaveBeenCalled();
  reads.mockRestore();h.render.sync(undefined);
  expect(h.render.selectedBodyBoundsV2(frame,body.bodyId)).toBeNull();h.render.dispose();
});

it("switches all five modes on one topology and maintains the exact pick and selected material",()=>{
  const {render,binding,hit}=v2Setup();render.sync(undefined,binding.view);
  const root=render.group.children[0],surface=root.children.find(o=>o instanceof THREE.Mesh) as THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>;
  const edge=root.children.find(o=>o instanceof THREE.LineSegments) as THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>;
  const geometry=surface.geometry,edgeGeometry=edge.geometry;
  const select=hit(5.5,1.95,"body")?.pick;
  expect(select?.bodyId).toBe("real-v2-owner");
  render.setExactSelectionV2(binding.view,select);
  expect(surface.material.color.getHex()).toBe(0xffd43b);
  for(const mode of ["wireframe","shaded","rendered","ghosted","xray"] as const){
    render.setMode(mode);
    expect(surface.geometry).toBe(geometry);
    expect(edge.geometry).toBe(edgeGeometry);
    expect(hit(5.5,1.95,"body")?.pick).toEqual(select);
    expect(surface.material.colorWrite).toBe(mode!=="wireframe");
    expect(surface.material.opacity).toBe(mode==="ghosted"?.47:mode==="xray"?.19:1);
    expect(edge.material.depthTest).toBe(mode!=="xray");
  }
  render.setExactSelectionV2(binding.view);
  expect(surface.material.opacity).toBe(.19);
  render.setMode("rendered");
  expect(surface.material.roughness).toBe(.42);
  expect(edge.material.colorWrite).toBe(false);
  render.setMode("shaded");
  expect(edge.material.colorWrite).toBe(true);
  expect(surface.material.opacity).toBe(1);
  render.dispose();
});

it("reconciles 100 exact bodies and curves without rebuilding identical Three residents on a revision",()=>{
  const display=new KernelReadDisplay();
  const placement=(x:number,y=0)=>({
    origin:{x,y,z:0}, x_axis:{x:1,y:0,z:0}, y_axis:{x:0,y:1,z:0}, normal:{x:0,y:0,z:1},
  });
  const body=(i:number,width=2)=>({entityId:"body-"+i,display:{
    kind:"body",status:"ready",placement:placement(i*8),positions:[[0,0,0],[width,0,0],[width,2,0],[0,2,0]],
    normals:cache.normals,indices:cache.indices,edges:[[0,0,0],[width,0,0],[0,2,0],[0,0,0]],
    triangleFaceIds:cache.triangleFaceIds,edgeSegmentIds:cache.edgeSegmentIds,
  }});
  const curve=(i:number,length=2)=>({entityId:"curve-"+i,display:{
    kind:"curve",status:"ready",representation:"line",placement:placement(i*8,4),positions:[[0,0,0],[length,0,0]],
  }});
  const frame=(revision:number,edited=false,removed=false,documentId="incremental")=>{
    const lease={documentId,revision};
    const rows=Array.from({length:100},(_,i)=>body(removed&&i===99?100:i,edited&&i===42?4:2));
    const lines=Array.from({length:4},(_,i)=>curve(removed&&i===3?4:i));
    return projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,
      result:{op:"read",undoDepth:revision,redoDepth:0,views:[...rows,...lines]}},lease)!;
  };
  const a=frame(1);display.sync(undefined,a);
  const roots=display.group.children.filter(x=>x instanceof THREE.Group);
  const curves=display.group.children.filter(x=>x instanceof THREE.LineSegments);
  expect(roots).toHaveLength(100);expect(curves).toHaveLength(4);
  const meshes=roots.map(x=>x.children[0] as THREE.Mesh);
  const wires=roots.map(x=>x.children[1] as THREE.LineSegments);
  const objects=[...meshes,...wires,...curves];
  const geometries=objects.map(x=>x.geometry);
  const disposed=geometries.map(geometry=>{
    const fn=vi.fn();geometry.addEventListener("dispose",fn);return fn;
  });
  const camera=new THREE.OrthographicCamera(-1,6,6,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const ray=(x:number,y:number)=>new THREE.Raycaster(new THREE.Vector3(x,y,8),new THREE.Vector3(0,0,-1));
  const bodyHit=(view:typeof a,x=1,y=.2,radius=0)=>
    display.pickV2({...bindKernelViewportV2(view,()=>view),picked:vi.fn()},ray(x,y),camera,[],true,radius)?.pick;
  const first=bodyHit(a)!;
  const line=display.pickExactCurveV2(a,()=>a,ray(1,4),camera,[],true,.05)?.pick;
  expect(first.bodyId).toBe("body-0");expect(line?.entityId).toBe("curve-0");
  display.setExactSelectionV2(a,first);
  display.setExactCurveHighlightV2(a,()=>a,line);
  const fill=meshes[0].material,curveHighlight=curves[0].material;

  const b=frame(2,true);display.sync(undefined,b);
  expect(b.caches[0]).not.toBe(a.caches[0]); // Every worker read is freshly projected.
  expect(b.caches[0].positions).not.toBe(a.caches[0].positions);
  for(let i=0;i<100;i++){
    if(i===42){
      expect(roots[i].parent).toBeNull();
      expect(disposed[i]).toHaveBeenCalledTimes(1);expect(disposed[100+i]).toHaveBeenCalledTimes(1);
    }else{
      expect(roots[i].parent===display.group).toBe(true);
      expect(roots[i].children[0]).toBe(meshes[i]);expect(meshes[i].geometry).toBe(geometries[i]);
      expect(roots[i].children[1]).toBe(wires[i]);expect(wires[i].geometry).toBe(geometries[100+i]);
      expect(disposed[i]).not.toHaveBeenCalled();expect(disposed[100+i]).not.toHaveBeenCalled();
    }
  }
  expect(curves.every((item,i)=>item.parent===display.group&&item.geometry===geometries[200+i])).toBe(true);
  expect(disposed.slice(200).every(fn=>fn.mock.calls.length===0)).toBe(true);
  expect(bodyHit(a)).toBeUndefined();expect(display.ownsExactCurvePickV2(b,()=>b,line)).toBe(false);
  expect(meshes[0].material).not.toBe(fill);expect(curves[0].material).not.toBe(curveHighlight);
  const renewed=bodyHit(b)!;
  expect(renewed).toEqual({...first,revision:2});
  const edge=bodyHit(b,.015,1,.05)!;expect(edge).toMatchObject({kind:"edge",id:"opaque-left",revision:2});
  display.setExactSelectionV2(b,renewed,undefined,"subObject");
  expect(roots[0].children).toHaveLength(3);
  expect(meshes[0].material).not.toBe(fill);
  display.setExactSelectionV2(b,renewed);
  expect(meshes[0].material).toBe(fill);
  expect(roots[0].children).toHaveLength(2);
  const renewedLine=display.pickExactCurveV2(b,()=>b,ray(1,4),camera,[],true,.05)?.pick;
  expect(renewedLine).toEqual({...line,revision:2});
  display.setExactCurveHighlightV2(b,()=>b,renewedLine);expect(curves[0].material).toBe(curveHighlight);

  const planes=[new THREE.Plane(new THREE.Vector3(1,0,0),1)];
  display.clip(planes);
  const c=frame(3,true,true);display.sync(undefined,c);
  expect(roots[99].parent).toBeNull();expect(disposed[99]).toHaveBeenCalledTimes(1);
  expect(curves[3].parent).toBeNull();expect(disposed[203]).toHaveBeenCalledTimes(1);
  expect(display.isExactVisibleV2(c,"body-99")).toBe(false);
  expect(display.isExactVisibleV2(c,"curve-3")).toBe(false);
  expect(display.isExactVisibleV2(c,"body-100")).toBe(true);
  expect(display.isExactVisibleV2(c,"curve-4")).toBe(true);
  expect((meshes[0].material as THREE.Material).clippingPlanes).toBe(planes);
  expect((curves[0].material as THREE.Material).clippingPlanes).toBe(planes);
  expect(bodyHit(c)).toBeUndefined();
  expect(display.pickExactCurveV2(c,()=>c,ray(1,4),camera,[],true,.05)?.pick).toBeUndefined();
  display.clip([]);expect(bodyHit(c)?.revision).toBe(3);

  const other=frame(3,true,true,"another-doc");display.sync(undefined,other);
  expect(roots[0].parent).toBeNull();expect(curves[0].parent).toBeNull();
  expect(bodyHit(other)?.documentId).toBe("another-doc");
  display.dispose();
  for(const fn of disposed)expect(fn).toHaveBeenCalledTimes(1);
});

it("updates placement and authored ordinal IDs without reallocating unchanged body and curve buffers",()=>{
  const h=v2Setup(),a=h.binding.view,body=a.caches[0];
  const curve=curvePickView([{id:"test-line",y:2,z:.5}]).curveCaches![0]!;
  const old={...a,curveCaches:[curve]};h.render.sync(undefined,old);
  const root=h.render.group.children[0];
  const mesh=root.children[0] as THREE.Mesh;
  const line=h.render.group.children[1] as THREE.LineSegments;
  const oldGeometry=[mesh.geometry,line.geometry];
  const origin={x:1,y:0,z:.25};
  const movedBody={...body,placement:{...body.placement,origin},triangleFaceIds:["first-now","second-now"],edgeSegmentIds:["new-edge","left-now"]};
  const movedCurve={...curve,placement:{...curve.placement,origin:{x:1,y:2.5,z:.5}}};
  const next={...old,revision:6,caches:[movedBody],curveCaches:[movedCurve]};
  h.render.sync(undefined,next);
  expect(h.render.group.children[0]).toBe(root);expect(h.render.group.children[1]).toBe(line);
  expect(mesh.geometry).toBe(oldGeometry[0]);expect(line.geometry).toBe(oldGeometry[1]);
  const bounds=h.render.selectedBodyBoundsV2(next,body.bodyId);
  expect(bounds?.min.toArray()).toEqual([1,-2,.25]);expect(bounds?.max.toArray()).toEqual([3,0,.25]);
  const binding={...bindKernelViewportV2(next,()=>next),picked:vi.fn()};
  const ray=new THREE.Raycaster(new THREE.Vector3(1.6,-.1,8),new THREE.Vector3(0,0,-1));
  expect(h.render.pickV2(binding,ray,h.t.camera,[],true,0)?.pick?.id).toBe("second-now");
  const hit=h.render.pickExactCurveV2(next,()=>next,h.t.ray(1.5,2.5),h.t.camera,[],true,.05);
  expect(hit?.point).toMatchObject({x:1.5,y:2.5,z:.5});

  const rotated={...movedBody,placement:{...movedBody.placement,
    x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0}}};
  const stretched={...movedCurve,positions:[[0,0,0],[2,0,0]] as const};
  const newer={...next,revision:7,caches:[rotated],curveCaches:[stretched]};
  const retire=vi.fn();line.geometry.addEventListener("dispose",retire);
  const expired=h.render.maskV2(next,body.bodyId)!;expired.hide();
  expect(h.render.isExactVisibleV2(next,body.bodyId)).toBe(false);
  h.render.sync(undefined,newer);
  expect(h.render.group.children[0]).toBe(root);
  expect(mesh.geometry).toBe(oldGeometry[0]);
  expect(retire).toHaveBeenCalledTimes(1);
  expect(line.parent).toBeNull();
  expect(h.render.selectedBodyBoundsV2(newer,body.bodyId)?.max.toArray()).toEqual([3,2,.25]);
  expired.hide(); // old preview cannot mask a reused committed resident
  expect(h.render.isExactVisibleV2(newer,body.bodyId)).toBe(true);
  const freshRay=h.t.ray(2.5,2.5);
  expect(h.render.pickExactCurveV2(newer,()=>newer,freshRay,h.t.camera,[],true,.05)?.pick?.entityId).toBe(curve.entityId);
  const rewind={...newer,revision:1};
  h.render.sync(undefined,rewind);
  expect(root.parent).toBeNull(); // same ID with a regressed revision is not a continuation
  h.render.dispose();
});

it("refits native layer styles and clipping without replacing any unchanged root model geometry",()=>{
  const h=v2Setup(),base=h.binding.view,moving=base.caches[0]!;
  const curve=curvePickView([{id:"native-curve",y:2.8,z:.5}]).curveCaches![0]!;
  const original=[64,128,192,0] as const,other=[255,0,0,0] as const;
  const layer={id:"layer",name:"layer",parent:null,visible:true,locked:false,material:null,color:original,
    plot_color:original,plot_weight_mm:0,expanded:true};
  const row=(id:string)=>({id,name:id,entityId:id,owner:{kind:"model" as const},mode:"normal" as const,
    layer:layer.id,material:null,material_source:"layer" as const});
  const documentGraph={status:"ready" as const,metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],
    definitions:[],instances:[],definitionViews:[],layers:[layer],objects:[row(moving.bodyId),row(curve.entityId)]};
  const a={...base,documentGraph,curveCaches:[curve]};
  h.render.sync(undefined,a);
  const root=h.render.group.children.find(x=>x instanceof THREE.Group&&x.matrixAutoUpdate===false)!;
  const mesh=root.children[0] as THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>;
  const wire=h.render.group.children.find(x=>x instanceof THREE.LineSegments) as THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>;
  const oldGeometries=[mesh.geometry,wire.geometry],oldMaterials=[mesh.material,wire.material];
  expect(oldMaterials.map(m=>m.color.getHex())).toEqual([0x4080c0,0x4080c0]);
  const retired=oldMaterials.map(m=>{const fn=vi.fn();m.addEventListener("dispose",fn);return fn;});
  const planes=[new THREE.Plane(new THREE.Vector3(1,0,0),1)];
  h.render.clip(planes);
  const b={...a,revision:a.revision+1,documentGraph:{...documentGraph,layers:[{...layer,color:other,visible:false,locked:true}]}};
  h.render.sync(undefined,b);
  expect(root.parent).toBe(h.render.group);
  expect(wire.parent).toBe(h.render.group);
  expect(mesh.geometry).toBe(oldGeometries[0]);expect(wire.geometry).toBe(oldGeometries[1]);
  expect(mesh.material.color.getHex()).toBe(0xff0000);expect(wire.material.color.getHex()).toBe(0xff0000);
  expect(mesh.material.clippingPlanes).toBe(planes);expect(wire.material.clippingPlanes).toBe(planes);
  expect(h.render.isExactVisibleV2(b,moving.bodyId)).toBe(false);
  expect(h.render.isExactVisibleV2(b,curve.entityId)).toBe(false);
  for(const fn of retired)expect(fn).toHaveBeenCalledTimes(1);

  const c={...b,revision:b.revision+1,documentGraph:{...b.documentGraph,layers:[{...b.documentGraph.layers[0],visible:true}]}};
  h.render.sync(undefined,c);h.render.clip([]);
  expect(h.render.isExactVisibleV2(c,curve.entityId)).toBe(true);
  expect(h.render.pickExactCurveV2(c,()=>c,h.t.ray(0,2.8),h.t.camera,[],true,.05)).toEqual({claimed:true});
  expect(h.render.isExactVisibleV2(c,moving.bodyId)).toBe(true);
  expect(h.render.pickV2({...bindKernelViewportV2(c,()=>c),picked:vi.fn()},h.t.ray(5.5,1.95),h.t.camera,[],true,0))
    .toEqual({claimed:true});
  h.render.dispose();
});

it("allows committed preview-masked bodies to be subtracted by a Rhino window without exposing a body pick",()=>{
  const {render,binding,sync}=v2Setup();
  sync();
  const camera=new THREE.OrthographicCamera(4,8,3,-1,.1,20);
  camera.position.z=8;camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const area={startX:90,startY:90,curX:310,curY:310};
  const test=(subtract=false,allowBody=allow)=>
    render.computeExactMarqueeSelection(binding,area,camera,pane,allowBody,allow,allow,subtract).bodies;
  const mask=render.maskV2(binding.view,"real-v2-owner")!;
  mask.hide();
  expect(render.isExactVisibleV2(binding.view,"real-v2-owner")).toBe(false);
  expect(test()).toEqual([]);
  expect(test(true).map(b=>b.bodyId)).toEqual(["real-v2-owner"]);
  expect(binding.faceEditSelection(test(true))).toBeUndefined();
  expect(test(true,()=>false)).toEqual([]);
  render.group.visible=false;
  expect(test(true)).toEqual([]);
  render.group.visible=true;
  mask.restore();
  expect(test().map(b=>b.bodyId)).toEqual(["real-v2-owner"]);
  render.dispose();
});

it("continues a confirmed native edit with fresh resident proofs for all mixed roots and the actual remapped topology ID",()=>{
  const display=new KernelReadDisplay(),scene=new THREE.Scene();scene.add(display.group);
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const body={bodyId:"existing-solid",placement,positions:cache.positions,normals:cache.normals,indices:cache.indices,
    edges:cache.edges,triangleFaceIds:["native-f1","native-f2"],edgeSegmentIds:["native-e1","native-e2"],topologyVertices:[{id:"native-v1",position:[0,0,0] as const},{id:"native-v2",position:[2,2,0] as const}]};
  const before:KernelReadProjectionV2={documentId:"retained-edit",revision:1,undoDepth:1,redoDepth:0,unavailable:[],caches:[body],
    curveCaches:[{entityId:"existing-line",representation:"line",placement,positions:[[0,0,0],[1,2,0]]}],
    pointCaches:[{entityId:"existing-point",point:{x:2,y:3,z:4}}]};
  let lease={documentId:before.documentId,revision:before.revision};
  const bind=(view:KernelReadProjectionV2)=>{
    const base=bindKernelViewportV2(view,()=>lease);
    return {...base,...bindExactSubobjectEditV2(base,()=>lease),picked:vi.fn(),curve:{readLease:()=>lease,picked:vi.fn()}};
  };
  try{
    display.sync(undefined,before);
    const oldBinding=bind(before),oldFace=oldBinding.resolve(before.caches[0],"face",0)!;
    expect(oldBinding.owns(oldFace)).toBe(true);
    // Native preserved topology ID is the same but its tessellation ordinal is now different.
    const after:KernelReadProjectionV2={...before,revision:2,undoDepth:2,caches:[{...body,indices:[...body.indices.slice(3),...body.indices.slice(0,3)],
      topologyVertices:[...body.topologyVertices].reverse(),triangleFaceIds:["native-f2","native-f1"]}]};
    lease={...lease,revision:2};const binding=bind(after),allow=()=>true;
    const mixed={target:lease,roots:{bodies:["existing-solid"],curves:["existing-line"],points:["existing-point"]},subObjects:[]};
    expect(display.rebindEditedSelectionV2(binding,mixed,allow,allow)).toBeUndefined();
    display.sync(undefined,after);
    expect(oldBinding.owns(oldFace)).toBe(false);
    const retained=display.rebindEditedSelectionV2(binding,mixed,allow,allow)!;
    expect(retained.bodies.map(p=>p.bodyId)).toEqual(["existing-solid"]);
    expect(retained.curves.map(p=>p.entityId)).toEqual(["existing-line"]);
    expect(retained.points.map(p=>p.entityId)).toEqual(["existing-point"]);
    expect(binding.ownsBody(retained.bodies[0])).toBe(true);
    expect(binding.ownsCurve(retained.curves[0])).toBe(true);
    expect(binding.ownsPoint(retained.points[0])).toBe(true);
    expect(display.rebindEditedSelectionV2(binding,mixed,allow,id=>id!=="existing-line")).toBeUndefined();
    const components={target:lease,roots:{bodies:[],curves:[],points:[]},
      subObjects:[{bodyId:"existing-solid",kind:"face" as const,id:"native-f1"},{bodyId:"existing-solid",kind:"edge" as const,id:"native-e2"},{bodyId:"existing-solid",kind:"vertex" as const,id:"native-v1"}]};
    const next=display.rebindEditedSelectionV2(binding,components,allow,allow)!;
    expect(next.subObjects).toEqual(components.subObjects.map(p=>({...lease,...p})));
    expect(next.subObjects[0]).not.toBe(oldFace);
    expect(next.subObjects.every(p=>binding.owns(p)&&!binding.ownsBody(p))).toBe(true);
    expect(binding.owns({...next.subObjects[0]})).toBe(false);
    expect(display.rebindEditedSelectionV2(binding,{...components,subObjects:[{...components.subObjects[0],id:"deleted"}]},allow,allow)).toBeUndefined();
    expect(display.rebindEditedSelectionV2(binding,{...components,target:{...lease,revision:1}},allow,allow)).toBeUndefined();
    expect(display.rebindEditedSelectionV2(binding,components,()=>false,allow)).toBeUndefined();
  }finally{display.dispose();}
});

it("uses only visible native topology vertex IDs at the Ctrl+Shift aperture, not render vertices",()=>{
  const t=setup(),lease={documentId:"vertex-scene",revision:3};
  const placement={origin:{x:0,y:2,z:0},x_axis:{x:0,y:-1,z:0},y_axis:{x:1,y:0,z:0},normal:{x:0,y:0,z:1}};
  const body=projectKernelBodyDisplayV2("native-body",{...cache,kind:"body",status:"ready",placement,
    topologyVertices:[{id:"not-a-mesh-index",position:[0,0,0]},{id:"back",position:[0,0,-1]}]})!;
  const view={...lease,caches:[body],unavailable:[],undoDepth:1,redoDepth:0};
  const v=bindKernelViewportV2(view,()=>lease),binding={...v,...bindExactSubobjectEditV2(v,()=>lease),picked:vi.fn()};
  t.display.sync(undefined,view);
  const pick=(x:number,y:number,r=.05)=>t.display.pickV2(binding,t.ray(x,y),t.camera,[],true,r)?.pick;
  const vertex=pick(.012,1.984);
  expect(vertex).toMatchObject({kind:"vertex",id:"not-a-mesh-index",bodyId:"native-body"});
  expect(binding.owns(vertex!)).toBe(true);
  expect(exactSubGripFrameV2(body,vertex!)?.center).toEqual([0,2,0]);
  expect(pick(.012,1.984,0)?.kind).toBe("face");
  expect(pick(.01,.01)?.kind).not.toBe("vertex");
  // A near-silhouette foreign foreground covers the vertex itself, even
  // though the pointer ray at the adjacent face misses that foreground.
  const cover=new THREE.Mesh(new THREE.PlaneGeometry(.01,.01),new THREE.MeshBasicMaterial());
  cover.position.set(0,2,.02);cover.updateMatrixWorld(true);
  expect(t.display.pickV2(binding,t.ray(.012,1.984),t.camera,[cover],true,.05)?.pick?.kind).not.toBe("vertex");
  cover.geometry.dispose();cover.material.dispose();
  t.display.setExactSelectionV2(view,vertex,undefined,"subObject");
  expect(t.display.group.getObjectByName("exact-selected-vertex")).toBeDefined();
  t.display.dispose();
});

it("keeps a renderable body but never mints duplicate, malformed or missing vertex IDs",()=>{
  const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
  const base={...cache,kind:"body",status:"ready",placement};
  for(const bad of [undefined,[{id:"A",position:[1,2,NaN]}],[{id:"A",position:[1,2,3]},{id:"A",position:[2,3,4]}]]){
    const body=projectKernelBodyDisplayV2("root",{...base,topologyVertices:bad})!;
    expect(body.positions).toEqual(cache.positions);expect(body.topologyVertices).toBeUndefined();
    const view={documentId:"valid-body",revision:0,caches:[body],undoDepth:0,redoDepth:0,unavailable:[]};
    const binding=bindKernelViewportV2(view,()=>view);
    expect(binding.resolve(body,"vertex",0)).toBeUndefined();expect(binding.resolve(body,"face",0)?.id).toBe("opaque-first");
  }
});

it("batches 5000 opaque native CAD lines only during drawing, preserving exact pick IDs, highlight and clipping",()=>{
  const h=curvePicker(Array.from({length:5000},(_,i)=>({id:"cad-"+i,y:i*.25,z:0})));
  const originals=[...h.renderer.group.children],source=originals[0] as THREE.Line;
  const draw=()=>h.renderer.group.children.filter(o=>o instanceof THREE.Line);
  const first=h.renderer.renderCurves(draw);
  expect(first.length).toBeLessThan(100);
  expect(first.reduce((n,line)=>n+line.geometry.getAttribute("position").count,0)).toBe(10000);
  expect(h.renderer.group.children).toEqual(originals);
  expect(h.renderer.renderCurves(draw)).toEqual(first);
  const pick=h.pick(0,0,[])?.pick;
  expect(pick?.entityId).toBe("cad-0");
  h.renderer.setExactCurveHighlightV2(h.view,h.lease,pick);
  const selected=h.renderer.renderCurves(draw);
  expect(selected.some(line=>line.material===source.material)).toBe(true);
  expect(h.renderer.ownsExactCurvePickV2(h.view,h.lease,pick)).toBe(true);
  const selectedMaterial=source.material;
  h.renderer.setNativeBatchGhost(h.view,{lease:lineLease,bodies:[],curves:[h.view.curveCaches![0]],points:[],trimSources:["cad-0"]});
  expect(h.renderer.renderCurves(draw)).toEqual(originals);
  expect((source.material as THREE.Material).colorWrite).toBe(false);
  expect(h.renderer.group.getObjectByName("exact-native-batch-preview")).toBeTruthy();
  h.renderer.setNativeBatchGhost();
  expect(source.material).toBe(selectedMaterial);
  expect(h.renderer.renderCurves(draw).length).toBeLessThan(100);
  expect(h.renderer.group.getObjectByName("exact-native-batch-preview")).toBeUndefined();
  h.renderer.clip([new THREE.Plane(new THREE.Vector3(0,1,0),0)]);
  expect(h.renderer.renderCurves(draw)).toEqual(originals);
  h.renderer.clip([]);
  expect(h.renderer.renderCurves(draw).length).toBeLessThan(100);
  h.renderer.sync(undefined,{...h.view,revision:8,curveCaches:h.view.curveCaches?.slice(0,1)});
  expect(h.renderer.renderCurves(draw)).toEqual([source]);
  expect(h.renderer.ownsExactCurvePickV2(h.view,h.lease,pick)).toBe(false);
  h.renderer.dispose();
});

it("keeps the far native CAD origin and every chain segment when creating a render-only batch",()=>{
  const view=curvePickView(Array.from({length:520},(_,i)=>({id:"survey-"+i,y:i*.125,z:0})));
  const curveCaches=view.curveCaches!.map((row,i)=>({...row,
    placement:{...row.placement,origin:{x:40_000_000+.125,y:-5_000_000+i*.125,z:3}},
    representation:"nurbs_polyline" as const,positions:[[0,0,0],[.125,.25,0],[.5,.25,.25]] as const}));
  const render=new KernelReadDisplay();
  render.sync(undefined,{...view,curveCaches});
  const segments=render.renderCurves(()=>render.group.children.flatMap(o=>{
    if(!(o instanceof THREE.LineSegments))return [];
    const p=o.geometry.getAttribute("position");
    return Array.from({length:p.count},(_,i)=>o.localToWorld(new THREE.Vector3().fromBufferAttribute(p,i)).toArray());
  }));
  expect(segments).toHaveLength(520*4);
  expect(segments.slice(0,4)).toEqual([
    [40_000_000.125,-5_000_000,3],[40_000_000.25,-4_999_999.75,3],
    [40_000_000.25,-4_999_999.75,3],[40_000_000.625,-4_999_999.75,3.25],
  ]);
  expect(render.group.children).toHaveLength(520);
  render.dispose();
});

it("uses the native CAD index on a warm Perspective click without shrinking the far screen aperture",()=>{
  const h=curvePicker(Array.from({length:5000},(_,i)=>({id:"far-"+i,y:i?10+i*.25:.7,z:0})));
  const camera=new THREE.PerspectiveCamera(60,1,1,10000);
  camera.position.z=100;camera.updateMatrixWorld();
  const ray=new THREE.Raycaster();
  ray.setFromCamera(new THREE.Vector2(0,0),camera);
  const pick=()=>h.renderer.pickExactCurveV2(h.view,h.lease,ray,camera,[],true,.01,{px:8,paneHeight:600});
  expect(pick()?.pick?.entityId).toBe("far-0");
  const spy=vi.spyOn(THREE.Object3D.prototype,"updateWorldMatrix");
  try{
    expect(pick()?.pick?.entityId).toBe("far-0");
    expect(spy.mock.calls.length).toBeLessThan(40);
  }finally{spy.mockRestore();h.renderer.dispose();}
});

it("refreshes native CAD batches for hidden layers and restores original wire styling on cold revision replay",()=>{
  const view=curvePickView(Array.from({length:520},(_,i)=>({id:"layer-"+i,y:i*.125,z:0})));
  const render=new KernelReadDisplay(),color=[255,255,255,0] as const;
  const layer=(id:string,visible:boolean)=>({id,name:id,parent:null,visible,locked:false,material:null,color,plot_color:color,plot_weight_mm:0,expanded:true});
  const objects=view.curveCaches!.map((r,i)=>({id:r.entityId,name:r.entityId,entityId:r.entityId,
    owner:{kind:"model" as const},mode:"normal" as const,layer:i?"visible":"toggle",material:null,material_source:"layer" as const}));
  const graph={status:"ready" as const,metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],
    definitions:[],instances:[],definitionViews:[],layers:[layer("visible",true),layer("toggle",true)],objects};
  const original={...view,documentGraph:graph};
  render.sync(undefined,original);
  const count=()=>render.renderCurves(()=>render.group.children.reduce((sum,o)=>sum+
    (o instanceof THREE.Line&&o.visible?o.geometry.getAttribute("position").count:0),0));
  expect(count()).toBe(1040);
  const source=render.group.children.find(o=>o instanceof THREE.Line)!;
  const hidden={...original,revision:8,documentGraph:{...graph,layers:[layer("visible",true),layer("toggle",false)]}};
  render.sync(undefined,hidden);
  expect(count()).toBe(1038);
  expect(render.isExactVisibleV2(hidden,"layer-0")).toBe(false);
  expect(source.visible).toBe(false);
  const reopened={...original,revision:9};
  render.sync(undefined,reopened);
  expect(count()).toBe(1040);
  expect(source.visible).toBe(true);
  expect(render.isExactVisibleV2(reopened,"layer-0")).toBe(true);
  render.dispose();
});

it("renders exact native Zebra stripes without changing the authoritative surface or its clipping",()=>{
  const {render,binding}=v2Setup(), body=binding.view.caches[0]!;
  render.sync(undefined,binding.view);
  const surface=render.renderSurface(body.bodyId)!;
  const prior=surface.material;
  render.setMode("zebra");
  const zebra=surface.children.find(child=>child.name==="native-zebra-analysis") as THREE.Mesh|undefined;
  expect(zebra?.material).toBeInstanceOf(THREE.ShaderMaterial);
  expect(zebra?.geometry).toBe(surface.geometry);
  expect(render.renderSurface(body.bodyId)).toBe(surface);
  expect(surface.material).toBe(prior);
  const planes=[new THREE.Plane(new THREE.Vector3(0,0,1),0)];
  render.clip(planes);
  expect((zebra?.material as THREE.ShaderMaterial).clippingPlanes).toBe(planes);
  render.setMode("shaded");
  expect(surface.children).not.toContain(zebra);
  expect(surface.material).toBe(prior);
  render.dispose();
});

it("uses only opted-in native principal samples for heatmaps and restores on exit",async()=>{
  const {render,binding}=v2Setup(), view=binding.view, body=view.caches[0]!;
  const send=vi.fn(async(input:string)=>{
    const q=JSON.parse(input);
    expect(q).toMatchObject({op:"query_surface_curvature",documentId:view.documentId,
      expectedRevision:view.revision,bodyIds:[body.bodyId],chordTolerance:0.001});
    return {kind:"reply" as const,output:JSON.stringify({ok:true,documentId:view.documentId,revision:view.revision,
      result:{op:q.op,bodies:[{bodyId:body.bodyId,vertexCount:4,principal:[[-2,3],[0,0],[-2,-1],[-1,0]]}]}})};
  });
  registerNativeCurvatureReadV2(view,send,()=>true,0.001);
  render.sync(undefined,view);
  const surface=render.renderSurface(body.bodyId)!;
  const prior=surface.geometry.getAttribute("position");
  expect(send).not.toHaveBeenCalled();
  render.setMode("curvature-gaussian");
  const read=()=>surface.children.find(c=>c.name==="native-curvature-analysis") as THREE.Mesh|undefined;
  await vi.waitFor(()=>expect(read()).toBeInstanceOf(THREE.Mesh));
  expect(read()!.geometry.getAttribute("position").array).toBe(prior.array);
  const colors=()=>Array.from(read()!.geometry.getAttribute("color").array);
  const gaussian=colors();
  for(const mode of ["curvature-mean","curvature-minimum","curvature-maximum"] as const){
    render.setMode(mode);
    expect(colors()).not.toEqual(gaussian);
  }
  expect(send).toHaveBeenCalledTimes(1);
  render.setMode("shaded");
  expect(read()).toBeUndefined();
  expect(surface.geometry.getAttribute("color")).toBeUndefined();
  render.dispose();
});

it("wakes the painted four-pane viewport only for current native curvature",async()=>{
  const {render:unused,binding}=v2Setup();
  unused.dispose();
  const wake=vi.fn(), render=new KernelReadDisplay(wake), view=binding.view, body=view.caches[0]!;
  const newer={...view,revision:view.revision+1};
  const reply=(revision:number)=>({kind:"reply" as const,output:JSON.stringify({ok:true,documentId:view.documentId,revision,
    result:{op:"query_surface_curvature",bodies:[{bodyId:body.bodyId,vertexCount:4,principal:[0,0]}]}})});
  let resolveOld!:(value:ReturnType<typeof reply>)=>void;
  const old=vi.fn(()=>new Promise<ReturnType<typeof reply>>(resolve=>{resolveOld=resolve;}));
  registerNativeCurvatureReadV2(view,old,()=>true,0.001);
  registerNativeCurvatureReadV2(newer,async()=>reply(newer.revision),()=>true,0.001);
  render.sync(undefined,view);
  render.setMode("curvature-gaussian");
  render.sync(undefined,newer);
  await vi.waitFor(()=>expect(wake).toHaveBeenCalledTimes(1));
  const surface=render.renderSurface(body.bodyId)!;
  const overlay=()=>surface.children.find(child=>child.name==="native-curvature-analysis");
  const current=overlay();
  expect(current).toBeDefined();
  resolveOld(reply(view.revision));
  await new Promise(resolve=>setTimeout(resolve,0));
  expect(wake).toHaveBeenCalledTimes(1);
  expect(overlay()).toBe(current);
  render.dispose();
});

it("reuses native occurrence root, bucket buffers and current leases on visibility and graph updates",()=>{
  const {render,binding}=v2Setup(),base=binding.view,prototype=base.caches[0]!;
  const layer={id:"layer",name:"Layer",parent:null,visible:true,locked:false,material:null,
    color:[37,67,97,0] as const,plot_color:[0,0,0,0] as const,plot_weight_mm:0,expanded:true};
  const style={name:"Member",mode:"normal" as const,layer:"layer",material:null,material_source:"layer" as const};
  const instance=(n:number)=>({...style,id:"root-"+n,owner:{kind:"model" as const},definition:"unit",
    native_transform:[[1,0,0,n*3],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const,
    metre_transform:[[1,0,0,n*3],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const});
  const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],layers:[layer],
    definitions:[{id:"unit",name:"Unit",description:"",url:"",url_tag:"",units:0,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    instances:Array.from({length:100},(_,i)=>instance(i)),
    objects:[{...style,id:"member",owner:{kind:"definition",id:"unit"},mode:"definition_member",entityId:prototype.bodyId}],
    definitionViews:[{objectId:"member",cache:prototype}]};
  const a={...base,caches:[],documentGraph:graph};
  render.sync(undefined,a);
  const root=render.group.getObjectByName("Exact native block instances")!;
  const findMesh=()=>{let mesh:THREE.InstancedMesh|undefined;root.traverse(o=>{if(o instanceof THREE.InstancedMesh)mesh=o;});return mesh!;};
  const mesh=findMesh(),attribute=mesh.instanceMatrix,geometry=mesh.geometry;
  const dispose=vi.fn();geometry.addEventListener("dispose",dispose);
  const planes=[new THREE.Plane(new THREE.Vector3(1,0,0),1)];
  render.clip(planes);
  const b={...a,revision:a.revision+1,documentGraph:{...graph,layers:[{...layer,visible:false}]}};
  render.sync(undefined,b);
  expect(root.parent).toBe(render.group);expect(findMesh()).toBe(mesh);expect(mesh.count).toBe(0);
  const c={...b,revision:b.revision+1,documentGraph:{...graph,definitionViews:[{objectId:"member",cache:structuredClone(prototype)}]}};
  render.sync(undefined,c);
  expect(root.parent).toBe(render.group);expect(findMesh()).toBe(mesh);expect(mesh.count).toBe(100);
  expect(mesh.geometry).toBe(geometry);expect(mesh.instanceMatrix).toBe(attribute);
  expect((mesh.material as THREE.Material).clippingPlanes).toBe(planes);
  expect(dispose).not.toHaveBeenCalled();
  render.clip([]);
  const rewind={...c,revision:a.revision};
  render.sync(undefined,rewind);
  expect(root.parent).toBeNull();expect(dispose).toHaveBeenCalledTimes(1);
  render.dispose();
});

it("typed edge aperture scales with actual perspective depth and keeps true occluded edges out",()=>{
  const display=new KernelReadDisplay(),lease={documentId:"typed-perspective",revision:1};
  const panel=(id:string,x:number,z:number,size:number)=>{
    const placement={origin:{x,y:0,z},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
    const h=size/2,points=[[-h,-h,0],[h,-h,0],[h,h,0],[-h,h,0]] as [number,number,number][];
    return {bodyId:id,placement,positions:points,normals:Array.from({length:4},()=>[0,0,1] as [number,number,number]),
      indices:[0,1,2,0,2,3],triangleFaceIds:["face","face"],edges:[points[0]!,points[1]!],edgeSegmentIds:["native-edge"]};
  };
  // Force the existing retained broad-phase index without changing topology.
  const view={...lease,caches:[panel("near",-3,-10,2),panel("far",20,-100,20),
    ...Array.from({length:128},(_,i)=>panel("other-"+i,500+i*5,-10,1))],unavailable:[],undoDepth:0,redoDepth:0};
  const base=bindKernelViewportV2(view,()=>lease),binding={...base,...bindExactSubobjectEditV2(base,()=>lease),
    componentPicking:"edge" as const,exclusiveComponentPicking:true,picked:vi.fn()};
  display.sync(undefined,view);
  const camera=new THREE.PerspectiveCamera(60,1,.1,200);camera.updateProjectionMatrix();camera.updateMatrixWorld();
  const click=(x:number,y:number,z:number,px:number,ordinary:THREE.Object3D[]=[])=>{
    const ndc=new THREE.Vector3(x,y,z).project(camera),ray=new THREE.Raycaster();
    ray.setFromCamera(new THREE.Vector2(ndc.x,ndc.y-2*px/1000),camera);
    return display.pickV2(binding,ray,camera,ordinary,true,.104,false,{px:9,paneHeight:1000})?.pick;
  };
  try{
    expect(click(-3,-1,-10,7)).toMatchObject({bodyId:"near",kind:"edge",id:"native-edge"});
    expect(click(20,-10,-100,7)).toMatchObject({bodyId:"far",kind:"edge",id:"native-edge"});
    expect(click(20,-10,-100,11)).toBeUndefined();
    const cover=new THREE.Mesh(new THREE.PlaneGeometry(2,2),new THREE.MeshBasicMaterial({side:THREE.DoubleSide}));
    cover.position.set(10,-5,-50);cover.updateMatrixWorld(true);
    expect(click(20,-10,-100,7,[cover])).toBeUndefined();
    cover.geometry.dispose();cover.material.dispose();
  }finally{display.dispose();}
});

import * as THREE from "three";
import { afterEach,expect,it,vi } from "vitest";
import { buildGumballExtrudeGhost,clearExtrudeGhost,mountViewportGumball,syncGumballGeometry } from "./viewportGumballController";
import { PointerOwner } from "./pointerOwner";
import type { ModelingAids } from "../types/blueprint";

afterEach(()=>vi.unstubAllGlobals());
function fixture() {
  const win=new EventTarget(), canvas=Object.assign(new EventTarget(),{style:{}}) as unknown as HTMLElement;
  vi.stubGlobal("window",win);
  const camera=new THREE.OrthographicCamera(-10,10,10,-10,.1,100);
  camera.position.z=10;camera.updateMatrixWorld(true);
  const owner=new PointerOwner(),scene=new THREE.Scene(),onClick=vi.fn(),resetCenter=vi.fn(),onCommit=vi.fn();
  const mounted=mountViewportGumball({scene,owner,domElement:canvas,toNdc:(x,y)=>new THREE.Vector2(x/400,-y/300),
    getCamera:()=>camera,isCopy:()=>false,centerDragging:()=>false,resetCenter,onClick,onCommit});
  return {...mounted,owner,scene,camera,canvas,win,onClick,onCommit,resetCenter};
}

it("registers the handle first and opens numeric input once without committing the click",()=>{
  const t=fixture();
  t.gumball.setEnabled(true);t.gumball.update(t.camera);
  const ordinary=vi.fn();
  t.canvas.addEventListener("pointerdown",ordinary);
  vi.spyOn(t.gumball,"pick").mockReturnValue({kind:"move",axisIndex:0,axisLocal:new THREE.Vector3(1,0,0)});
  const event=(kind:string)=>Object.assign(new Event(kind,{cancelable:true}),{
    pointerId:1,pointerType:"mouse",button:0,clientX:60,clientY:0,
  });
  t.canvas.dispatchEvent(event("pointerdown"));
  expect(t.owner.owns("gumball",1)).toBe(true);
  expect(ordinary).not.toHaveBeenCalled();
  t.win.dispatchEvent(event("pointerup"));
  t.win.dispatchEvent(event("pointerup"));
  expect(t.owner.mode).toBe("idle");
  expect(t.onClick).toHaveBeenCalledTimes(1);
  expect(t.onCommit).not.toHaveBeenCalled();
  t.gumball.dispose();
});

it("aligns a mounted pivot to the visible face, then invalidates the custom center on reset",()=>{
  const {gumball,pivot}=fixture();
  const customPivot={current:{ids:"m:body",position:new THREE.Vector3(99,0,0)}};
  const selected=new THREE.Object3D(); selected.position.set(5,0,0);
  const host={
    g:gumball,pivot,aids:{gumball:true,gridSnap:false,ortho:false} as ModelingAids,
    interactiveSession:false,dragging:false,settings:{space:"world",resetVersion:0},
    resetVersion:{current:0},customPivot,selectedMeshIds:["body"],lockedMeshIds:[],
    selectedCurveIds:[],lockedCurveIds:[],curves:[],auxiliary:()=>undefined,
    records:[{id:"body",object:selected,box:new THREE.Box3(new THREE.Vector3(),new THREE.Vector3(2,2,2))}],
  };
  syncGumballGeometry(host);
  expect(pivot.position.toArray()).toEqual([99,0,0]);
  syncGumballGeometry({...host,settings:{...host.settings,resetVersion:1}});
  expect(customPivot.current).toBeNull();
  expect(pivot.position.toArray()).toEqual([6,1,1]);
  syncGumballGeometry({...host,settings:{...host.settings,space:"object",resetVersion:1},subObjectSelection:{
    meshId:"body",centroid:[3,4,5],normal:[0,1,0],kind:"face",triangleIndices:[0],vertexIndices:[0,1,2],area:1,
  }});
  expect(pivot.position.toArray()).toEqual([3,4,5]);
  expect(new THREE.Vector3(0,0,1).applyQuaternion(pivot.quaternion).y).toBeCloseTo(1);
  syncGumballGeometry({...host,settings:{...host.settings,space:"world",resetVersion:1},subObjectSelection:{
    meshId:"body",centroid:[3,4,5],normal:[0,1,0],kind:"face",triangleIndices:[0],vertexIndices:[0,1,2],area:1,
  }});
  expect(pivot.quaternion.angleTo(new THREE.Quaternion())).toBeCloseTo(0);
  syncGumballGeometry({...host,settings:{...host.settings,space:"object",resetVersion:1},exactSubGrip:{
    center:[1,2,3],normal:[0,1,0],tangent:[1,0,0],
  }});
  expect(pivot.position.toArray()).toEqual([1,2,3]);
  expect(new THREE.Vector3(0,0,1).applyQuaternion(pivot.quaternion).y).toBeCloseTo(1);
  syncGumballGeometry({...host,settings:{...host.settings,space:"world",resetVersion:1},exactSubGrip:{
    center:[1,2,3],normal:[0,1,0],tangent:[1,0,0],
  }});
  expect(pivot.quaternion.angleTo(new THREE.Quaternion())).toBeCloseTo(0);
  const rotated=new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0,0,1),Math.PI/4);
  syncGumballGeometry({...host,selectedMeshIds:[],settings:{...host.settings,space:"object"},
    auxiliary:()=>[2,2,2],auxiliaryQuaternion:()=>rotated});
  expect(pivot.quaternion.angleTo(rotated)).toBeCloseTo(0);
  syncGumballGeometry({...host,selectedMeshIds:[],settings:{...host.settings,space:"world"},
    auxiliary:()=>[2,2,2],auxiliaryQuaternion:()=>rotated});
  expect(pivot.quaternion.angleTo(new THREE.Quaternion())).toBeCloseTo(0);
  gumball.dispose();
});

it("lays out the display-only extrusion guide and clears only its own ghosts",()=>{
  const group=new THREE.Group(), pivot=new THREE.Object3D(), other=new THREE.Object3D();
  group.add(other);pivot.position.set(1,2,3);
  buildGumballExtrudeGhost({group,pivot,curveIds:[],curves:[],profile:"rhino",meshIds:[],meshes:new Map()},4,new THREE.Vector3(0,0,1));
  const ghost=group.getObjectByName("gumball_extrude_guide") as THREE.Line;
  expect(Array.from(ghost.geometry.getAttribute("position").array)).toEqual([1,2,3,1,2,7]);
  const dispose=vi.spyOn(ghost.geometry,"dispose");
  clearExtrudeGhost(group);
  expect(dispose).toHaveBeenCalledTimes(1);
  expect(group.children).toEqual([other]);
});

it("enables all visible exact extrusion axes, never flags them as legacy surface leases",()=>{
  const {gumball,pivot,camera}=fixture();
  syncGumballGeometry({
    g:gumball,pivot,aids:{gumball:true,gridSnap:false,ortho:false} as ModelingAids,
    interactiveSession:false,dragging:false,settings:{space:"world",resetVersion:0},
    resetVersion:{current:0},customPivot:{current:null},selectedMeshIds:[],lockedMeshIds:[],
    selectedCurveIds:[],lockedCurveIds:[],curves:[],records:[],
    auxiliaryExtrudeSelection:{targets:[{kind:"entity",id:"curve"}],bodies:[],curves:[{entityId:"curve"}]} as unknown as import("../app/exactBatchTargetsV2").ExactBatchSelectionV2,auxiliary:()=>[0,0,0],
  });
  gumball.update(camera);
  const x=gumball.root.getObjectByName("GumballExtrudeX")!;
  const y=gumball.root.getObjectByName("GumballExtrudeY")!;
  const z=gumball.root.getObjectByName("GumballExtrudeZ")!;
  expect([x.visible,y.visible,z.visible]).toEqual([true,true,false]);
  const screen=x.getWorldPosition(new THREE.Vector3()).project(camera);
  const hit=gumball.pick(screen.x*400,-screen.y*300);
  expect(hit).toMatchObject({kind:"extrude",axisIndex:0});
  expect(hit?.surfaceExtrude).toBeUndefined();
  camera.position.set(10,0,0);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  gumball.update(camera);
  expect([x.visible,y.visible,z.visible]).toEqual([false,true,true]);
  gumball.dispose();
});

it("filters planar-sheet extrusion dots by the live world, object and CPlane axes without hiding translation",()=>{
  const {gumball,pivot,camera,canvas,win,onClick}=fixture();
  camera.position.set(10,10,10);camera.lookAt(0,0,0);camera.updateMatrixWorld(true);
  const q=new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(1,0,0),Math.PI/4);
  const normal=new THREE.Vector3(0,0,1).applyQuaternion(q).toArray();
  const selection=(normal:readonly [number,number,number])=>({targets:[{kind:"entity",id:"sheet"}],bodies:[{bodyId:"sheet",planarSheet:true,planarSheetNormal:normal}],curves:[]}) as unknown as import("../app/exactBatchTargetsV2").ExactBatchSelectionV2;
  const host={g:gumball,pivot,aids:{gumball:true,gridSnap:false,ortho:false} as ModelingAids,interactiveSession:false,dragging:false,
    settings:{space:"world",resetVersion:0},resetVersion:{current:0},customPivot:{current:null},
    selectedMeshIds:[],lockedMeshIds:[],selectedCurveIds:[],lockedCurveIds:[],records:[],curves:[],
    auxiliary:()=>[0,0,0] as const,auxiliaryExtrudeSelection:selection([0,0,1])};
  const dots=["X","Y","Z"].map(axis=>gumball.root.getObjectByName("GumballExtrude"+axis)!);
  const visibility=()=>dots.map(dot=>dot.visible);
  const sync=(next:typeof host)=>{syncGumballGeometry(next);gumball.update(camera);};
  try{
    sync(host);
    expect(visibility()).toEqual([false,false,true]);
    const screen=(dot:THREE.Object3D)=>{const p=dot.getWorldPosition(new THREE.Vector3()).project(camera);return [p.x*400,-p.y*300] as const;};
    expect(gumball.pick(...screen(dots[0]))?.kind).not.toBe("extrude");
    expect(gumball.pick(...screen(dots[2]))).toMatchObject({kind:"extrude",axisIndex:2});
    const click=(dot:THREE.Object3D)=>{
      const [clientX,clientY]=screen(dot);
      const event=(type:string)=>Object.assign(new Event(type,{cancelable:true}),{pointerId:1,pointerType:"mouse",button:0,clientX,clientY});
      canvas.dispatchEvent(event("pointerdown"));win.dispatchEvent(event("pointerup"));
    };
    click(dots[0]);expect(onClick.mock.calls.every(([handle])=>handle.kind!=="extrude")).toBe(true);
    onClick.mockClear();click(dots[2]);expect(onClick).toHaveBeenCalledWith(expect.objectContaining({kind:"extrude",axisIndex:2}),expect.anything(),expect.anything(),expect.anything());
    const tilted={...host,auxiliaryExtrudeSelection:selection(normal)};
    sync(tilted);expect(visibility()).toEqual([false,true,true]);
    syncGumballGeometry({...tilted,settings:{...host.settings,space:"object"},auxiliaryQuaternion:()=>q});
    gumball.update(camera);expect(visibility()).toEqual([false,false,true]);
    syncGumballGeometry({...tilted,settings:{...host.settings,space:"cplane"},
      cplane:{origin:[0,0,0],xAxis:[1,0,0],yAxis:new THREE.Vector3(0,1,0).applyQuaternion(q).toArray()}});
    gumball.update(camera);expect(visibility()).toEqual([false,false,true]);
    expect(gumball.pick(...screen(dots[2]))).toMatchObject({kind:"extrude",axisIndex:2});
  }finally{gumball.dispose();}
});
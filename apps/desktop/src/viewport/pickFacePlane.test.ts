import { pointerOrtho } from "./osnap";
import { expect, it } from "vitest";
import * as THREE from "three";
import { makeBox } from "../core/geometry/meshBuilders";
import type { Pt } from "../core/geometry/math";
import { extractCoplanarFaceRegion } from "../rhino/arch";
import { lockFacePlane } from "../rhino/facePlane";
import { applyInteractivePoint, applyInteractiveTextInput, startInteractiveSession } from "../rhino/interactive";
import { captureFacePick } from "../app/rhino/pushPullEdit";
import { DEFAULT_AIDS } from "../app/constants";
import { findOsnapHit } from "./osnap";
import { pickFacePlane } from "./pickFacePlane";

const box = { ...makeBox(10,8,6,{x:0,y:0,z:3}),id:"wall",layer:"L1" };
const side = extractCoplanarFaceRegion(box,10)!;
const lock = lockFacePlane(box,side,() => true)!;
const start = (plane = lock) => startInteractiveSession("Polyline",{},[],null,plane);

it("certifies both sides of the shared diagonal, not a bent, concave or perforated panel", () => {
  expect(lock.snaps).toHaveLength(8);
  expect(lock.snaps.filter(s=>s.kind==="Mid").some(s=>s.point[1]===0 && s.point[2]===3)).toBe(false);
  expect(lockFacePlane(box,{...side,triangleIndices:[11,10]},()=>true)?.contains([5,1,1])).toBe(true);
  for (const triangleIndices of [[10],[10,10],[10,8],[10,11,8,9]]) {
    expect(lockFacePlane(box,{...side,triangleIndices},()=>true)).toBeUndefined();
  }
  for (const point of [[5.00001,-4,6],[5,0,2],[5,4,0]] as Pt[]) {
    const bad = structuredClone(box);
    bad.positions[bad.indices[35]] = point;
    expect(lockFacePlane(bad,side,()=>true)).toBeUndefined();
  }
});

it("uses local orthogonal directions on vertical and tilted walls; rejects back, grazing and misses", () => {
  expect(lock.intersect([10,2,4],[-1,0,0],[5,0,3])).toEqual([5,2,3]);
  expect(lock.intersect([0,0,3],[1,0,0])).toBeUndefined();
  expect(lock.intersect([5,0,3],[-1e-10,1,0])).toBeUndefined();
  expect(lock.intersect([10,5,3],[-1,0,0])).toBeUndefined();
  const tilted = structuredClone(box);
  const rot = (p:Pt):Pt => new THREE.Vector3(...p).applyEuler(new THREE.Euler(0,.23,.64)).toArray();
  tilted.positions = box.positions.map(rot);
  const plane = lockFacePlane(tilted,extractCoplanarFaceRegion(tilted,10)!,()=>true)!;
  const result = plane.intersect(rot([8,1,4]),rot([-1,0,0]))!;
  expect(plane.contains(result)).toBe(true);
  result.forEach((x,i)=>expect(x).toBeCloseTo(rot([5,1,4])[i],12));
});

it("checks the frontmost triangle at the click AND the proposed snap, never filtering out locked blockers", () => {
  const camera = new THREE.PerspectiveCamera(60,1,.1,100);
  camera.position.set(12,0,3); camera.up.set(0,0,1); camera.lookAt(5,0,3);
  const g = new THREE.BufferGeometry();
  g.setAttribute("position",new THREE.Float32BufferAttribute(box.positions.flat(),3));
  g.setIndex(box.indices);
  const wall = new THREE.Mesh(g,new THREE.MeshBasicMaterial({side:THREE.DoubleSide}));
  wall.userData.meshId = "wall";
  const blocker = new THREE.Mesh(new THREE.BoxGeometry(.5,.5,.5));
  blocker.userData = {meshId:"other",locked:true};
  function hit(x:number,y:number,snap = false) {
    blocker.position.set(x,y,3); blocker.updateMatrixWorld();
    return pickFacePlane(lock,camera,new THREE.Vector2(),[wall,blocker],
      () => snap ? {kind:"Mid",point:[5,4,3]} : null,[],false);
  }
  expect(hit(1,0)?.point).toEqual([5,0,3]);
  expect(hit(8,0)).toBeNull();
  expect(hit(8,16/7,false)?.point).toEqual([5,0,3]);
  expect(hit(8,16/7,true)).toBeNull();
  expect(hit(1,0,true)?.point).toEqual([5,4,3]);
  camera.position.set(-12,0,3); camera.lookAt(5,0,3);
  expect(hit(1,0)).toBeNull();
});

const points: Pt[] = [[5,-1,2],[5,1,2],[5,1,4],[5,-1,4]];
const click = (s:ReturnType<typeof start>,p:Pt) => applyInteractivePoint(s,p,"L1",[]);
const text = (s:ReturnType<typeof start>,raw:string) => applyInteractiveTextInput(s,raw,[0,0,0],"L1",[]);
it("rejects typed off-plane input; Close or End-snap to start stores four corners without duplicates", () => {
  const s = start();
  expect(text(s,"1,2,0").session?.pickedPoints).toEqual([]);
  expect(click(s,[5,1,10]).session?.pickedPoints).toEqual([]);
  const done = points.reduce((now,p)=>click(now,p).session!,s);
  expect(text(done,"Undo").session?.pickedPoints).toEqual(points.slice(0,3));
  const closed = text(done,"Close");
  expect(closed.newCurves?.[0]).toMatchObject({closed:true,points:points.map(([x,y,z])=>({x,y,z}))});
  expect(click(done,points[0]).newCurves).toEqual(closed.newCurves);
  expect(text(startInteractiveSession("Polyline",{},[]),"1,2,0").session?.pickedPoints).toEqual([[1,2,0]]);
});

it("cannot finish after a document replacement, deselect, lock, hide, link or equal-ID mesh replacement", () => {
  const snapshot = {face:side,session:{},revision:1,meshes:[box],selectedMeshIds:[],selectedCurveIds:[],
    locked:[],hidden:[],deleted:[],linked:false,layers:[]};
  for (const stale of [{session:{}},{revision:2},{face:null},{locked:["wall"]},{hidden:["wall"]},
    {linked:true},{meshes:[structuredClone(box)]}]) {
    let live:ReturnType<Parameters<typeof captureFacePick>[1]> = snapshot;
    const plane = lockFacePlane(box,side,captureFacePick(side,()=>live)!.current)!;
    const s = points.reduce((now,p)=>click(now,p).session!,start(plane));
    live = {...snapshot,...stale};
    expect(text(s,"Close").status).toBe("cancel");
    expect(text(s,"").status).toBe("cancel");
  }
});

it("only proposes a visible fourth corner within the Point radius, behind real End/Mid choices", () => {
  expect(lock.fourthCorner(points.slice(0,3))?.point).toEqual(points[3]);
  expect(lock.fourthCorner([points[0],points[1],[5,.999,4]])).toBeUndefined();
  expect(lock.fourthCorner([points[0],points[0],points[2]])).toBeUndefined();
  const camera = new THREE.OrthographicCamera(-5,5,5,-5,.1,30);
  camera.position.set(12,0,3); camera.up.set(0,0,1); camera.lookAt(5,0,3);
  const g = new THREE.BufferGeometry();
  g.setAttribute("position",new THREE.Float32BufferAttribute(box.positions.flat(),3)); g.setIndex(box.indices);
  const wall = new THREE.Mesh(g); wall.userData.meshId="wall";
  function hover(x:number,point:boolean,picked=points.slice(0,3),y=400,objects:THREE.Mesh[]=[wall]) {
    return pickFacePlane(lock,camera,new THREE.Vector2(x/500-1,1-y/500),objects,candidates =>
      findOsnapHit(x,y,"right",{
        aids:{...DEFAULT_AIDS,osnap:true,osnapFilters:{...DEFAULT_AIDS.osnapFilters,point}},
        panes:new Map([["right",{camera,target:new THREE.Vector3()}]]),layout:"single",options:undefined,
        canvasWrapEl:{getBoundingClientRect:()=>({left:0,top:0,width:1000,height:1000})} as HTMLDivElement,
        snapCandidates:candidates,
      }),picked,false);
  }
  expect(hover(410,true)?.snap).toMatchObject({kind:"Point",point:points[3]});
  expect(hover(410,false)?.snap).toBeNull();
  expect(hover(420,true)?.snap).toBeNull();
  expect(hover(110,true,[[5,-3.9,2],[5,1,2],[5,1,3]],500)?.snap?.kind).toBe("Mid");
  const blocker = new THREE.Mesh(new THREE.BoxGeometry(.05,.05,.05));
  blocker.position.set(7,-1,4); blocker.updateMatrixWorld();
  expect(hover(410,true,points.slice(0,3),400,[wall,blocker])).toBeNull();
});

it.each(["perspective","right"] as const)("ignores near-clipped occluders in %s, including at the snap destination", preset => {
  const camera = preset === "perspective"
    ? new THREE.PerspectiveCamera(60,1,1,100)
    : new THREE.OrthographicCamera(-5,5,5,-5,1,100);
  camera.position.set(12,0,3); camera.up.set(0,0,1); camera.lookAt(5,0,3);
  camera.updateMatrixWorld();
  const g = new THREE.BufferGeometry();
  g.setAttribute("position",new THREE.Float32BufferAttribute(box.positions.flat(),3)); g.setIndex(box.indices);
  const wall = new THREE.Mesh(g);
  wall.userData.meshId = "wall";
  const blocker = new THREE.Mesh(new THREE.BoxGeometry(.1,3,3));
  blocker.userData.meshId = "blocker";
  function pick(x: number, snap: boolean) {
    blocker.position.set(x,0,3);
    blocker.updateMatrixWorld();
    return pickFacePlane(lock,camera,new THREE.Vector2(0,0),[wall,blocker],
      () => snap ? {kind:"End",point:[5,0,3]} : null,[],false);
  }
  expect(pick(11.5,false)?.point).toEqual([5,0,3]);
  expect(pick(11.5,true)?.snap?.point).toEqual([5,0,3]);
  expect(pick(10.5,false)).toBeNull();
});

it.each([[1,11,-1],[.3,1,1]])("accepts an exact frustum boundary despite projection roundoff (%s,%s)", (near,far,boundary) => {
  const camera = new THREE.PerspectiveCamera(60,1,near,far);
  camera.position.set(6,0,3); camera.up.set(0,0,1); camera.lookAt(5,0,3);
  camera.updateMatrixWorld();
  expect(Math.abs(new THREE.Vector3(5,0,3).project(camera).z)).toBeGreaterThan(1);
  const g = new THREE.BufferGeometry();
  g.setAttribute("position",new THREE.Float32BufferAttribute(box.positions.flat(),3)); g.setIndex(box.indices);
  const wall = new THREE.Mesh(g);
  wall.userData.meshId = "wall";
  const pick = () => pickFacePlane(lock,camera,new THREE.Vector2(0,0),[wall],
    () => ({kind:"End",point:[5,0,3]}),[],false);
  expect(pick()?.snap?.point).toEqual([5,0,3]);
  if (boundary < 0) camera.near += 1e-6;
  else camera.far -= 1e-6;
  camera.updateProjectionMatrix();
  expect(pick()).toBeNull();
});

it.each([
  [false,false,false], [false,true,true],
  [true,false,true], [true,true,false],
] as const)("Shift temporarily inverts Ortho (Ortho %s, Shift %s)", (ortho, shift, expected)=>{
  expect(pointerOrtho(ortho,shift)).toBe(expected);
});

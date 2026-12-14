import { expect, it } from "vitest";
import * as T from "three";
import { extrudeCurveLocal } from "../core/geometry/localOps";
import { surveyAnchor } from "./surveyMesh";
import { buildSceneCurve, buildSceneMesh } from "./materials";
import { applySceneLodAndCulling, QUALITY_PRESETS } from "./graphicsQuality";
import { computeMarqueeMeshSelection } from "./marqueeSelect";
import { applyGumballDeltaToOriginals, buildGumballSnapshot, buildGumballTransformDelta } from "./gumball";
import { objectFrame } from "./gumballFrame";

const x = 40_000_000, y = 5_000_000, d = 0.125;
const vec = () => new T.Vector3();
function make(a=x,b=y,standalone=true) {
  const mesh = extrudeCurveLocal({
    kind:"Polyline", closed:true, points:[[0,0],[d,0],[d,d],[0,d]].map(([u,v]) => ({x:a+u,y:b+v,z:0})),
  }, -3);
  mesh.id="post";
  const saved=structuredClone(mesh);
  const model=new T.Group();
  const options = { standalone, model, mesh, meshIndex:0, displayMode:"shaded" as const,
    isSelected:false, isLocked:false, archProps:undefined,
    displayOverrides:{showEdges:true,showIsocurves:false,edgeOpacity:0.4,arcticAmbientStrength:1,penPaperColor:"#fff",technicalBgColor:"#fff"} };
  const record=buildSceneMesh(options);
  model.updateMatrixWorld(true);
  return {record,model,mesh,saved};
}

it("keeps survey faces and lines coincident, pickable and cullable in world space", () => {
  const {record,model,mesh,saved}=make();
  const bounds=new T.Box3().setFromObject(model);
  expect(bounds.getSize(vec()).toArray()).toEqual([d,d,3]);
  expect(record.box.clone().applyMatrix4(record.object.matrixWorld)).toEqual(bounds);
  const ray=new T.Raycaster(new T.Vector3(x+d*.3,y+d*.55,1),new T.Vector3(0,0,-1));
  expect(ray.intersectObject(record.object,false)[0]?.point.z).toBe(0);
  const cam=new T.OrthographicCamera(-.5,.5,.5,-.5,.1,10);
  cam.position.set(x+d/2,y+d/2,1);
  const lod=()=>applySceneLodAndCulling(model,cam,400,{...QUALITY_PRESETS.high,lodEnabled:true});
  expect(lod().visibleMeshes).toBe(1);
  const select=(startX:number,curX:number)=>computeMarqueeMeshSelection([record],
    {startX,curX,startY:150,curY:250},cam,{left:0,top:0,width:400,height:400},new Set());
  expect(select(150,250)).toEqual(["post"]);
  expect(select(210,195)).toEqual(["post"]);
  expect(select(195,210)).toEqual([]);
  cam.position.x+=100;
  expect(lod().visibleMeshes).toBe(0);
  expect(select(150,250)).toEqual([]);
  expect(mesh).toEqual(saved);
});

it("keeps the pivot and every edge in the same frame on repeated Gumball previews", () => {
  const {record,model,mesh,saved}=make();
  const local=make(0,0);
  expect(objectFrame(record.object).angleTo(objectFrame(local.record.object))).toBeLessThan(1e-7);
  const pivot=new T.Object3D();
  pivot.position.set(x+d/2,y+d/2,-1.5);
  const snap=buildGumballSnapshot({mode:"translate",pivot,pickedMeshes:[record],pickedCurves:[]});
  pivot.position.x+=.25;
  for(let i=0;i<5;i++) applyGumballDeltaToOriginals(pivot,snap);
  model.updateMatrixWorld(true);
  expect(buildGumballTransformDelta(snap,pivot,false)?.translate).toEqual([.25,0,0]);
  const edge=model.getObjectByProperty("isLineSegments",true) as T.LineSegments;
  const points=edge.geometry.getAttribute("position");
  mesh.edges.forEach(([a,b,c],i)=>expect(vec().fromBufferAttribute(points,i).applyMatrix4(edge.matrixWorld).toArray()).toEqual([a+.25,b,c]));
  expect(new T.Box3().setFromObject(record.object).min.x).toBe(x+.25);
  expect(mesh).toEqual(saved);
});

it("retains the unshifted fast path at ordinary coordinates and without explicit ownership", () => {
  for(const {record,model} of [make(10,20),make(x,y,false)]) {
    expect(record.object.position.toArray()).toEqual([0,0,0]);
    expect(model.children).toHaveLength(2);
  }
});

it("ignores already exact or oversized meshes and never reuses a previous anchor", () => {
  const {mesh}=make();
  expect(surveyAnchor(mesh)).toEqual([x,y,0]);
  expect(surveyAnchor({...mesh,positions:[[x,y,0],[x+4,y,0]],edges:[]})).toBeUndefined();
  expect(surveyAnchor({...mesh,edges:[[x+2048,y,0]]})).toBeUndefined();
  expect(surveyAnchor({...mesh,positions:[[x,y,0],[x+d,y,0]],edges:[]})).toEqual([x,0,0]);
});

it("restores world-space pivot and edges when a rotation preview is reversed", () => {
  const {model,record,mesh}=make();
  const pivot=new T.Object3D();
  pivot.position.set(x,y,0);
  const snap=buildGumballSnapshot({mode:"rotate",pivot,pickedMeshes:[record],pickedCurves:[]});
  pivot.rotation.z=Math.PI/2;
  applyGumballDeltaToOriginals(pivot,snap);
  const rotated=new T.Box3().setFromObject(model);
  expect(rotated.min.x).toBeCloseTo(x-d,7);
  expect(rotated.max.x).toBeCloseTo(x,7);
  pivot.rotation.z=0;
  applyGumballDeltaToOriginals(pivot,snap,true);
  const restored=new T.Box3().setFromObject(model);
  expect(restored.min.x).toBe(x);
  expect(restored.max.x).toBe(x+d);
  expect(mesh.positions[0][0]).toBe(x);
});

it("keeps millimetre LINE endpoints local without shifting the authored points or the pick", () => {
  const curve = {kind:"Line" as const, id:"a", closed:false,
    points:[40000,40000.001].map(x=>({x,y:0,z:0}))};
  const saved = structuredClone(curve);
  const rec = buildSceneCurve({model:new T.Group(),curve,curveIndex:0,isLockedCurve:false,isSelectedCurve:false})!;
  rec.object.updateMatrixWorld(true);
  expect(rec.box.max.x-rec.box.min.x).toBeCloseTo(.001,8);
  expect(vec().fromArray(rec.points[1]).applyMatrix4(rec.object.matrixWorld).x).toBe(40000.001);
  const ray = new T.Raycaster(new T.Vector3(40000.0009,0,1),new T.Vector3(0,0,-1));
  ray.params.Line.threshold = .00001;
  expect(ray.intersectObject(rec.object)[0]?.object.userData.curveId).toBe("a");
  expect(curve).toEqual(saved);
});

it.each([false,true])("anchors only standalone discrete polylines (closed=%s)", closed => {
  const points = [[40000,0],[40000.001,0],[40000.001,1]].map(([x,y])=>({x,y,z:0}));
  if (closed) points.push({...points[0]});
  const curve = {kind:"Polyline" as const, id:"p", closed, points};
  const saved = structuredClone(curve);
  const build = (standalone:boolean) => buildSceneCurve({model:new T.Group(),curve,curveIndex:0,
    isLockedCurve:false,isSelectedCurve:false,standalone})!;
  expect(build(false).object.position.x).toBe(0);
  const rec = build(true);
  expect(rec.closed).toBe(closed);
  expect(rec.box.max.x-rec.box.min.x).toBeCloseTo(.001,8);
  rec.object.updateMatrixWorld(true);
  expect(rec.points.map(p=>vec().fromArray(p).applyMatrix4(rec.object.matrixWorld).toArray()))
    .toEqual(points.map(({x,y,z})=>[x,y,z]));
  expect(curve).toEqual(saved);
});

import { expect, it } from "vitest";
import * as T from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { createDenseOrbitPass } from "./denseOrbit";
import { buildSceneMesh } from "./materials";
import type { DisplayMode } from "../types/blueprint";

function make(i:number,mode:DisplayMode="shaded",standalone=true) {
  const model=new T.Group();
  return buildSceneMesh({model,standalone,meshIndex:i,displayMode:mode,
    mesh:{id:String(i),name:"fin",layer:"Default",color:[100,100,100],
      positions:[[0,0,0],[1,0,0],[0,1,0]],indices:[0,1,2],edges:[[0,0,0],[1,0,0]],normals:[]},
    isSelected:false,isLocked:false,archProps:undefined,
    displayOverrides:{showEdges:true,showIsocurves:false,edgeOpacity:0.4,arcticAmbientStrength:1,penPaperColor:"#fff",technicalBgColor:"#fff"}});
}

it("only tracks dense, independently authored Shaded edge overlays",()=>{
  for(const m of ["wireframe","technical","rendered","arctic"] as const)expect(make(0,m).orbitEdge).toBeUndefined();
  expect(make(0,"shaded",false).orbitEdge).toBeUndefined();
  expect(createDenseOrbitPass([make(0)])).toBeUndefined();
});

it("limits the reduction to a synchronous draw; rechecks selection, pose and zoom",()=>{
  const records=Array.from({length:512},(_,i)=>make(i));
  const pass=createDenseOrbitPass(records)!;
  const camera=new T.PerspectiveCamera(45,1,.1,1000);
  camera.position.z=100;
  const edges=records.map(r=>r.orbitEdge!);
  const saved=edges.map(e=>e.geometry);
  edges[2].visible=false;
  records[3].object.visible=false;
  records[4].object.position.x=10;
  records[4].object.updateMatrixWorld();
  const visible=()=>edges.map(e=>e.visible);
  const original=visible();
  const selected=["0"];
  expect(()=>pass(camera,400,16,selected,()=>{
    expect(visible().slice(0,6)).toEqual([true,false,false,true,true,false]);
    throw Error("renderer");
  })).toThrow("renderer");
  expect(visible()).toEqual(original);
  selected[0]="1";
  pass(camera,400,16,selected,()=>expect(visible().slice(0,2)).toEqual([false,true]));
  camera.zoom=10;camera.updateProjectionMatrix();
  pass(camera,400,16,[],()=>expect(visible()).toEqual(original));
  camera.zoom=1;camera.updateProjectionMatrix();camera.position.z=1;
  pass(camera,400,16,[],()=>expect(visible()).toEqual(original));
  expect(visible()).toEqual(original);
  edges.forEach((e,i)=>expect(e.geometry).toBe(saved[i]));
});

it("leaves OrbitControls, the selected highlight and authored transforms intact", () => {
  const records = Array.from({ length: 512 }, (_, i) => make(i));
  records[0].setSelected(true);
  const pass = createDenseOrbitPass(records)!;
  const camera = new T.PerspectiveCamera(45, 1, 0.1, 1000);
  camera.position.set(5, -2, 100);
  const controls = new OrbitControls(camera);
  controls.target.set(1, 2, 0);
  controls.update();
  const selected = records[0].orbitEdge!;
  const state = () => [
    ...controls.target.toArray(), ...camera.position.toArray(), ...camera.quaternion.toArray(),
    ...camera.projectionMatrix.elements, camera.zoom, controls.enabled, controls.getDistance(),
    ...records[1].object.matrixWorld.elements, ...records[1].orbitEdge!.matrixWorld.elements,
    (selected.material as T.LineBasicMaterial).color.getHex(), selected.visible,
  ];
  const original = state();
  pass(camera, 400, 16, ["0"], () => {
    expect(records[1].orbitEdge!.visible).toBe(false);
    expect(state()).toEqual(original);
  });
  expect(state()).toEqual(original);
  expect(controls.object).toBe(camera);
  expect(records[1].orbitEdge!.visible).toBe(true);
});

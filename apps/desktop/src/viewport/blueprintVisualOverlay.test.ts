import {expect,it,vi} from "vitest";
import {Group,Line,LineSegments,Points,Raycaster,Scene,Vector3} from "three";
import {buildBlueprintVisual,syncBlueprintVisualOverlay} from "./blueprintVisualOverlay";
import {computeModelBox} from "./cameraFitting";
import type {BlueprintPreviewVisual} from "../types/blueprintPreviewVisual";
const id={id:"ephemeral",node:"node",port:"display"};
const base={x:3,y:4,z:5};
it("renders an actual signed world vector endpoint and a zero vector base, with no CAD raycast hit",()=>{
  const visual:BlueprintPreviewVisual={...id,kind:"vectors",arrows:[{base,vector:{x:0,y:0,z:-12}},{base:{x:7,y:0,z:1},vector:{x:0,y:0,z:0}}]};
  const group=buildBlueprintVisual(visual),line=group.children.find(o=>o instanceof LineSegments) as LineSegments;
  expect(group.position.toArray()).toEqual([3,4,5]);
  const positions=line.geometry.getAttribute("position");
  expect([positions.getX(0),positions.getY(0),positions.getZ(0)]).toEqual([0,0,0]);
  expect([positions.getX(1),positions.getY(1),positions.getZ(1)]).toEqual([0,0,-12]);
  expect(group.children.some(o=>o instanceof Points)).toBe(true);
  group.updateMatrixWorld(true);const hits=new Raycaster(new Vector3(3,4,100),new Vector3(0,0,-1)).intersectObject(group,true);
  expect(hits).toEqual([]);
});
it("keeps native derived curves as scene siblings and drops stale overlay resources",()=>{
  const scene=new Scene(),model=new Group();scene.add(model);
  const visual:BlueprintPreviewVisual={...id,kind:"curve",origin:{x:500000,y:600000,z:3},positions:[[0,0,0],[2,3,4]]};
  const pack=[visual];syncBlueprintVisualOverlay(scene,pack);
  const overlay=scene.getObjectByName("TomoBlueprintReadOnlyVisuals")!;
  const line=overlay.children[0].children[0] as Line;
  expect(model.children).toHaveLength(0);expect(overlay.parent).toBe(scene);
  expect(overlay.children[0].position.toArray()).toEqual([500000,600000,3]);
  expect(Array.from(line.geometry.getAttribute("position").array)).toEqual([0,0,0,2,3,4]);
  expect(computeModelBox(model)?.min.toArray()).toEqual([500000,600000,3]);
  expect(computeModelBox(model)?.max.toArray()).toEqual([500002,600003,7]);
  const dispose=vi.spyOn(line.geometry,"dispose");syncBlueprintVisualOverlay(scene,pack);expect(dispose).not.toHaveBeenCalled();
  syncBlueprintVisualOverlay(scene,undefined);expect(dispose).toHaveBeenCalledOnce();expect(scene.getObjectByName("TomoBlueprintReadOnlyVisuals")).toBeUndefined();expect(computeModelBox(model)).toBeNull();
});
it("draws a constructed plane's ordered X Y and normal axes in distinguishable RGB, with exact endpoints and no hit target",()=>{
  const vectors=[{x:0,y:1,z:0},{x:0,y:0,z:1},{x:1,y:0,z:0}];
  const group=buildBlueprintVisual({...id,port:"plane",kind:"vectors",arrows:vectors.map(vector=>({base,vector}))});
  expect(group.position.toArray()).toEqual([3,4,5]);
  const axes=group.children.filter(o=>o instanceof LineSegments) as LineSegments[];
  const colors=axes.map(o=>(o.material as import("three").LineBasicMaterial).color.getHex());
  expect(colors).toEqual([0xd65c5c,0x2ed573,0x4e9be8]);
  for(const [i,axis] of axes.entries()){
    expect(Array.from(axis.geometry.getAttribute("position").array).slice(0,6)).toEqual([0,0,0,...Object.values(vectors[i])]);
  }
  group.updateMatrixWorld(true);
  expect(new Raycaster(new Vector3(3,4,100),new Vector3(0,0,-1)).intersectObject(group,true)).toEqual([]);
});

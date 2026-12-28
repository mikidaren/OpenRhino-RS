import {expect,it} from "vitest";
import * as THREE from "three";
import {buildCPlaneGrid,withPaneCPlaneGrid} from "./grid";
import {WORLD_TOP_CPLANE,cplaneFromPoints,cplaneZAxis} from "./cplane";
import type {CameraPreset} from "../types/blueprint";

const axes=(group:THREE.Group)=>new THREE.Vector3(0,0,1).applyQuaternion(group.quaternion).toArray().map(v=>Math.round(v*1e12)/1e12);
it("draws default Front/Right grids on their actual pick planes, then restores the world grid",()=>{
  const grid=buildCPlaneGrid(undefined,false,WORLD_TOP_CPLANE,"shaded");
  grid.position.set(10,20,0);grid.scale.set(2,2,1);
  const samples:Record<string,{normal:number[];origin:number[]}>={};
  for(const preset of ["top","front","right","perspective"] as CameraPreset[]){
    withPaneCPlaneGrid(grid,WORLD_TOP_CPLANE,preset,()=>{
      samples[preset]={normal:axes(grid),origin:grid.position.toArray()};
      expect(grid.scale.toArray()).toEqual([2,2,1]);
    });
    expect(axes(grid)).toEqual([0,0,1]);expect(grid.position.toArray()).toEqual([10,20,0]);
  }
  expect(samples).toEqual({
    top:{normal:[0,0,1],origin:[10,20,0]},
    front:{normal:[0,-1,0],origin:[10,0,0]},
    right:{normal:[1,0,0],origin:[0,20,0]},
    perspective:{normal:[0,0,1],origin:[10,20,0]}
  });
});
it("keeps an explicitly moved oblique CPlane unmodified in every pane",()=>{
  const cp=cplaneFromPoints([.15,.23,3],[1.15,.23,3.5],[.15,2.23,3.8])!;
  const grid=buildCPlaneGrid(undefined,true,cp,"rendered"),before=grid.quaternion.clone();
  for(const preset of ["top","front","right","perspective"] as CameraPreset[])
    withPaneCPlaneGrid(grid,cp,preset,()=>{
      expect(grid.quaternion.equals(before)).toBe(true);
      expect(grid.position.toArray()).toEqual(cp.origin);
      expect(new THREE.Vector3(0,0,1).applyQuaternion(grid.quaternion).distanceTo(new THREE.Vector3(...cplaneZAxis(cp)))).toBeLessThan(1e-12);
    });
  expect(grid.quaternion.equals(before)).toBe(true);
});

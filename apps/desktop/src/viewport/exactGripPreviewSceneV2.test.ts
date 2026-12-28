import * as THREE from "three";
import {expect,it,vi} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {mountExactGripPreview} from "./exactGripPreviewSceneV2";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

const cache:KernelRenderCacheV2={bodyId:"native-solid",placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["native-f1"],edgeSegmentIds:["native-e1"]};
const view:KernelReadProjectionV2={documentId:"native-grip",revision:1,caches:[cache],undoDepth:1,redoDepth:0,unavailable:[]};

it.each([
  ["pull",-1,true],["offset",-1,true],["pull",1,false],["offset",1,false],["edge",-1,false],
] as const)("renders %s distance %s with subtractive color only for a negative native face edit",async(mode,distance,red)=>{
  const scene=new THREE.Scene(),display=new KernelReadDisplay(),rendered=vi.fn();scene.add(display.group);display.sync(undefined,view);
  const currentSurface=display.group.children[0].children[0];
  let clean:ReturnType<typeof mountExactGripPreview>;
  try{
    clean=mountExactGripPreview(scene,display,view,{cache,mode,distance,rendered},vi.fn());
    expect(clean).toBeTypeOf("function");
    expect(currentSurface.visible).toBe(false);
    const surface=scene.children[1].children[0] as THREE.Mesh;
    const {r,g,b}=(surface.material as THREE.MeshStandardMaterial).color;
    expect(r>Math.max(g,b)).toBe(red);
    expect(rendered).not.toHaveBeenCalled();
    const callback=surface.onAfterRender;
    const target={getRenderTarget:()=>({})} as unknown as THREE.WebGLRenderer;
    callback(target,scene,new THREE.PerspectiveCamera(),surface.geometry,surface.material as THREE.Material,new THREE.Group());
    await Promise.resolve();
    expect(rendered).not.toHaveBeenCalled();
    callback({getRenderTarget:()=>null} as unknown as THREE.WebGLRenderer,scene,new THREE.PerspectiveCamera(),surface.geometry,surface.material as THREE.Material,new THREE.Group());
    await Promise.resolve();expect(rendered).toHaveBeenCalledOnce();
  }finally{clean?.();expect(currentSurface.visible).toBe(true);display.dispose();}
});

it("masks both sheets for one seam preview and restores both on cancellation",()=>{
  const linked={...cache,bodyId:"canopy"};
  const current={...view,caches:[cache,linked]};
  const scene=new THREE.Scene(),display=new KernelReadDisplay();
  scene.add(display.group);display.sync(undefined,current);
  const surfaces=display.group.children.map(row=>row.children[0]!);
  const clean=mountExactGripPreview(scene,display,current,{cache,linked:[linked],rendered:vi.fn()},vi.fn());
  expect(surfaces.map(s=>s.visible)).toEqual([false,false]);
  expect(scene.children.length).toBe(3);
  clean!();
  expect(surfaces.map(s=>s.visible)).toEqual([true,true]);
  display.dispose();
});

import * as THREE from "three";
import {expect,it,vi} from "vitest";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {createFirstCadShaderWarmup} from "./firstCadShaderWarmup";

it("warms only actual CAD presentation materials on an unmounted zero-vertex scratch group",()=>{
  const display=new KernelReadDisplay(),scene=new THREE.Scene(),camera=new THREE.PerspectiveCamera();
  scene.add(display.group);
  const compile=vi.fn((scratch:THREE.Object3D,c:THREE.Camera,target?:THREE.Scene|null)=>{
    expect(c).toBe(camera);expect(target).toBe(scene);expect(scratch.parent).toBeNull();
    expect(scene.children).toEqual([display.group]);expect(display.group.children).toHaveLength(0);
    expect(scratch.children).toHaveLength(5);
    for(const object of scratch.children as THREE.Mesh[]){
      expect(object.geometry.getAttribute("position").count).toBe(0);
      expect(object.material).toBeInstanceOf(THREE.Material);
    }
    const surface=scratch.children[0] as THREE.Mesh;
    expect(surface.material).toBeInstanceOf(THREE.MeshStandardMaterial);
    expect(surface.receiveShadow).toBe(true);
    const ghostSurface=scratch.children[3] as THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>;
    const ghostWire=scratch.children[4] as THREE.LineSegments<THREE.BufferGeometry,THREE.LineBasicMaterial>;
    expect(ghostSurface.material).toMatchObject({transparent:true,opacity:.68,depthWrite:false,side:THREE.DoubleSide,polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1});
    expect(ghostSurface.castShadow).toBe(true);expect(ghostSurface.receiveShadow).toBe(true);
    expect(ghostWire.material).toBeInstanceOf(THREE.LineBasicMaterial);expect(ghostWire.material.depthWrite).toBe(false);
    expect(ghostSurface.material.color.getHex()).toBe(0x1e90ff);
    expect(ghostWire.material.color.getHex()).toBe(0x8ff6ff);
    return new Set<THREE.Material>();
  });
  display.primeDefaultCadPrograms({compile},camera,scene);
  expect(compile).toHaveBeenCalledTimes(1);expect(scene.children).toEqual([display.group]);
  display.dispose();
});

it("runs once after a draw and only if still idle; reset/dispose retire queued callbacks",()=>{
  const camera=new THREE.PerspectiveCamera(),scene=new THREE.Scene(),prime=vi.fn();
  let active=true,lost=false;
  const jobs:Array<{run:()=>void,cancel:ReturnType<typeof vi.fn>}>=[];
  const renderer={getContext:()=>({isContextLost:()=>lost}) as WebGLRenderingContext,getRenderTarget:()=>null};
  const w=createFirstCadShaderWarmup(renderer,scene,prime,run=>{const cancel=vi.fn();jobs.push({run,cancel});return cancel;});
  expect(jobs).toHaveLength(0);w.afterDraw(camera,()=>active);w.afterDraw(camera,()=>active);
  expect(jobs).toHaveLength(1);active=false;jobs[0].run();expect(prime).not.toHaveBeenCalled();
  active=true;w.afterDraw(camera,()=>active);lost=true;jobs[1].run();expect(prime).not.toHaveBeenCalled();
  lost=false;w.afterDraw(camera,()=>active);jobs[2].run();w.afterDraw(camera,()=>active);expect(prime).toHaveBeenCalledTimes(1);
  w.reset();w.afterDraw(camera,()=>active);w.dispose();expect(jobs[3].cancel).toHaveBeenCalled();jobs[3].run();
  expect(prime).toHaveBeenCalledTimes(1);
});

it("pins only ghost shader materials through idle priming/reset and releases them on display retirement",()=>{
  const display=new KernelReadDisplay(),scene=new THREE.Scene(),camera=new THREE.PerspectiveCamera();
  scene.add(display.group);
  let previous:THREE.Material[]|undefined;
  const released=vi.fn(),scratchGeometries=vi.fn();
  const compile=vi.fn((scratch:THREE.Object3D)=>{
    const ghost=scratch.children.slice(3) as THREE.Mesh<THREE.BufferGeometry,THREE.Material>[];
    const materials=ghost.map(o=>o.material);
    if(previous){expect(materials[0]).toBe(previous[0]);expect(materials[1]).toBe(previous[1]);}
    else{previous=materials;for(const material of materials)material.addEventListener("dispose",released);}
    for(const geometry of new Set(ghost.map(o=>o.geometry)))geometry.addEventListener("dispose",scratchGeometries);
    return new Set<THREE.Material>();
  });
  display.primeDefaultCadPrograms({compile},camera,scene);
  expect(previous).toHaveLength(2);expect(scratchGeometries).toHaveBeenCalledTimes(2);
  expect(released).not.toHaveBeenCalled();expect(display.group.children).toHaveLength(0);
  display.sync(undefined);
  display.primeDefaultCadPrograms({compile},camera,scene);
  expect(scratchGeometries).toHaveBeenCalledTimes(4);expect(released).not.toHaveBeenCalled();
  expect(display.group.children).toHaveLength(0);
  display.dispose();expect(released).toHaveBeenCalledTimes(2);
});

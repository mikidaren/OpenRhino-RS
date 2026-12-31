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
    expect(scratch.children).toHaveLength(3);
    for(const object of scratch.children as THREE.Mesh[]){
      expect(object.geometry.getAttribute("position").count).toBe(0);
      expect(object.material).toBeInstanceOf(THREE.Material);
    }
    const surface=scratch.children[0] as THREE.Mesh;
    expect(surface.material).toBeInstanceOf(THREE.MeshStandardMaterial);
    expect(surface.receiveShadow).toBe(true);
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

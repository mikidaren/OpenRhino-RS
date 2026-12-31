import * as T from "three";
import {expect,it} from "vitest";
import {createNativeSunReuse} from "./nativeSunReuse";
import {KernelReadDisplay} from "./kernelReadDisplay";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import {ExactCadBodyBatch} from "./exactCadBodyBatch";
function fixture() {
  const scene=new T.Scene(),native=new T.Group(),sun=new T.DirectionalLight(),camera=new T.PerspectiveCamera();
  sun.castShadow=true;scene.add(native,sun,sun.target);
  const positions=new T.Float32BufferAttribute([0,0,0,1,0,0,0,1,0],3);
  const body=new T.Mesh(new T.BufferGeometry().setAttribute("position",positions).setIndex([0,1,2]),new T.MeshStandardMaterial());
  body.castShadow=true;native.position.set(3,4,5);native.add(body);
  const pass=createNativeSunReuse(),updates:boolean[]=[];
  const draw=()=>{updates.push(sun.shadow.autoUpdate);sun.shadow.map??=new T.WebGLRenderTarget();sun.shadow.needsUpdate=false};
  const render=()=>pass.render(scene,camera,sun,draw);
  return {scene,native,sun,camera,body,positions,pass,updates,draw,render};
}
it("renders one map across camera orbit and preserves world-space native shadow geometry",()=>{
  const f=fixture();f.render();f.camera.position.set(5,10,20);f.camera.lookAt(3,4,5);f.render();f.render();
  expect(f.updates).toEqual([true,false,false]);expect(f.sun.shadow.autoUpdate).toBe(true);
});
it("invalidates on native geometry, transform, host visibility, material and map changes",()=>{
  const f=fixture();f.render();
  for(const mutate of [
    ()=>{f.native.position.x++;},()=>{f.positions.needsUpdate=true;},
    ()=>{f.body.geometry.index!.needsUpdate=true;},()=>{f.body.visible=false;},
    ()=>{f.body.visible=true;},()=>{f.body.material.side=T.DoubleSide;},
    ()=>{f.sun.target.position.y=2;},()=>{f.sun.shadow.map=new T.WebGLRenderTarget();},
    ()=>{f.camera.layers.enable(2);},()=>{f.pass.invalidate();},
  ]){mutate();f.render();f.render();expect(f.updates.slice(-2)).toEqual([true,false]);}
});
it("uses actual temporary native proxy draw identity, not original picking geometry",()=>{
  const f=fixture(),original=f.native.children;f.render();
  const batch=new T.Mesh(f.body.geometry,f.body.material);batch.castShadow=true;batch.name="exact-cad-body-display-batch";
  f.native.remove(f.body);f.native.add(batch);f.render();f.render();expect(f.updates.slice(-2)).toEqual([true,false]);
  f.native.remove(batch);f.native.add(f.body);f.render();expect(f.updates[f.updates.length-1]).toBe(true);
  expect(f.native.children).toBe(original);
});
it("never freezes unknown shadow materials or active custom shadow draws, restores flags on failure",()=>{
  const f=fixture();f.render();f.body.material.alphaMap=new T.Texture();f.render();f.render();
  expect(f.updates).toEqual([true,true,true]);f.body.material.alphaMap=null;f.render();
  expect(()=>f.pass.render(f.scene,f.camera,f.sun,()=>{expect(f.sun.shadow.autoUpdate).toBe(false);throw Error("broken draw")})).toThrow("broken draw");
  expect(f.sun.shadow.autoUpdate).toBe(true);f.render();expect(f.updates[f.updates.length-1]).toBe(true);
});


it("reuses an actual native body batch without changing resident picks and refreshes the affected tile",()=>{
  const f=fixture(),display=new KernelReadDisplay();
  const view:KernelReadProjectionV2={documentId:"bench",revision:1,undoDepth:1,redoDepth:0,unavailable:[],
    caches:Array.from({length:200},(_,i)=>({bodyId:"body-"+i,
      placement:{origin:{x:i%20*2,y:Math.floor(i/20)*2,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      triangleFaceIds:["face"],edges:[[0,0,0],[1,0,0],[1,0,0],[0,1,0],[0,1,0],[0,0,0]],edgeSegmentIds:["one","two","three"]}))};
  f.scene.add(display.group);display.sync(undefined,view);
  const original=display.renderSurface("body-0");
  const draw=()=>display.renderBodies(()=>f.render());
  draw();draw();expect(f.updates.slice(-2)).toEqual([true,false]);
  expect(display.renderSurface("body-0")).toBe(original);
  display.sync(undefined,{...view,revision:2,caches:[{...view.caches[0],placement:{...view.caches[0].placement,origin:{x:.25,y:0,z:0}}},...view.caches.slice(1)]});
  draw();draw();expect(f.updates.slice(-2)).toEqual([true,false]);display.dispose();
});
it("rebakes when ViewCaptureToFile directly renders through the same renderer",()=>{
  const f=fixture(),counter={frame:0};
  const draw=()=>{counter.frame++;f.draw()};
  const render=()=>f.pass.render(f.scene,f.camera,f.sun,draw,counter);
  render();render();expect(f.updates).toEqual([true,false]);
  // Actual renderer.info.render.frame increments even if the map texture stays the same.
  const map=f.sun.shadow.map;counter.frame++;
  render();expect(f.sun.shadow.map).toBe(map);expect(f.updates[2]).toBe(true);
  render();expect(f.updates[3]).toBe(false);
});
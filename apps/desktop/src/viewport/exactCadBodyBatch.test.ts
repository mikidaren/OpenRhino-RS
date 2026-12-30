import * as THREE from "three";
import {expect,it,vi} from "vitest";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {KernelReadDisplay} from "./kernelReadDisplay";

function frame(count:number):KernelReadProjectionV2 {
  const caches=Array.from({length:count},(_,i):KernelRenderCacheV2=>({
    bodyId:"body-"+i,placement:{origin:{x:1_000_000+(i%50)*1.5,y:0,z:Math.floor(i/50)*3},
      x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],triangleFaceIds:["face"],
    edges:[[0,0,0],[1,0,0],[1,0,0],[0,1,0],[0,1,0],[0,0,0]],edgeSegmentIds:["one","two","three"],
  }));
  return {documentId:"body-batch",revision:1,undoDepth:1,redoDepth:0,unavailable:[],caches};
}
const meshes=(group:THREE.Group)=>group.children.filter((o):o is THREE.Mesh=>o instanceof THREE.Mesh);

it("submits every large-document triangle and wire through bounded tile draw proxies, with original pick residents retained",()=>{
  const view=frame(200),display=new KernelReadDisplay();
  display.sync(undefined,view);
  const roots=display.group.children;
  const geometry=display.renderSurface("body-0")!.geometry;
  const drawn=display.renderBodies(()=>{
    const drawn=meshes(display.group);
    const sources=drawn.flatMap(o=>o.userData.exactBodyBatchSources as string[]);
    expect(new Set(sources)).toEqual(new Set(roots.map(o=>o.children[0].uuid)));
    expect(drawn.length).toBeLessThan(roots.length/10);
    expect(drawn.reduce((n,o)=>n+o.geometry.index!.count,0)).toBe(600);
    const lines=display.group.children.filter((o):o is THREE.LineSegments=>o instanceof THREE.LineSegments);
    expect(lines.reduce((n,o)=>n+o.geometry.getAttribute("position").count,0)).toBe(1200);
    display.group.updateMatrixWorld(true);
    const first=drawn[0],p=new THREE.Vector3().fromBufferAttribute(first.geometry.getAttribute("position"),0).applyMatrix4(first.matrixWorld);
    expect(p.toArray()).toEqual([1_000_000,0,0]);
    return drawn;
  });
  expect(display.group.children).toBe(roots);
  expect(display.renderSurface("body-0")!.geometry).toBe(geometry);
  expect(display.renderBodies(()=>meshes(display.group))).toEqual(drawn);
  expect(()=>display.renderBodies(()=>{throw Error("renderer failed");})).toThrow("renderer failed");
  expect(display.group.children).toBe(roots);
  display.dispose();
});

it("rebuilds only the moved body tile and restores unbatched behavior for clipped or translucent geometry",()=>{
  const view=frame(200),display=new KernelReadDisplay();
  display.sync(undefined,view);
  const draw=()=>display.renderBodies(()=>meshes(display.group));
  const before=draw(),body=view.caches[0];
  const next={...view,revision:2,caches:[{...body,placement:{...body.placement,origin:{...body.placement.origin,y:.25}}},...view.caches.slice(1)]};
  display.sync(undefined,next);
  const after=draw();
  expect(after.length).toBe(before.length);
  expect(after.filter(o=>!before.includes(o))).toHaveLength(1);
  display.clip([new THREE.Plane(new THREE.Vector3(1,0,0),-1)]);
  expect(draw()).toEqual([]);
  display.clip([]);
  expect(draw()).toEqual(after);
  display.setMode("ghosted");
  expect(draw()).toEqual([]);
  expect(display.renderSurface("body-0")?.visible).toBe(true);
  display.dispose();
});

it("uses current exact hit identities without raycasting thousands of unrelated body meshes",()=>{
  const view=frame(10_000),display=new KernelReadDisplay();
  display.sync(undefined,view);
  const camera=new THREE.OrthographicCamera(-2,2,2,-2,.1,20);
  camera.position.set(1_000_000,0,8);camera.updateMatrixWorld(true);
  const binding={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};
  const ray=new THREE.Raycaster(new THREE.Vector3(1_000_000+.2,.2,8),new THREE.Vector3(0,0,-1));
  const spy=vi.spyOn(THREE.Mesh.prototype,"raycast");
  try {
    // Three overlapping floors are on this ray, the nearest face ordinal
    // still belongs to the original body, not a merged proxy.
    expect(display.pickV2(binding,ray,camera,[],true,0)?.pick).toMatchObject({bodyId:"body-100",kind:"face",id:"face",revision:1});
    expect(spy.mock.calls.length).toBeLessThan(20);
  }finally{spy.mockRestore();display.dispose();}
});

it("culls whole offscreen draw tiles while a native component highlight stays attached to its original resident",()=>{
  const view=frame(200),display=new KernelReadDisplay();
  display.sync(undefined,view);
  const source=display.renderSurface("body-0")!;
  const camera=new THREE.OrthographicCamera(-4,4,4,-4,.1,16);
  camera.position.set(1_000_000,0,8);camera.updateProjectionMatrix();camera.updateMatrixWorld(true);
  const frustum=new THREE.Frustum().setFromProjectionMatrix(camera.projectionMatrix.clone().multiply(camera.matrixWorldInverse));
  display.renderBodies(()=>{
    display.group.updateMatrixWorld(true);
    const draws=meshes(display.group);
    const expected=draws.filter(m=>frustum.intersectsObject(m));
    expect(expected.length).toBeGreaterThan(0);
    expect(expected.length).toBeLessThan(draws.length);
    expect(expected.flatMap(m=>m.userData.exactBodyBatchSources)).toContain(source.uuid);
    expect(draws.every(m=>m.frustumCulled&&m.castShadow&&m.receiveShadow)).toBe(true);
  });
  const bind={...bindKernelViewportV2(view,()=>view),picked:vi.fn()};
  const hit=display.pickV2(bind,new THREE.Raycaster(new THREE.Vector3(1_000_000+.2,.2,8),new THREE.Vector3(0,0,-1)),camera,[],true,0)!.pick!;
  const hitSource=display.renderSurface(hit.bodyId)!;
  display.setExactSelectionV2(view,hit,undefined,"subObject");
  display.renderBodies(()=>{
    expect(display.group.children).toContain(hitSource.parent);
    expect(display.group.getObjectByName("exact-selected-face")).toBeDefined();
    expect(meshes(display.group).flatMap(m=>m.userData.exactBodyBatchSources)).not.toContain(hitSource.uuid);
  });
  display.dispose();
});

it("refits the warmed native body index after an authoritative move and still honors foreground occlusion",()=>{
  const initial=frame(200),display=new KernelReadDisplay();
  // Use one floor and move the target out of the tiled grid, so the rays
  // exercise both a now-empty old space and a previously empty new space.
  const view={...initial,caches:initial.caches.map((r,i)=>({...r,placement:{...r.placement,
    origin:{x:1_000_000+i*1.5,y:0,z:0}}}))};
  display.sync(undefined,view);
  const camera=new THREE.OrthographicCamera(-25,25,25,-25,.1,20);
  camera.position.set(1_000_000,0,8);camera.updateProjectionMatrix();camera.updateMatrixWorld(true);
  const probe=(read:KernelReadProjectionV2,y:number,ordinary:THREE.Object3D[]=[])=>display.pickV2(
    {...bindKernelViewportV2(read,()=>read),picked:vi.fn()},new THREE.Raycaster(
      new THREE.Vector3(1_000_000+.2,y,8),new THREE.Vector3(0,0,-1)),camera,ordinary,true,0);
  expect(probe(view,.2)?.pick).toMatchObject({bodyId:"body-0",revision:1});
  const moved=view.caches[0];
  const next={...view,revision:2,caches:[{...moved,placement:{...moved.placement,origin:{...moved.placement.origin,y:8}}},...view.caches.slice(1)]};
  const source=display.renderSurface("body-0");
  display.sync(undefined,next);
  expect(display.renderSurface("body-0")).toBe(source);
  expect(probe(next,.2)).toBeUndefined();
  expect(probe(next,8.2)?.pick).toMatchObject({bodyId:"body-0",revision:2});
  const cover=new THREE.Mesh(new THREE.PlaneGeometry(1,1),new THREE.MeshBasicMaterial());
  cover.position.set(1_000_000+.2,8.2,1);cover.updateMatrixWorld(true);
  expect(probe(next,8.2,[cover])).toBeUndefined();
  cover.geometry.dispose();cover.material.dispose();display.dispose();
});

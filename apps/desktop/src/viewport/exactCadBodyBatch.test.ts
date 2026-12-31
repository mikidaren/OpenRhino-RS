import * as THREE from "three";
import {expect,it,vi} from "vitest";
import type {KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {KernelReadDisplay} from "./kernelReadDisplay";
import {NativeOccurrenceIndexV2} from "./nativeOccurrenceIndexV2";
import {ExactCadBodyBatch} from "./exactCadBodyBatch";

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

it("refits precisely changed native ids across 10000 bodies and never prepares unchanged draw tiles on a read-only revision",()=>{
  const initial=frame(10_000),display=new KernelReadDisplay();
  display.sync(undefined,initial);
  const draw=()=>display.renderBodies(()=>meshes(display.group));
  const before=draw(),original0=display.renderSurface("body-0"),original1=display.renderSurface("body-1");
  expect(before.flatMap(o=>o.userData.exactBodyBatchSources)).toHaveLength(10_000);
  const camera=new THREE.OrthographicCamera(-8,8,8,-8,.1,20);
  camera.position.set(1_000_000,0,1.5);camera.updateMatrixWorld(true);
  const probe=(read:KernelReadProjectionV2,x:number,y:number)=>display.pickV2(
    {...bindKernelViewportV2(read,()=>read),picked:vi.fn()},
    new THREE.Raycaster(new THREE.Vector3(x,y,1.5),new THREE.Vector3(0,0,-1)),camera,[],true,0);
  expect(probe(initial,1_000_000+.2,.1)?.pick).toMatchObject({bodyId:"body-0",revision:1});
  const get=vi.spyOn(NativeOccurrenceIndexV2.prototype,"get");
  const upsert=vi.spyOn(NativeOccurrenceIndexV2.prototype,"upsert");
  const remove=vi.spyOn(NativeOccurrenceIndexV2.prototype,"remove");
  const invalidate=vi.spyOn(ExactCadBodyBatch.prototype,"invalidate");
  const clone=vi.spyOn(THREE.Matrix4.prototype,"clone");
  try{
    // New immutable cache objects and face ordinals, identical actual buffers
    // and placement. Native picks must resolve the latest revision and ids.
    const unchanged={...initial,revision:2,caches:initial.caches.map(c=>({...c,triangleFaceIds:["latest-face"]}))};
    display.sync(undefined,unchanged);
    expect(get).not.toHaveBeenCalled();
    expect(upsert).not.toHaveBeenCalled();
    expect(remove).not.toHaveBeenCalled();
    expect(invalidate).not.toHaveBeenCalled();
    clone.mockClear();
    const same=draw();
    expect(clone).not.toHaveBeenCalled(); // no per-row matrix clone from tile prepare
    expect(same).toEqual(before);
    expect(same.every((m,i)=>m===before[i])).toBe(true);
    expect(probe(unchanged,1_000_000+.2,.1)?.pick).toMatchObject({bodyId:"body-0",revision:2,id:"latest-face"});

    const [c0,c1,c2,...rest]=unchanged.caches;
    const moved={...c0,placement:{...c0.placement,origin:{...c0.placement.origin,y:.25}}};
    const replaced:KernelRenderCacheV2={...c1,positions:[[0,0,0],[1.25,0,0],[0,1,0]]};
    const added={...c2,bodyId:"new-native-body"};
    const edited={...unchanged,revision:3,caches:[moved,replaced,...rest,added]};
    get.mockClear();upsert.mockClear();remove.mockClear();
    display.sync(undefined,edited);
    expect(get.mock.calls.map(([r])=>r.objectId).sort()).toEqual(
      ["body-0","body-0","body-1","body-1","new-native-body","new-native-body"]);
    expect(upsert.mock.calls.map(([r])=>r.objectId).sort()).toEqual(
      ["body-0","body-0","body-1","body-1","new-native-body","new-native-body"]);
    expect(remove.mock.calls.map(([r])=>r.objectId)).toEqual(["body-2","body-2"]);
    expect(display.renderSurface("body-0")).toBe(original0);
    expect(display.renderSurface("body-1")).not.toBe(original1);
    expect(display.renderSurface("body-2")).toBeUndefined();
    const after=draw();
    expect(after).toHaveLength(before.length);
    expect(after.filter(m=>!before.includes(m))).toHaveLength(1);
    const submitted=after.flatMap(o=>o.userData.exactBodyBatchSources);
    expect(new Set(submitted)).toHaveProperty("size",10_000);
    expect(submitted).toContain(display.renderSurface("new-native-body")!.uuid);
    expect(probe(edited,1_000_000+.2,.1)).toBeUndefined();
    expect(probe(edited,1_000_000+.2,.45)?.pick).toMatchObject({bodyId:"body-0",revision:3});
    expect(probe(edited,1_000_003+.2,.1)?.pick).toMatchObject({bodyId:"new-native-body",revision:3});
  }finally{get.mockRestore();upsert.mockRestore();remove.mockRestore();invalidate.mockRestore();clone.mockRestore();display.dispose();}
});


it("never offers a selected native tile to the occlusion proof while its actual draw remains",()=>{
  const view=frame(200),display=new KernelReadDisplay();display.sync(undefined,view);
  const sourceIds=["body-0","body-1"].map(id=>display.renderSurface(id)!.uuid);
  const selected=["body-0","body-1"].map(bodyId=>({bodyId,documentId:view.documentId,revision:view.revision,kind:"face" as const,id:"face"}));
  display.setExactSelectionV2(view,selected[0],{bodies:selected,curves:[]},"body");
  let offered:readonly THREE.Object3D[]=[];
  const actual=display.renderBodies(()=>meshes(display.group),undefined,(pairs,draw)=>{
    offered=pairs.map(pair=>pair.surface);return draw();
  });
  expect(actual.some(m=>sourceIds.every(id=>(m.userData.exactBodyBatchSources as string[]|undefined)?.includes(id)))).toBe(true);
  expect(offered.length).toBeGreaterThan(0);
  expect(offered.some(m=>sourceIds.some(id=>(m.userData.exactBodyBatchSources as string[]|undefined)?.includes(id)))).toBe(false);
  expect(sourceIds.every(id=>display.group.children.some(root=>root.children.some(child=>child.uuid===id)))).toBe(true);
  display.dispose();
});


it("materializes only camera-visible native tiles without shadows, reveals new tiles on the first draw, and restores the full caster batch",()=>{
  const view=frame(10_000),display=new KernelReadDisplay();display.sync(undefined,view);
  const roots=display.group.children,source=display.renderSurface("body-0")!,sourceGeometry=source.geometry;
  const camera=new THREE.OrthographicCamera(-4,4,4,-4,.1,40);
  const move=(x:number,z:number)=>{camera.position.set(x,-10,z);camera.lookAt(x,0,z);camera.updateMatrixWorld(true);};
  const capture=(demand?:THREE.Camera)=>display.renderBodies(()=>meshes(display.group),undefined,undefined,demand);
  move(1_000_000,6);
  const first=capture(camera),ids=(rows:THREE.Mesh[])=>rows.flatMap(o=>o.userData.exactBodyBatchSources as string[]);
  expect(first.length).toBeGreaterThan(0);expect(ids(first)).toContain(source.uuid);
  expect(first.length).toBeLessThan(50);
  expect(display.group.children).toBe(roots);
  const transform=vi.spyOn(THREE.Box3.prototype,"applyMatrix4");
  try {expect(capture(camera)).toEqual(first);expect(transform.mock.calls.length).toBe(0);}
  finally{transform.mockRestore();} // stationary view does not retest thousands of tile bounds
  const target=display.renderSurface("body-9950")!;
  move(1_000_000,597);
  const next=capture(camera);expect(ids(next)).toContain(target.uuid);expect(next.length).toBeGreaterThan(first.length);
  expect(next.filter(o=>first.includes(o))).toEqual(first);
  expect(display.group.children).toBe(roots);expect(source.geometry).toBe(sourceGeometry);
  const all=capture();expect(new Set(ids(all))).toEqual(new Set(roots.map(r=>r.children[0].uuid)));
  expect(all.every(o=>o.castShadow)).toBe(true);expect(display.group.children).toBe(roots);
  display.dispose();
});

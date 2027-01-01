import { afterEach, expect, it, vi } from "vitest";
import * as T from "three";
import { Studio } from "./studio";
import { neutral } from "./atmosphere";
import { finishBytes, tileStride } from "../materials/placement";
import { textures } from "../materials/textures";
import { Surfaces, type Source } from "./scene";
import type { KernelReadProjectionV2,KernelRenderCacheV2 } from "../app/kernelReadProjectionV2";
import witness from "../api/canonicalBoxSideWitness.json";

// Actual Studio/Surfaces geometry and camera pipeline, with the GPU boundary
// recorded instead of asking the node test runner to supply a WebGL surface.
vi.mock("three/examples/jsm/controls/OrbitControls.js", () => ({
  OrbitControls: class {
    target = new T.Vector3();
    enabled = true;
    addEventListener() {}
    update() {}
    dispose() {}
  },
}));
vi.mock("../materials/liveDetail", async () => {
  const { finishBytes } = await import("../materials/placement"); const maps = Promise.resolve(new Uint8Array(finishBytes));
  return { liveDetailMaps: () => maps, liveDetailGains: () => new Uint8Array(4) };
});
afterEach(() => vi.unstubAllGlobals());
function fixture() {
  vi.stubGlobal("requestAnimationFrame", vi.fn(() => 1));
  vi.stubGlobal("cancelAnimationFrame", vi.fn());
  vi.stubGlobal("devicePixelRatio", 1);
  vi.stubGlobal("document",{baseURI:"http://localhost/"});
  const canvas = { width: 0, height: 0, clientWidth: 320, clientHeight: 240 } as HTMLCanvasElement;
  const gpu = { set_fixtures: vi.fn(), finish_maps: vi.fn(), finish_gains: vi.fn(), grade: vi.fn(),
    upload: vi.fn(), patch_upload:vi.fn(), environment: vi.fn(), sky_environment:vi.fn(),set_shadows_enabled:vi.fn(),draw: vi.fn(), free: vi.fn() };
  const first = vi.fn(), camera = new T.PerspectiveCamera(45, 4 / 3);
  camera.position.set(4, -6, 3);
  const target = new T.Vector3(1, 0, 0);
  const studio = new Studio(canvas, gpu, () => ({ camera, target }) as never,
    error => { throw Error(error); }, new Uint8Array(), true, first);
  studio.sync = true;
  return { studio, gpu, first, camera, target };
}
function triangle(x = 0): Source {
  return { meshes: [{ id: "wall", name: "wall", layer: "Default", color: [230, 210, 180],
    positions: [[x, 0, 0], [x + 1, 0, 0], [x, 0, 1]], normals: [], indices: [0, 1, 2], edges: [] }], hidden: [] };
}
it("draws real untextured geometry before the finish atlas, follows camera and edits, and stops on dispose", () => {
  const { studio, gpu, first, camera, target } = fixture();
  try {
    studio.draw(1);
    expect(gpu.draw).not.toHaveBeenCalled();
    studio.update(triangle());
    studio.draw(10);
    expect(gpu.upload.mock.calls[0][0]).toHaveLength(36);
    expect(gpu.finish_maps).not.toHaveBeenCalled();
    expect(gpu.draw).toHaveBeenCalledTimes(1);
    expect(first).toHaveBeenCalledTimes(1);
    expect(studio.camera.position.toArray()).toEqual(camera.position.toArray());
    expect(studio.controls.target.toArray()).toEqual(target.toArray());
    studio.update(triangle(2));
    camera.position.x = 5;
    studio.draw(20);
    expect(gpu.upload.mock.calls[gpu.upload.mock.calls.length - 1][0][0]).toBe(2);
    expect(studio.camera.position.x).toBe(5);
    expect(first).toHaveBeenCalledTimes(1);
    studio.sync = false;
    camera.position.x = 7;
    studio.draw(30);
    expect(studio.camera.position.x).toBe(5);
  } finally { studio.dispose(); }
  expect(gpu.free).toHaveBeenCalledTimes(1);
  expect(cancelAnimationFrame).toHaveBeenCalledWith(1);
});
it("waits for actual texture layers on a textured scene instead of drawing an invalid first frame", async () => {
  const { studio, gpu, first } = fixture();
  const material = new T.MeshStandardMaterial();
  material.userData.tile = textures[0];
  const mesh = new T.Mesh(new T.BoxGeometry(), material);
  try {
    studio.update({ meshes: [], hidden: [], furniture: [mesh] });
    studio.draw(10);
    expect(gpu.upload).not.toHaveBeenCalled();
    expect(gpu.draw).not.toHaveBeenCalled();
    expect(first).not.toHaveBeenCalled();
    studio.setAtmosphere({ ...neutral, edgeBevelMm: 6 }, 1);
    expect(gpu.upload).not.toHaveBeenCalled();
    await studio.setAtlas(new Uint8Array(finishBytes));
    studio.draw(20);
    expect(gpu.finish_maps).toHaveBeenCalledTimes(1);
    expect(gpu.upload).toHaveBeenCalledTimes(1);
    expect((gpu.upload.mock.calls[0][2] as Float32Array).some((v, i) => i % tileStride === 8 && Math.abs(v - .006) < 1e-6)).toBe(true);
    expect(gpu.draw).toHaveBeenCalledTimes(1);
    expect(first).toHaveBeenCalledTimes(1);
  } finally { studio.dispose(); mesh.geometry.dispose(); material.dispose(); }
});

const prism=witness.samples[0].reply;
function body(id:string,x:number):KernelRenderCacheV2 {
  return {bodyId:id,placement:{origin:{x,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},
    positions:prism.localMesh.positions as [number,number,number][],normals:prism.localMesh.normals as [number,number,number][],indices:prism.localMesh.indices,edges:prism.localMesh.edges as [number,number,number][],triangleFaceIds:prism.triangleFaceIds,edgeSegmentIds:prism.body.edges.map(e=>e.id)};
}
function nativeView(revision:number,caches:KernelRenderCacheV2[]):KernelReadProjectionV2 {
  return {documentId:"render-native",revision,caches,undoDepth:revision,redoDepth:0,unavailable:[]};
}
const sourceOf=(view:KernelReadProjectionV2):Source=>({view,meshes:[],hidden:[]});
it("submits only a changed native body and keeps a detached export snapshot",()=>{
  const {studio,gpu}=fixture(),a=body("a",0),b=body("b",12),c=body("c",24);
  try {
    studio.update(sourceOf(nativeView(1,[a,b,c])));
    const snapshot=studio.snapshot(320);
    const original=snapshot.vertices.slice();
    const moved={...b,placement:{...b.placement,origin:{x:17,y:2,z:0}}};
    const next=nativeView(2,[a,moved,c]);studio.update(sourceOf(next));
    expect(gpu.upload).toHaveBeenCalledTimes(1);
    expect(gpu.patch_upload).toHaveBeenCalledTimes(1);
    const [data,solid,tiles,emission,placements,dirty]=gpu.patch_upload.mock.calls[0];
    expect([...dirty]).toEqual([36,36]);
    expect(data).toBe(gpu.upload.mock.calls[0][0]);
    const fresh=new Surfaces();const expected=fresh.build(sourceOf(next));
    expect(data).toEqual(expected.data);expect(solid).toEqual(expected.solid);
    expect(tiles).toEqual(expected.tiles);expect(emission).toEqual(expected.emission);expect(placements).toEqual(expected.placements);
    expect(studio.scene.bounds.equals(fresh.bounds)).toBe(true);
    expect(studio.scene.labels).toEqual(fresh.labels);expect(snapshot.vertices).toEqual(original);
    fresh.dispose();
    studio.update(sourceOf(nativeView(3,[a,c])));
    expect(gpu.upload).toHaveBeenCalledTimes(2);
  }finally{studio.dispose();}
});
it("retains the native Block stream while changing only the moved occurrence",()=>{
  const {studio,gpu}=fixture(), prototype=body("block-member",0);
  const style={name:"Member",mode:"normal" as const,layer:"layer",material:null,material_source:"layer" as const};
  const color=[37,67,97,0] as const;
  const matrix=(x:number)=>[[1,0,0,x],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
  const occurrence=(id:string,x:number)=>({...style,id,owner:{kind:"model" as const},definition:"unit",native_transform:matrix(x),metre_transform:matrix(x)});
  const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],materials:[],groups:[],
    layers:[{id:"layer",name:"Layer",parent:null,visible:true,locked:false,material:null,color,plot_color:color,plot_weight_mm:0,expanded:true}],
    definitions:[{id:"unit",name:"Unit",description:"",url:"",url_tag:"",units:0,metres_per_unit:1,custom_unit_name:"",members:["member"]}],
    instances:[occurrence("near",12),occurrence("far",30),occurrence("third",44),occurrence("fourth",56)],objects:[{...style,id:"member",owner:{kind:"definition",id:"unit"},mode:"definition_member",entityId:prototype.bodyId}],definitionViews:[{objectId:"member",cache:prototype}]};
  try {
    const one={...nativeView(1,[]),documentGraph:graph};studio.update(sourceOf(one));
    const before=gpu.upload.mock.calls[0][0];
    const two={...one,revision:2,documentGraph:{...graph,instances:[occurrence("near",18),occurrence("far",30),occurrence("third",44),occurrence("fourth",56)]}};
    studio.update(sourceOf(two));
    const last=gpu.patch_upload.mock.calls[0];
    // Rendered mode hides wires, so these native occurrences use exact per-leaf surfaces.
    expect(last).toBeDefined();expect(last[0]).toBe(before);expect(last[4]).toHaveLength(0);expect([...last[5]]).toEqual([0,36]);
    expect(before).toHaveLength(4*36*12);
    const fresh=new Surfaces(),expected=fresh.build(sourceOf(two));
    expect(last[4]).toEqual(expected.placements);expect(last[0]).toEqual(expected.data);
    expect(studio.scene.bounds.equals(fresh.bounds)).toBe(true);fresh.dispose();
  }finally{studio.dispose();}
});

it("retains native glass order and refreshes the exact material stream when a finish changes",()=>{
  const scene=new Surfaces(),a=body("opaque",0),b=body("glass",12);
  const rgba=[120,170,200,0] as const,black=[0,0,0,0] as const;
  const material=(id:string,transparency:number,diffuse:readonly [number,number,number,number]=rgba)=>({id,name:id,plugin_id:null,render_material_id:null,ambient:black,diffuse,emission:black,specular:black,reflection:black,transparent:black,ior:1.5,reflectivity:0.2,shine:0,transparency,reflection_glossiness:0.5,refraction_glossiness:0.5,fresnel_ior:1.5,shareable:true,disable_lighting:false,fresnel:true,use_texture_alpha:false});
  const graph:NonNullable<KernelReadProjectionV2["documentGraph"]>={status:"ready",metresPerUnit:1,unitSystem:4,sourceOmissions:[],groups:[],definitions:[],instances:[],definitionViews:[],
    layers:[{id:"layer",name:"Layer",parent:null,visible:true,locked:false,material:null,color:rgba,plot_color:black,plot_weight_mm:0,expanded:true}],
    materials:[material("solid",0),material("glass",.7)],objects:[a,b].map((row,i)=>({id:row.bodyId,entityId:row.bodyId,name:row.bodyId,mode:"normal" as const,owner:{kind:"model" as const},layer:"layer",material:i?"glass":"solid",material_source:"object" as const}))};
  try {
    const original={...nativeView(1,[b,a]),documentGraph:graph};
    const first=scene.build(sourceOf(original));expect(first.solid).toBe(36);expect(first.data[9]).toBe(1);expect(first.data[36*12+9]).toBeCloseTo(.3);
    const moved={...b,placement:{...b.placement,origin:{x:16,y:0,z:2}}};
    const next={...original,revision:2,caches:[moved,a]};const changed=scene.build(sourceOf(next));
    expect([...changed.patch!]).toEqual([36,36]);
    const fresh=new Surfaces();let expected=fresh.build(sourceOf(next));expect(changed.data).toEqual(expected.data);expect(scene.labels).toEqual(fresh.labels);
    const paint={...next,revision:3,documentGraph:{...graph,materials:[material("solid",0,[200,40,20,0]),material("glass",.7)]}};
    const repainted=scene.build(sourceOf(paint));expected=fresh.build(sourceOf(paint));
    expect(repainted.data).toEqual(expected.data);expect(scene.labels).toEqual(fresh.labels);expect(repainted.solid).toBe(expected.solid);fresh.dispose();
  }finally{scene.dispose();}
});

it("updates sky alone after the first real environment and does not resubmit identical maps or toggle shadows twice",()=>{
  const {studio,gpu}=fixture();
  const a=new T.DataTexture(new Uint16Array([0x3c00,0x3c00,0x3c00,0x3c00]),1,1),b=new T.DataTexture(new Uint16Array([0x4000,0x3c00,0x3c00,0x3c00]),1,1);
  try {
    studio.sky(a);expect(gpu.environment).toHaveBeenCalledTimes(1);expect(gpu.sky_environment).not.toHaveBeenCalled();
    studio.sky(a);expect(gpu.environment).toHaveBeenCalledTimes(1);
    studio.sky(b);expect(gpu.environment).toHaveBeenCalledTimes(1);expect(gpu.sky_environment).toHaveBeenCalledTimes(1);
    expect(gpu.sky_environment.mock.calls[0][2]).not.toEqual(gpu.environment.mock.calls[0][2]);
    studio.shadowsEnabled=false;studio.shadowsEnabled=false;expect(gpu.set_shadows_enabled.mock.calls).toEqual([[false]]);
    studio.shadowsEnabled=true;expect(gpu.set_shadows_enabled.mock.calls).toEqual([[false],[true]]);
  } finally{a.dispose();b.dispose();studio.dispose();}
});

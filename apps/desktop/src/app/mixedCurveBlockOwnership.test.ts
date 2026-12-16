import {expect,it,vi} from "vitest";
import {DocumentStore} from "./documentStore";
import type {BlockSnapshot} from "./blockTransaction";
import {ExactDocumentRegistry} from "./rhino/exactDocument";
import type {CanonicalBody} from "../api/canonicalKernel";
import {makeBox} from "../core/geometry/meshBuilders";
import {importCadFileBytes} from "../core/geometry/cadIoImport";
import type {CurveData} from "../types/blueprint";

const exactId="exact-panel";
const exactMesh=()=>({...makeBox(4,.5,3,{x:40002,y:50000,z:1.5}),id:exactId,layer:"Default"});
const exactRegistry=()=>ExactDocumentRegistry.fromMixed([{
  shellId:exactId,archive:{version:"canonical",body:{format:"tomo.brep/1",shell:{id:exactId},placement:{origin:{x:40000,y:50000,z:0}}} as CanonicalBody},
  volume:6,triangleFaceIds:Array(12).fill("exact-panel/top"),
}]);
type Pt=[number,number,number];
const line=(id:string,a:Pt,b:Pt):CurveData=>({id,name:id,layer:"Default",closed:false,kind:"Line",points:[a,b].map(([x,y,z])=>({x,y,z}))});
function fixture() {
  const block=(id:string,insertion:Pt,scale:number,angleDeg:number)=>{
    const ids=[id+"-a",id+"-b"];
    return {id,instanceId:id,blockName:"SharedFrame",insertion,scale,angleDeg,objectIds:ids,memberIds:[...ids]};
  };
  const relations:BlockSnapshot={
    blocks:[{name:"SharedFrame",basePoint:[0,0,0],meshes:[],curves:[
      line("definition-a",[0,0,0],[2,0,0]),line("definition-b",[2,0,0],[2,1,0]),
    ]}],
    blockInstances:[block("left",[40000,50000,2],2,90),block("right",[40010,50005,1],1,0)],
  };
  const curves=[
    line("left-a",[40000,50000,2],[40000,50004,2]),
    line("left-b",[40000,50004,2],[39998,50004,2]),
    line("right-a",[40010,50005,1],[40012,50005,1]),
    line("right-b",[40012,50005,1],[40012,50006,1]),
  ];
  const obj="o SiteFaceA\nv 101 13 17\nv 104 13 17\nv 101 15 17\nf 1 2 3\no SiteFaceB\nv 201 23 27\nv 204 23 27\nv 201 25 27\nf 4 5 6\n";
  const meshes=importCadFileBytes("site-faces.obj",new TextEncoder().encode(obj)).meshes;
  return {rel:relations,curves,meshes};
}

const capture=()=>undefined;
const ignore=()=>{};
const ownerMove={instanceId:"left", memberIds:["left-a","left-b"], delta:[4,-3,2] as Pt};
function build(){
  const f=fixture(), store=new DocumentStore<void>(), mesh=exactMesh(), registry=exactRegistry();
  expect(store.commit({exactRegistry:null,sceneMeshes:f.meshes,sceneCurves:f.curves,...f.rel},capture,ignore,"replace")).toBe(true);
  return {f,store,mesh,registry};
}
function active(){
  const {f,store,mesh,registry}=build();
  expect(store.admitMixedCurveBlocks({exactRegistry:registry,sceneMeshes:[...f.meshes,mesh]},f.rel,capture,ignore)).toBe(true);
  return {store,f,mesh,registry};
}
function unchanged(store:DocumentStore<void>,run:(publish:()=>void)=>boolean) {
  const before=store.getSnapshot(), {revision,marker,session}=store, publish=vi.fn();
  expect(run(publish)).toBe(false);
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
  expect(store.revision).toBe(revision);
  expect(store.marker).toBe(marker);
  expect(store.session).toBe(session);
}

it("moves a whole curve placement in one revision without touching the sibling, definition, imported meshes or exact owner; Undo/Redo pair ties",()=>{
  const {store,mesh,registry}=active(), before=store.getSnapshot(), {revision}=store;
  const original=before.mixedCurveBlocks!;
  const publish=vi.fn();
  expect(store.moveMixedCurveBlock(ownerMove,new Set(),capture,publish)).toBe(true);
  const moved=store.getSnapshot(), relations=moved.mixedCurveBlocks!;
  expect(store.revision).toBe(revision+1);
  expect(publish).toHaveBeenCalledTimes(1); expect(publish).toHaveBeenCalledWith(moved);
  expect(relations.blocks).toBe(original.blocks);
  expect(relations.blockInstances[1]).toBe(original.blockInstances[1]);
  expect(relations.blockInstances[0].insertion).toEqual([40004,49997,4]);
  expect(moved.sceneCurves[0].points).toEqual([{x:40004,y:49997,z:4},{x:40004,y:50001,z:4}]);
  expect(moved.sceneCurves[2]).toBe(before.sceneCurves[2]);
  expect(moved.sceneMeshes).toBe(before.sceneMeshes);
  expect(moved.sceneMeshes[2]).toBe(mesh);
  expect(moved.exactRegistry).toBe(registry);
  expect(store.undo(capture,ignore)).toBe(true);
  expect(store.getSnapshot().mixedCurveBlocks).toBe(original);
  expect(store.getSnapshot().sceneCurves).toEqual(before.sceneCurves);
  expect(store.getSnapshot().exactRegistry).toBe(registry);
  expect(store.redo(capture,ignore)).toBe(true);
  expect(store.getSnapshot().mixedCurveBlocks).toBe(relations);
  expect(store.getSnapshot().sceneCurves).toEqual(moved.sceneCurves);
  expect(store.getSnapshot().sceneMeshes[2]).toBe(mesh);
});

it.each(["delete","geometry-only","placement-only","clear ownership","demote"] as const)(
  "rejects direct member or relation patch: %s",
  mutation=>{
    const {store}=active(), before=store.getSnapshot();
    const patch=mutation==="delete"?{sceneCurves:before.sceneCurves.filter(c=>c.id!=="left-a")}:
      mutation==="geometry-only"?{sceneCurves:before.sceneCurves.map(c=>c.id==="left-a"?{...c,points:c.points.slice(1)}:c)}:
      mutation==="placement-only"?{blockInstances:before.mixedCurveBlocks!.blockInstances.map(b=>({...b,insertion:[0,0,0] as Pt}))}:
      mutation==="demote"?{exactRegistry:null,sceneMeshes:before.sceneMeshes.filter(m=>m.id!==exactId)}:{blockInstances:[]};
    unchanged(store,publish=>store.commit(patch,capture,publish));
  },
);

it("rejects partial, sibling or exact selections and a protected target without affecting timeline",()=>{
  const {store}=active();
  for(const memberIds of [["left-a"],["left-a","right-b"],["left-a","left-b","right-a"],["left-a","left-b",exactId]]) {
    unchanged(store,publish=>store.moveMixedCurveBlock({...ownerMove,memberIds},new Set(),capture,publish));
  }
  unchanged(store,publish=>store.moveMixedCurveBlock(ownerMove,new Set(["left-b"]),capture,publish));
  unchanged(store,publish=>store.moveMixedCurveBlock({...ownerMove,delta:[NaN,0,0]},new Set(),capture,publish));
  expect(store.commit({hiddenCurveIds:["left-a"]},capture,ignore)).toBe(true);
  unchanged(store,publish=>store.moveMixedCurveBlock(ownerMove,new Set(),capture,publish));
});

it("disallows exact shell IDs as instance IDs or as ordinary block member IDs, and rejects spoofed placement",()=>{
  for(const mode of ["exact-instance","exact-member","sibling-member","spoofed-insertion"] as const){
    const {store,f,mesh,registry}=build();
    const [left]=f.rel.blockInstances;
    if(mode==="exact-instance") left.id=left.instanceId=exactId;
    else if(mode==="exact-member" || mode==="sibling-member") {
      left.objectIds[0]=mode==="exact-member" ? exactId : "right-a";
      left.memberIds![0]=left.objectIds[0];
    } else left.insertion[0]+=1;
    unchanged(store,publish=>store.admitMixedCurveBlocks({exactRegistry:registry,sceneMeshes:[...f.meshes,mesh]},f.rel,capture,publish));
  }
  const {store}=active(), before=store.getSnapshot(), intruder={...exactMesh(),id:"left"};
  unchanged(store,publish=>store.commit({sceneMeshes:[...before.sceneMeshes,intruder]},capture,publish));
});

it("defensively snapshots declared relations and world curves, but preserves unrelated mixed ordinary OBJ edits",()=>{
  const {store,f,mesh,registry}=active(), before=store.getSnapshot();
  f.rel.blocks[0].curves[0].points[0].x=1234;
  f.rel.blockInstances[0].insertion[0]=1234;
  f.curves[0].points[0].x=1234;
  expect(before.mixedCurveBlocks!.blocks[0].curves[0].points[0].x).toBe(0);
  expect(before.mixedCurveBlocks!.blockInstances[0].insertion[0]).toBe(40000);
  expect(before.sceneCurves[0].points[0].x).toBe(40000);
  expect(Object.isFrozen(before.sceneCurves[0].points[0])).toBe(true);
  const meshes=before.sceneMeshes.map(m=>m.id==="SiteFaceA"?{...m,positions:m.positions.map(([x,y,z])=>[x+7,y,z] as Pt)}:m);
  expect(store.commit({sceneMeshes:meshes},capture,ignore)).toBe(true);
  expect(store.getSnapshot().sceneMeshes[0].positions[0]).toEqual([108,13,17]);
  expect(store.getSnapshot().sceneMeshes[2]).toBe(mesh);
  expect(store.getSnapshot().mixedCurveBlocks).toBe(before.mixedCurveBlocks);
  expect(store.getSnapshot().exactRegistry).toBe(registry);
});

it("does not enroll ordinary-only v2 via a normal commit, and Undo of explicit attach restores that ordinary history boundary",()=>{
  const {store,f,registry,mesh}=build();
  expect(store.getSnapshot().mixedCurveBlocks).toBeUndefined();
  let before=store.getSnapshot();
  expect(store.commit({sceneCurves:[...before.sceneCurves]},capture,ignore)).toBe(true);
  before=store.getSnapshot();
  expect(store.admitMixedCurveBlocks({exactRegistry:registry,sceneMeshes:[...before.sceneMeshes,mesh]},f.rel,capture,ignore)).toBe(true);
  expect(store.undo(capture,ignore)).toBe(true);
  expect(store.getSnapshot().mixedCurveBlocks).toBeUndefined();
  expect(store.getSnapshot().exactRegistry).toBeNull();
  expect(store.getSnapshot().sceneCurves).toEqual(before.sceneCurves);
  expect(store.redo(capture,ignore)).toBe(true);
  expect(store.getSnapshot().mixedCurveBlocks).toEqual(f.rel);
});

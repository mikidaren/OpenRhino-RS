import {expect,it,vi} from "vitest";
import {DocumentStore} from "../app/documentStore";
import {decodeSketchRectangleOwners,sketchRectangleRegionAt} from "../app/sketchRectangleOwners";
import {defaultArchProps} from "../rhino/arch";
import {deserializeTomo3DProject,serializeTomo3DProjectStrict,type Tomo3DProjectState} from "./projectIO";
import {declaresSketchRectangleProject,deserializeSketchRectangleProject,serializeSketchRectangleProject} from "./sketchRectangleProject";
import {makeRectangleSurface} from "./geometry/rectangleSurface";
import {rectangleInsetGeometry} from "./geometry/rectangleInsetPull";
import {toVec3,type Pt} from "./geometry/math";

const corners=(d=0,z=0):[Pt,Pt,Pt,Pt]=>[[d,d,z],[4-d,d,z],[4-d,4-d,z],[d,4-d,z]];
const ids=(prefix:string)=>[0,1,2,3].map(i=>prefix+":"+i);
const outer={regionId:"ring",boundary:{corners:corners(),edgeIds:ids("outer")}};
const inset={regionId:"center",boundary:{corners:corners(.5),edgeIds:ids("seam")},distance:.5};
const sheet=(height:number)=>{
  const shape={meshId:"sheet",outer,inset,...(height?{lift:{height,top:{corners:corners(.5,height),edgeIds:ids("top")},
    wallRegionIds:ids("wall"),riserEdgeIds:ids("riser")}}:{})};
  const owners=decodeSketchRectangleOwners({format:"tomo.sketch-rectangles/"+(height?2:1),owners:[shape]});
  const pts=corners().map(toVec3), m=makeRectangleSurface(pts)!;
  const {positions,indices,normals,edges}=rectangleInsetGeometry(pts,.5,height)!;
  const display={...m,positions,indices,normals,edges,id:"sheet",name:"Plate",layer:"Envelope",color:[201,88,20] as Pt,opacity:.74};
  const state:Tomo3DProjectState={name:"Test plate",savedAt:"2026-12-15T00:00:00Z",
    meshes:[{...m,id:"ordinary-first"},display,{...m,id:"ordinary-last"}],
    curves:[{id:"neighbor-line",kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:0,y:8,z:0}],layer:"Default"}],
    layers:[{name:"Default",color:[180,180,180]},{name:"Envelope",color:[210,208,199]}],
    activeLayer:"Envelope",archPropsMap:{sheet:{...defaultArchProps(display),comments:"kept for plate"}},
    lockedMeshIds:["sheet"],hiddenMeshIds:["sheet"]};
  return {owners,state};
};

it.each([0,-2])("cold-loads signed height %s without archived display triangles for the owner",height=>{
  const {owners,state}=sheet(height);
  const raw=serializeSketchRectangleProject(state,owners);
  const old=deserializeTomo3DProject(raw);
  expect(old).toMatchObject({ok:false,error:expect.stringMatching(/schemaVersion 7/)});
  const wire=JSON.parse(raw);
  expect(wire.project.meshes.map((m:{id:string})=>m.id)).toEqual(["ordinary-first","ordinary-last"]);
  expect(wire.ownedRectangleStyles).toEqual([{meshId:"sheet",slot:1,name:"Plate",layer:"Envelope",color:[201,88,20],opacity:.74}]);
  const reopened=deserializeSketchRectangleProject(raw);
  expect(reopened.ok).toBe(true);
  if(!reopened.ok) throw Error(reopened.error);
  const oldProjection=deserializeTomo3DProject(serializeTomo3DProjectStrict(state));
  expect(oldProjection.ok).toBe(true);
  if(!oldProjection.ok) throw Error(oldProjection.error);
  expect(reopened.project).toEqual(oldProjection.project);
  expect(reopened.owners).toEqual(owners);
  const s=new DocumentStore<number>();
  const {project}=reopened;
  expect(s.commit({exactRegistry:null,sceneMeshes:project.meshes,sceneCurves:project.curves,
    sketchRectangleOwners:reopened.owners},()=>0,()=>{},"replace")).toBe(true);
  expect(s.hasHistory).toBe(false);
  const after=s.getSnapshot(), owner=after.sketchRectangleOwners[0]!;
  expect(after.sceneMeshes.map(m=>m.id)).toEqual(["ordinary-first","sheet","ordinary-last"]);
  expect(sketchRectangleRegionAt(owner,after.sceneMeshes[1]!,8)).toBe("center");
  expect(sketchRectangleRegionAt(owner,after.sceneMeshes[1]!,10)).toBe(height?"wall:0":undefined);
  expect(project.archPropsMap?.sheet?.comments).toBe("kept for plate");
  expect([project.hiddenMeshIds,project.lockedMeshIds]).toEqual([["sheet"],["sheet"]]);
  expect(serializeSketchRectangleProject(project,after.sketchRectangleOwners)).toBe(raw);
});

it("refuses wrong owner/appearance, duplicate JSON keys and unknown project payloads without a replacement",()=>{
  const {state,owners}=sheet(0), raw=serializeSketchRectangleProject(state,owners);
  const next=()=>JSON.parse(raw);
  const variants=[
    (w:any)=>{w.ownedRectangleStyles[0].positions=[[0,0,0]];},
    (w:any)=>{w.ownedRectangleStyles[0].meshId="not-the-owner";},
    (w:any)=>{w.project.meshes.push(state.meshes![1]);},
    (w:any)=>{w.project.groups=[{name:"unauthorized",ids:["sheet","ordinary-first"]}];},
    (w:any)=>{w.project.hiddenMeshIds=["unknown"];},
    (w:any)=>{w.project.cadLineReferences=[];},
    (w:any)=>{w.sketchRectangleOwners.format="tomo.sketch-rectangles/2";},
    (w:any)=>{w.schemaVersion="7";},
  ];
  const store=new DocumentStore<number>(), before=store.getSnapshot(), publish=vi.fn();
  const bad=[...variants.map(change=>{const w=next();change(w);return JSON.stringify(w);}),
    raw.replace('"name": "Plate"','"name": "Bad", "\\u006eame": "Plate"'),
    raw.replace('"schemaVersion": 7','"schemaVersion": 2, "schemaVersion": 7')];
  for(const input of bad) {
    expect(declaresSketchRectangleProject(JSON.parse(input))).toBe(true);
    const selected=deserializeSketchRectangleProject(input);
    if(selected.ok) store.commit({exactRegistry:null,sceneMeshes:selected.project.meshes,sceneCurves:selected.project.curves,
      sketchRectangleOwners:selected.owners},()=>0,publish,"replace");
    expect(selected.ok).toBe(false);
  }
  expect(publish).not.toHaveBeenCalled();
  expect(store.getSnapshot()).toBe(before);
});

it("won't save a mismatched display or retained/exact mixture; real legacy input still opens unchanged",()=>{
  const {owners,state}=sheet(0);
  const badMesh={...state.meshes![1]!,indices:[...state.meshes![1]!.indices].reverse()};
  expect(()=>serializeSketchRectangleProject({...state,meshes:[badMesh]},owners)).toThrow();
  expect(()=>serializeSketchRectangleProject({...state,cadLineReferences:[] as unknown as NonNullable<Tomo3DProjectState["cadLineReferences"]>},owners)).toThrow();
  expect(()=>serializeSketchRectangleProject({...state,exactBodies:[]},owners)).toThrow();
  const ordinary=serializeTomo3DProjectStrict(state);
  expect(deserializeTomo3DProject(ordinary).ok).toBe(true);
  expect(declaresSketchRectangleProject(JSON.parse(ordinary))).toBe(false);
  expect(deserializeSketchRectangleProject(ordinary).ok).toBe(false);
});

it("migrates a matching legacy V7 header pair without loosening the nested project check", () => {
  const { state, owners } = sheet(-2);
  const canonical = serializeSketchRectangleProject(state, owners);
  const legacy = JSON.parse(canonical);
  legacy.app = "OpenRhino-RS";
  expect(deserializeSketchRectangleProject(JSON.stringify(legacy)).ok).toBe(false);
  legacy.project.app = legacy.app;
  const reopened = deserializeSketchRectangleProject(JSON.stringify(legacy));
  if (!reopened.ok) throw Error(reopened.error);
  expect(serializeSketchRectangleProject(reopened.project, reopened.owners)).toBe(canonical);
});

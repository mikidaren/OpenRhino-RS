import {expect,it,vi} from "vitest";
import type {CanonicalBody,CanonicalReply} from "../../api/canonicalKernel";
import type {CurveData} from "../../types/blueprint";
import {makeBox} from "../../core/geometry/meshBuilders";
import {DocumentStore} from "../documentStore";
import type {DocSnapshot,LayerState} from "../types";
import {createCanonicalBoxService,type CanonicalBoxInput} from "./canonicalBox";
import {solveCanonicalExtrusion} from "./canonicalExtrusion";
import {canonicalPart} from "./prismPilot";

vi.mock("../../api/canonicalKernel",()=>({runCanonical:vi.fn()}));
vi.mock("./canonicalExtrusion",async importOriginal=>{
  const actual=await importOriginal<typeof import("./canonicalExtrusion")>();
  return {...actual,solveCanonicalExtrusion:vi.fn()};
});

const box:CanonicalBoxInput={dims:[4,3,2],placement:{
  origin:{x:3,y:2,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1},
}};
const extrusion={profileId:"source",height:-.15};

// Only receipt/host behavior is doubled. The separately verified extrusion
// constructor and Native/WASM graph/geometry checks are not replaced here.
function reply(id:string):Extract<CanonicalReply,{ok:true}> {
  const top=id+"/face/z+",localMesh={...makeBox(4,3,2,{x:0,y:0,z:1}),id};
  const body:CanonicalBody={format:"tomo.brep/1",placement:box.placement,
    shell:{id,topFace:top,faces:[top]},vertices:[],edges:[],coedges:[],loops:[],faces:[]};
  return {ok:true,protocolVersion:1,unit:"m",body,localMesh,
    localTopology:{shellId:id,volume:24,topFaceId:top,faces:[]},triangleFaceIds:Array(12).fill(top)};
}

function fixture() {
  const store=new DocumentStore<null>(),capture=()=>null,publish=()=>{};
  const source:CurveData={id:"source",layer:"Profiles",closed:true,kind:"Rectangle",
    points:[{x:0,y:0,z:4},{x:2,y:0,z:4},{x:2,y:1,z:4},{x:0,y:1,z:4}]};
  const peer:CurveData={id:"peer",kind:"Line",closed:false,points:[{x:0,y:0,z:0},{x:2,y:1,z:0}]};
  const curves=[peer,source];
  const ordinary=JSON.parse(JSON.stringify({...makeBox(2,3,1,{x:-8,y:4,z:.5}),id:"ordinary",layer:"Default"}));
  store.commit({exactRegistry:null,sceneMeshes:[ordinary],sceneCurves:curves},capture,publish,"replace");
  const profileSelection={
    selectedCurveIds:["source"],selectedMeshIds:[] as string[],lockedCurveIds:[] as string[],otherSelection:false,
    layers:[{name:"Default",color:[180,180,180]},{name:"Profiles",color:[158,158,158]}] as LayerState[],
  };
  const active={layer:"Default",writable:true,relations:{}};
  const commit=vi.fn((patch:Partial<DocSnapshot>)=>store.commit(patch,capture,publish));
  const solve=vi.mocked(solveCanonicalExtrusion);
  solve.mockReset().mockImplementation(async(plan,layer)=>canonicalPart(reply(plan.request.shellId),layer));
  const prepare=createCanonicalBoxService({
    read:()=>({session:store.session,revision:store.revision,scene:store.getSnapshot(),...active,profileSelection}),
    commit,
  },async request=>reply(request.shellId));
  return {store,source,peer,ordinary,curves,capture,publish,profileSelection,active,commit,solve,prepare};
}

it("uses one receipt sequence and an additive transaction for hand or AI Box and extrusion",async()=>{
  const {store,curves,source,ordinary,capture,publish,commit,prepare}=fixture();
  const initial=store.getSnapshot();
  const boxReceipt=await prepare(box);
  const sameHostedExtrude=prepare.prepareCanonicalExtrusion;
  const extrudeReceipt=await sameHostedExtrude(extrusion);
  expect(store.getSnapshot()).toBe(initial);
  expect(boxReceipt.confirm()).toBe(false);
  expect(extrudeReceipt.confirm()).toBe(true);
  expect(extrudeReceipt.confirm()).toBe(false);
  expect(commit).toHaveBeenCalledTimes(1);
  const patch=commit.mock.calls[0]![0];
  expect(patch).not.toHaveProperty("sceneCurves");
  expect(patch).not.toHaveProperty("cadLineReferences");
  expect(patch.selectedCurveIds).toEqual([]);
  const current=store.getSnapshot();
  expect(current.sceneCurves).toBe(curves);
  expect(current.sceneCurves[1]).toBe(source);
  expect(current.sceneMeshes[0]).toBe(ordinary);
  expect(current.exactRegistry?.get(extrudeReceipt.mesh.id)).toBeDefined();
  expect(store.undo(capture,publish)).toBe(true);
  expect(store.getSnapshot().sceneCurves).toEqual(curves);
  expect(store.getSnapshot().sceneMeshes).toEqual([ordinary]);
  expect(store.undo(capture,publish)).toBe(false);
});

it.each(["selection","whole selection","other selection","source lock","source layer lock","source layer hidden",
  "hidden curve","output layer","replacement","in-place source","in-place identity swap","duplicate layer"] as const)(
  "cannot publish a prepared extrusion after %s changes",async change=>{
    const {store,source,peer,capture,publish,active,profileSelection,commit,prepare}=fixture();
    const receipt=await prepare.prepareCanonicalExtrusion(extrusion);
    if(change==="selection") profileSelection.selectedCurveIds=["peer"];
    if(change==="whole selection") profileSelection.selectedMeshIds=["ordinary"];
    if(change==="other selection") profileSelection.otherSelection=true;
    if(change==="source lock") profileSelection.lockedCurveIds=[source.id!];
    if(change==="source layer lock") profileSelection.layers[1]!.layerLocked={meshIds:[],curveIds:[source.id!]};
    if(change==="source layer hidden") profileSelection.layers[1]!.layerHidden={meshIds:[],curveIds:[source.id!]};
    if(change==="hidden curve") store.commit({hiddenCurveIds:[source.id!]},capture,publish,"update");
    if(change==="output layer") active.layer="Other";
    if(change==="replacement") store.commit({exactRegistry:null,sceneMeshes:[],sceneCurves:[]},capture,publish,"replace");
    if(change==="in-place source") source.points[0]!.x+=1;
    if(change==="in-place identity swap"){source.id="peer";peer.id="source";}
    if(change==="duplicate layer")profileSelection.layers.push({...profileSelection.layers[1]!});
    const {revision,session}=store,before=store.getSnapshot();
    expect(receipt.confirm()).toBe(false);
    expect(commit).not.toHaveBeenCalled();
    expect(store.getSnapshot()).toBe(before);
    expect([store.revision,store.session]).toEqual([revision,session]);
  },
);

it("refuses before solving a locked source and revokes a late extrusion when a Box starts",async()=>{
  const {store,source,profileSelection,commit,solve,prepare}=fixture();
  const previous=await prepare(box);
  profileSelection.lockedCurveIds=[source.id!];
  await expect(prepare.prepareCanonicalExtrusion(extrusion)).rejects.toThrow(/visible|unlocked/);
  expect(previous.confirm()).toBe(false);
  expect(solve).not.toHaveBeenCalled();

  profileSelection.lockedCurveIds=[];
  let finish=()=>{};
  solve.mockImplementationOnce((plan,layer)=>new Promise(resolve=>{
    finish=()=>resolve(canonicalPart(reply(plan.request.shellId),layer));
  }));
  const late=prepare.prepareCanonicalExtrusion(extrusion);
  const fresh=await prepare(box);
  finish();
  await expect(late).rejects.toThrow(/preview expired/);
  expect(commit).not.toHaveBeenCalled();
  expect(store.hasHistory).toBe(false);
  fresh.cancel();
  expect(fresh.confirm()).toBe(false);
  expect(commit).not.toHaveBeenCalled();
});

it("treats a failed superseded kernel reply as expired without touching the newer Box receipt",async()=>{
  const {store,commit,solve,prepare}=fixture();
  let fail=()=>{};
  solve.mockImplementationOnce(()=>new Promise((_,reject)=>{fail=()=>reject(Error("kernelUnavailable"));}));
  const pending=prepare.prepareCanonicalExtrusion(extrusion);
  const current=await prepare(box);
  fail();
  await expect(pending).rejects.toThrow(/preview expired/);
  expect(commit).not.toHaveBeenCalled();
  expect(store.hasHistory).toBe(false);
  expect(current.confirm()).toBe(true);
  expect(commit).toHaveBeenCalledOnce();
});

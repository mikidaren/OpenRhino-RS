import {makeBox} from "../core/geometry/meshBuilders";
import {createSubDBoxCage} from "../core/geometry/subd";
import {extractCoplanarFaceRegion} from "../rhino/arch";
import {captureFacePick} from "./rhino/pushPullEdit";
import {SubDChainSession} from "./subdChainSession";
import {createElement} from "react";
import {renderToString} from "react-dom/server";
import {afterEach, beforeEach, describe, expect, it, vi} from "vitest";
import {applyInteractivePoint, startInteractiveSession} from "../rhino/interactive";
import {setViewportInteractionProfile, viewportInteractionProfile} from "../rhino/interactionPreference";
import type {CurveData, TriMeshData} from "../types/blueprint";
import {applySuperLineOutcome} from "./profileSuperLine";
import {createSuperLineAuthority} from "./rhino/superLineSplit";
import type {TrayObjectBrush} from "./sketchUpMaterial";
import type {DocSnapshot} from "./types";
import {useProfileMaterials,useProfileTools,useProfilePushPull,useProfileSubDPicking} from "./useProfileTools";

let original:ReturnType<typeof viewportInteractionProfile>;
beforeEach(()=>{original=viewportInteractionProfile();setViewportInteractionProfile("sketchup");});
afterEach(()=>setViewportInteractionProfile(original));

function pencilScene() {
  const doc={session:{}, revision:0, marker:0};
  const state={curves:[] as CurveData[], meshes:[] as TriMeshData[],
    picker:startInteractiveSession("Line",{},[],undefined,undefined,undefined,true)};
  const commit=vi.fn((patch:Partial<DocSnapshot>)=>{
    if(patch.sceneCurves)state.curves=patch.sceneCurves;
    if(patch.sceneMeshes)state.meshes=patch.sceneMeshes;
    doc.revision++; doc.marker++;
  });
  const host:Parameters<typeof applySuperLineOutcome>[0]={
    documentStore:doc,layer:"Default",zh:false,pencilDraft:{current:undefined},superLines:createSuperLineAuthority(),
    layerWritable:()=>true,mayCreateGeometry:()=>true,canSplit:()=>false,modelIds:()=>new Set(),
    readCurves:()=>state.curves,readMeshes:()=>state.meshes,readArch:()=>({}),
    uniqueCurveName:base=>base,uniqueMeshName:base=>base,commit,
    setSession(next){if(next)state.picker=next;},created:vi.fn(),committed:vi.fn(),log:vi.fn(),
  };
  function click(pt:[number,number,number]) {
    const outcome=applyInteractivePoint(state.picker,pt,host.layer,state.meshes);
    const next=applySuperLineOutcome(host,state.picker,outcome);
    if(next?.session)state.picker=next.session;
    return next;
  }
  return {host,state,click,commit,doc};
}

describe("profile SuperLine transactions",()=>{
  it("uses the newly published edges to close a stroke into one surface; the closing click is one history change",()=>{
    const {state,click,host,commit,doc}=pencilScene();
    expect(click([0,0,0])?.status).toBe("continue");
    expect(click([2,0,0])).toBeUndefined();
    const edge=state.curves[0]!;
    expect(host.superLines.owns(doc.session,edge)).toBe(true);
    click([0,2,0]); expect(state.curves).toHaveLength(2);
    const previous=doc.revision;
    click([0,0,0]);
    expect(doc.revision).toBe(previous+1);
    expect(state.curves).toHaveLength(0);
    expect(state.meshes).toHaveLength(1);
    expect(commit.mock.lastCall?.[0].selectedMeshIds).toEqual([state.meshes[0]!.id]);
    expect(state.picker.pickedPoints).toEqual([]);
  });
  it.each(["session","revision","marker","layer"] as const)("retires the first click on a changed %s without adding an edge",key=>{
    const {click,commit,doc,state,host}=pencilScene();
    click([0,0,0]);
    if(key==="session")doc.session={};
    else if(key==="layer")host.layer="moved";
    else doc[key]++;
    expect(click([1,0,0])?.status).toBe("continue");
    expect(state.picker.pickedPoints).toEqual([]);
    expect(host.pencilDraft.current).toBeUndefined();
    expect(commit).not.toHaveBeenCalled();
  });
  it("does not add geometry after leaving the SketchUp interaction profile",()=>{
    const {click,commit}=pencilScene();
    click([0,0,0]);setViewportInteractionProfile("rhino");
    expect(click([1,0,0])?.status).toBe("cancel");
    expect(commit).not.toHaveBeenCalled();
  });
});

function paintScene() {
  const documentStore={session:{},revision:0};
  const mesh:TriMeshData={id:"box",name:"box",layer:"Default",color:[1,2,3],positions:[],normals:[],edges:[],indices:[]};
  const members:string[]=[];
  const ports:Parameters<typeof useProfileMaterials>[0]={
    documentStore,readSketchUpMaterialScope:()=>({scene:[mesh],arch:{},layers:[{name:"Default"}],blocked:new Set()}),
    currentSketchUpMaterialIds:()=>[],canSketchUpObjectPaint:()=>true,canPick:()=>true,
    focusViewport:vi.fn(),groupMembers:()=>members,refuseRectangleLegacyEdit:()=>false,
    commit:vi.fn(()=>{documentStore.revision++;}),lang:"en",log:vi.fn(),
  };
  // Mount real React hooks and drive their live leases, never JSX or source strings.
  let tools!:ReturnType<typeof useProfileMaterials>;
  function Capture(){tools=useProfileMaterials(ports);return null;}
  renderToString(createElement(Capture));
  const brush:TrayObjectBrush={name:"Custom",materialId:"default",color:"#aabbcc",appearance:{roughness:0.4,metalness:0.1,opacity:1}};
  return {tools,ports,documentStore,brush,members};
}
describe("SketchUp one-shot paint and sample",()=>{
  it("copies the armed brush and consumes the hit before committing, even on a second click",()=>{
    const {tools,ports,brush}=paintScene();
    tools.beginSketchUpObjectPaint(brush);
    brush.appearance!.roughness=0.9;
    tools.paintSketchUpObject("box");tools.paintSketchUpObject("box");
    expect(ports.commit).toHaveBeenCalledTimes(1);
    expect(ports.commit).toHaveBeenCalledWith(expect.objectContaining({
      sceneMeshes:[expect.objectContaining({id:"box",color:[170,187,204],roughness:0.4})],
    }));
    expect(tools.sketchUpObjectPaintLease.current).toBeNull();
  });
  it("refuses a stale document or a hit that joined a group after arming, and does not fall back to selection",()=>{
    const {tools,ports,brush,documentStore,members}=paintScene();
    tools.beginSketchUpObjectPaint(brush);documentStore.session={};tools.paintSketchUpObject("box");
    tools.beginSketchUpObjectPaint(brush);documentStore.revision++;tools.paintSketchUpObject("box");
    tools.beginSketchUpObjectPaint(brush);members.push("box");tools.paintSketchUpObject("box");
    members.pop();tools.paintSketchUpObject("box");
    expect(ports.commit).not.toHaveBeenCalled();
  });
  it("sampler and painter cancel each other and a miss spends the tool",()=>{
    const {tools,ports,brush}=paintScene();
    tools.beginSketchUpObjectPaint(brush);tools.beginSketchUpMaterialPick();
    expect(tools.sketchUpObjectPaintLease.current).toBeNull();
    expect(tools.sketchUpMaterialPickLease.current).not.toBeNull();
    tools.beginSketchUpObjectPaint(brush);
    expect(tools.sketchUpMaterialPickLease.current).toBeNull();
    tools.paintSketchUpObject(null);tools.paintSketchUpObject("box");
    expect(ports.commit).not.toHaveBeenCalled();
  });
});


function mount<T>(use:()=>T):T {
  let mounted!:T;
  function Harness(){mounted=use();return null;}
  renderToString(createElement(Harness));
  return mounted;
}
describe("profile face and SubD picking",()=>{
  it("publishes only a confirmed face and refuses a stale picked face after a revision change",()=>{
    const mesh={...makeBox(2,2,2,{x:0,y:0,z:1}),id:"wall",layer:"L1"};
    const face=extractCoplanarFaceRegion(mesh,0)!;
    const read:ReturnType<Parameters<typeof captureFacePick>[1]>={
      session:{},revision:0,face,selectedMeshIds:[],selectedCurveIds:[],meshes:[mesh],
      locked:[],hidden:[],deleted:[],linked:false,layers:[],
    };
    const pickedFace={current:captureFacePick(face,()=>read)};
    const commit=vi.fn(),log=vi.fn();
    const ports:Parameters<typeof useProfilePushPull>[0]={exactRegistry:{current:null},pickedFace,readFaceDocument:()=>read,
      subObjectRef:{current:face},sceneMeshesRef:{current:[mesh]},lastCreatedIdsRef:{current:[]},rhinoOptionsRef:{current:{units:"m"}},commit,log};
    const tools=mount(()=>useProfilePushPull(ports));
    tools.handleSubObjectPushPull(face,0.25,true);
    expect(commit).toHaveBeenCalledTimes(1);
    expect(commit.mock.calls[0]?.[0].sceneMeshes[0]).not.toBe(mesh);
    expect(ports.lastCreatedIdsRef.current).toEqual(["wall"]);
    const armed=tools.startFaceEdit(face,true)!;
    read.revision++;
    tools.commitFaceEdit(armed,0.25,true);
    expect(commit).toHaveBeenCalledTimes(1);
    expect(log.mock.lastCall?.[0]).toBe("error");
  });
  it("restores live chain picks on cancel and refuses a changed cage on accept",()=>{
    const state=mount(useProfileTools);
    const cage={...createSubDBoxCage(),smooth:true,level:2};
    let current=cage;
    const pick=mount(()=>useProfileSubDPicking({...state,liveChainCage:()=>current,selectComponents:vi.fn(),lang:"en",log:vi.fn()}));
    const chain=new SubDChainSession("ring",[],new Map([["m",cage]]));
    state.chainRef.current=chain;
    const first=cage.faces[0]!;
    chain.pick("m",[first[0]!,first[1]!],false,()=>current);
    state.syncNativeSubDSelection(chain.selection("preview",()=>current));
    expect(state.nativeSubDSelectionRef.current.length).toBeGreaterThan(0);
    expect(pick.finishChain("cancel")).toBe(true);
    expect(state.nativeSubDSelectionRef.current).toEqual([]);
    expect(state.chainRef.current).toBeNull();
    state.chainRef.current=chain;
    current={...cage};
    expect(pick.finishChain("accept")).toBe(true);
    expect(state.nativeSubDSelectionRef.current).toEqual([]);
    expect(pick.handleProfilePick(null,false,false)).toBe(false);
  });
});


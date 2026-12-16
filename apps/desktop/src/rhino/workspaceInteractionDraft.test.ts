import {afterEach,expect,it,vi} from "vitest";
import {createWorkspaceGroupClickSeries,isWorkspaceProfileDraft,retireWorkspaceInteractionDraft} from "./workspaceInteractionDraft";
import {PointerOwner} from "../viewport/pointerOwner";

async function uiPreference(){
  vi.resetModules();
  const win=new EventTarget();
  const storage={value:"rhino",getItem:()=>storage.value,setItem:(_key:string,value:string)=>{storage.value=value;}};
  vi.stubGlobal("window",win);
  vi.stubGlobal("localStorage",storage);
  const controls=await import("./interactionPreference");
  const storageEvent=(key:string|null)=>win.dispatchEvent(Object.assign(new Event("storage"),{key}));
  return {controls,storage,storageEvent};
}
afterEach(()=>vi.unstubAllGlobals());

it("invalidates the physical press synchronously for A → B → A, not for an unchanged value",async()=>{
  const {controls}=await uiPreference();
  const initial=controls.viewportInteractionGeneration();
  const changes:unknown[]=[];
  const stop=controls.subscribeViewportInteractionTransition(change=>{
    expect(controls.viewportInteractionProfile()).toBe(change.after);
    expect(controls.isCurrentViewportGesture(initial)).toBe(false);
    changes.push(change);
  });
  controls.setViewportInteractionProfile("rhino");
  expect(controls.viewportInteractionGeneration()).toBe(initial);
  expect(controls.isCurrentViewportGesture(initial)).toBe(true);
  controls.setViewportInteractionProfile("sketchup");
  const inSketchUp=controls.viewportInteractionGeneration();
  controls.setViewportInteractionProfile("rhino");
  expect(controls.isCurrentViewportGesture(inSketchUp)).toBe(false);
  expect(controls.isCurrentViewportGesture(controls.viewportInteractionGeneration())).toBe(true);
  expect(changes).toEqual([{before:"rhino",after:"sketchup",generation:initial+1},
    {before:"sketchup",after:"rhino",generation:initial+2}]);
  stop();
  controls.setViewportInteractionProfile("sketchup");
  expect(changes).toHaveLength(2);
});

it("uses the same invalidation for another tab's update and a session-only preference",async()=>{
  const {controls,storage,storageEvent}=await uiPreference();
  const seen=vi.fn();
  const detach=controls.subscribeViewportInteractionTransition(seen);
  storage.value="sketchup";
  storageEvent("unrelated");
  expect(seen).not.toHaveBeenCalled();
  storageEvent("tomo3d.viewportInteraction.v1");
  expect(seen.mock.calls[0]?.[0]).toEqual({before:"rhino",after:"sketchup",generation:1});
  storageEvent(null);
  expect(seen).toHaveBeenCalledTimes(1);
  storage.setItem=()=>{throw Error("Session only");};
  expect(controls.setViewportInteractionProfile("rhino")).toBe(false);
  expect(seen.mock.calls[1]?.[0]).toEqual({before:"sketchup",after:"rhino",generation:2});
  detach();
});

it.each(["ComponentInsert","Arc","ArcCenter","Line"])("cancels only the armed %s and material tools without writing",async(commandName)=>{
  const {controls}=await uiPreference();
  const document={session:{},selection:["part-A"],editContext:{kind:"block",id:"window"},history:[] as string[]};
  const snapshot=structuredClone(document);
  const beforeRefs=[document.session,document.selection,document.editContext];
  const drafts={picker:{commandName,sketchPencil:commandName==="Line"} as
    {commandName:string;sketchPencil:boolean}|null,painting:true,sampling:true};
  const events:string[]=[];
  controls.subscribeViewportInteractionTransition(()=>retireWorkspaceInteractionDraft(drafts,{
    picker:()=>{drafts.picker=null;events.push("picker");},painting:()=>{drafts.painting=false;events.push("brush");},
    sampling:()=>{drafts.sampling=false;events.push("sampler");},
  }));
  controls.setViewportInteractionProfile("sketchup");
  controls.setViewportInteractionProfile("rhino");
  expect(events).toEqual(["picker","brush","sampler"]);
  expect(drafts).toEqual({picker:null,painting:false,sampling:false});
  expect(document).toEqual(snapshot);
  expect(document.session).toBe(beforeRefs[0]);
  expect(document.selection).toBe(beforeRefs[1]);
  expect(document.editContext).toBe(beforeRefs[2]);
});

it("leaves ordinary typed Rhino Move/Line armed; callbacks are not reused for unarmed tools",()=>{
  const retire={picker:vi.fn(),painting:vi.fn(),sampling:vi.fn()};
  for(const commandName of ["Move","Line","Copy","Box","Array"]){
    retireWorkspaceInteractionDraft({picker:{commandName,sketchPencil:false},painting:false,sampling:false},retire);
  }
  expect(retire.picker).not.toHaveBeenCalled();
  expect(retire.painting).not.toHaveBeenCalled();
  expect(retire.sampling).not.toHaveBeenCalled();
});

it("requires a fresh pointer and two same-generation ordinary clicks to enter or exit edit",async()=>{
  const {controls}=await uiPreference();
  const owner=new PointerOwner();
  const clicks=createWorkspaceGroupClickSeries();
  controls.subscribeViewportInteractionTransition(()=>{
    owner.cancel("gumball");owner.cancel("canvas");clicks.retire();
  });
  const old=controls.viewportInteractionGeneration();
  clicks.record(old);
  expect(owner.begin("dragging",23)).toBe(true);
  controls.setViewportInteractionProfile("sketchup");
  controls.setViewportInteractionProfile("rhino");
  expect(owner.end("gumball",23)).toBe(false);
  expect(controls.isCurrentViewportGesture(old)).toBe(false);
  const live=controls.viewportInteractionGeneration();
  expect(owner.begin("selecting",24)).toBe(true);
  expect(owner.end("canvas",24)).toBe(true);
  clicks.record(live);
  expect(clicks.consume(live)).toBe(false);
  clicks.record(live);
  expect(clicks.consume(live)).toBe(true);
  expect(clicks.consume(live)).toBe(false);
});

it("an Arc that has not yet loaded cannot arm itself across a controls switch",async()=>{
  const {controls}=await uiPreference();
  const request=controls.viewportInteractionGeneration();
  const mayStart=(commandName:string,sketchPencil=false)=>
    !isWorkspaceProfileDraft({commandName,sketchPencil})||controls.isCurrentViewportGesture(request);
  expect(mayStart("ArcCenter")).toBe(true);
  const finishingLoad=Promise.resolve().then(()=>{
    expect(mayStart("ArcCenter")).toBe(false);
    expect(mayStart("Line",true)).toBe(false);
    expect(mayStart("Move")).toBe(true);
    expect(mayStart("Line")).toBe(true);
  });
  controls.setViewportInteractionProfile("sketchup");
  controls.setViewportInteractionProfile("rhino");
  await finishingLoad;
});

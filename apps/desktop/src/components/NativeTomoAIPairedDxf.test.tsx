import type {ReactElement,ReactNode} from "react";
import {beforeEach,describe,expect,it,vi} from "vitest";
import {NativeTomoAIDxfCase,NativeTomoAIDxfCaseProgress} from "./NativeTomoAIDxfCase";
import {NativeTomoAIPanel,useNativeTomoAI,type AgentAttachment,type AgentRunStatus,type NativeTomoAIHost} from "./NativeTomoAIPanel";

// Preserve the panel's real state and handlers without adding a DOM dependency.
// The same hook-shell approach is used by TomoAIPanel.boxRun.test.tsx.
const hooks=vi.hoisted(()=>{
  let cursor=0;
  let slots:unknown[]=[];
  let effects:Array<()=>void|(()=>void)>=[];
  function slot<T>(create:()=>T):[number,T]{
    const i=cursor++;
    if(!(i in slots))slots[i]=create();
    return [i,slots[i] as T];
  }
  return {
    reset(){cursor=0;slots=[];effects=[];},
    render(){cursor=0;effects=[];},
    useEffect(effect:()=>void|(()=>void)){effects.push(effect);},
    installEffects(){const cleanups=effects.map(effect=>effect());return ()=>cleanups.forEach(cleanup=>cleanup?.());},
    useRef<T>(current:T){return slot(()=>({current}))[1];},
    useState<T>(initial:T|(()=>T)){
      const [i,value]=slot(()=>typeof initial==="function"?(initial as ()=>T)():initial);
      return [value,(next:T|((previous:T)=>T))=>{
        slots[i]=typeof next==="function"?(next as (previous:T)=>T)(slots[i] as T):next;
      }] as const;
    },
  };
});
vi.mock("react",async original=>({
  ...await original<typeof import("react")>(),
  useEffect:hooks.useEffect,useRef:hooks.useRef,useState:hooks.useState,useMemo:(compute:()=>unknown)=>compute(),
}));

type Element=ReactElement<{
  children?:ReactNode; "aria-label"?:string; disabled?:boolean; value?:string; checked?:boolean;
  onClick?:()=>void|Promise<void>; onChange?:(event:{target:{value?:string;checked?:boolean}})=>void;
}>;
function elements(node:unknown):Element[]{
  if(Array.isArray(node))return node.flatMap(elements);
  if(!node||typeof node!=="object"||!("props" in node))return [];
  const element=node as Element;
  if(element.type===NativeTomoAIDxfCase)return elements(NativeTomoAIDxfCase(element.props as unknown as Parameters<typeof NativeTomoAIDxfCase>[0]));
  if(element.type===NativeTomoAIDxfCaseProgress)return elements(NativeTomoAIDxfCaseProgress(element.props as unknown as Parameters<typeof NativeTomoAIDxfCaseProgress>[0]));
  return [element,...elements(element.props.children)];
}
function content(node:unknown):string{
  if(typeof node==="string"||typeof node==="number")return String(node);
  if(Array.isArray(node))return node.map(content).join("");
  return node&&typeof node==="object"&&"props" in node?content((node as Element).props.children):"";
}
const promote=(tree:Element,label:string)=>elements(tree).find(n=>n.type==="button"&&(n.props["aria-label"]===label||content(n.props.children).trim()===label));
function button(tree:Element,label:string){
  const node=promote(tree,label);
  expect(node,`button "${label}"`).toBeDefined();
  return node!;
}
function field(tree:Element,label:string){
  const nodes=elements(tree);
  const element=nodes.find(n=>n.props["aria-label"]===label)
    ?? nodes.filter(n=>n.type==="label"&&content(n.props.children).trim().startsWith(label))
      .flatMap(elements).find(n=>n.type==="input"||n.type==="select");
  expect(element,`control "${label}"`).toBeDefined();
  return element!;
}
function change(tree:Element,label:string,value:string|boolean){
  const target=field(tree,label);
  expect(target.props.disabled).not.toBe(true);
  target.props.onChange!({target:typeof value==="boolean"?{checked:value}:{value}});
}
async function click(tree:Element,label:string){
  const target=button(tree,label);
  expect(target.props.disabled).not.toBe(true);
  await target.props.onClick!();
  await Promise.resolve();
}
const startLabel="Start paired DXF case";
const architectureLabel="Architecture DXF";
const structureLabel="Structure DXF";
const unitsLabel="Shared DXF units";
const textGrantLabel="Send prompt to configured model";
const pairedGrantLabel="Allow derived case status";
const fallbackLabel="Allow isolated local fallback";
const prompt="Review the paired architectural and structural floor drawings.";
// Equal filenames deliberately check role routing by handle, not display name.
const architecture:AgentAttachment={id:"dxf-architecture",name:"floor-plan.dxf",kind:"dxf",state:"recognized",sourceUnits:"Millimeters"};
const structure:AgentAttachment={id:"dxf-structure",name:"floor-plan.dxf",kind:"dxf",state:"recognized",sourceUnits:"Millimeters"};
const runId="isolated-pair-1";
const status=(state:AgentRunStatus["state"],patch:Partial<AgentRunStatus>={}):AgentRunStatus=>({id:runId,state,message:`Run ${state}`,...patch});

function harness(attachments:AgentAttachment[]=[architecture,structure]){
  const start=vi.fn<NativeTomoAIHost["start"]>().mockResolvedValue(status("running"));
  const startDxfCase=vi.fn<NonNullable<NativeTomoAIHost["startDxfCase"]>>().mockResolvedValue(status("running"));
  const pickAttachments=vi.fn(async()=>attachments);
  const poll=vi.fn<NativeTomoAIHost["poll"]>().mockResolvedValue(status("preview",{previewAvailable:true}));
  const cancel=vi.fn<NativeTomoAIHost["cancel"]>().mockResolvedValue(status("cancelled"));
  const preview=vi.fn<NonNullable<NativeTomoAIHost["preview"]>>();
  const apply=vi.fn<NonNullable<NativeTomoAIHost["apply"]>>().mockResolvedValue(status("completed",{nativeRevision:8}));
  const acknowledgeReview=vi.fn<NonNullable<NativeTomoAIHost["acknowledgeReview"]>>().mockResolvedValue(true);
  const host:NativeTomoAIHost={start,startDxfCase,pickAttachments,poll,cancel,preview,apply,acknowledgeReview};
  const project={};
  function render(withHost:NativeTomoAIHost|undefined=host){
    hooks.render();
    const conversation=useNativeTomoAI(project,withHost,0);
    return {conversation,tree:NativeTomoAIPanel({conversation,language:"en"})};
  }
  const tree=()=>render().tree;
  return {host,start,startDxfCase,poll,cancel,preview,apply,acknowledgeReview,tree,render};
}
type Harness=ReturnType<typeof harness>;
async function attachPair(h:Harness){
  await click(h.tree(),"Attach file");
  change(h.tree(),"Modeling prompt",prompt);
}
function preparePair(h:Harness){
  change(h.tree(),architectureLabel,architecture.id);
  change(h.tree(),structureLabel,structure.id);
  change(h.tree(),textGrantLabel,true);
  change(h.tree(),pairedGrantLabel,true);
}

beforeEach(()=>hooks.reset());
describe("paired DXF in the native TOMOAI panel",()=>{
  it.each(["","mm","cm","m"] as const)("forwards the explicitly chosen roles, grants, and shared unit option %j",async sharedUnits=>{
    const h=harness();
    await attachPair(h);
    expect(field(h.tree(),unitsLabel).props.value).toBe("");
    expect(field(h.tree(),fallbackLabel).props.checked).toBe(false);
    expect(button(h.tree(),startLabel).props.disabled).toBe(true);
    change(h.tree(),architectureLabel,architecture.id);
    change(h.tree(),textGrantLabel,true);
    change(h.tree(),pairedGrantLabel,true);
    expect(button(h.tree(),startLabel).props.disabled).toBe(true);
    const structural=field(h.tree(),structureLabel);
    const duplicate=elements(structural).find(n=>n.type==="option"&&n.props.value===architecture.id);
    expect(duplicate?.props.disabled).toBe(true);
    change(h.tree(),structureLabel,architecture.id);
    expect(button(h.tree(),startLabel).props.disabled).toBe(true);
    change(h.tree(),structureLabel,structure.id);
    change(h.tree(),pairedGrantLabel,false);
    expect(button(h.tree(),startLabel).props.disabled).toBe(true);
    change(h.tree(),pairedGrantLabel,true);
    change(h.tree(),textGrantLabel,false);
    expect(button(h.tree(),startLabel).props.disabled).toBe(true);
    change(h.tree(),textGrantLabel,true);
    if(sharedUnits)change(h.tree(),unitsLabel,sharedUnits);
    await click(h.tree(),startLabel);
    expect(h.start).not.toHaveBeenCalled();
    expect(h.startDxfCase).toHaveBeenCalledOnce();
    const [request]=h.startDxfCase.mock.calls[0];
    expect(request.prompt).toBe(prompt);
    expect(request.attachments.map(a=>a.id)).toEqual([architecture.id,structure.id]);
    expect(request.case).toStrictEqual({architectureId:architecture.id,structureId:structure.id,...(sharedUnits?{sharedUnits}:{}),allowLocalFallback:false});
    expect(request.settings.grants).toMatchObject({text:true,derivedText:true,images:false,publicResearch:false});
  });

  it("opts into isolated local fallback explicitly and cancels the same run with Stop",async()=>{
    const h=harness();
    await attachPair(h);
    preparePair(h);
    change(h.tree(),fallbackLabel,true);
    await click(h.tree(),startLabel);
    expect(h.startDxfCase.mock.calls[0][0].case.allowLocalFallback).toBe(true);
    await click(h.tree(),"Stop");
    expect(h.cancel.mock.calls).toEqual([[runId]]);
    expect(h.preview).not.toHaveBeenCalled();
    expect(h.apply).not.toHaveBeenCalled();
    expect(h.start).not.toHaveBeenCalled();
    expect(button(h.tree(),"Stop").props.disabled).toBe(true);
  });

  it("lets Stop preempt a pending status read and ignores the late preview",async()=>{
    const h=harness();
    await attachPair(h);preparePair(h);await click(h.tree(),startLabel);
    let finish!:(v:AgentRunStatus)=>void;
    h.poll.mockReturnValue(new Promise(resolve=>{finish=resolve;}));
    vi.useFakeTimers();h.render();
    const cleanup=hooks.installEffects();
    try{
      await vi.advanceTimersByTimeAsync(2000);
      expect(h.poll).toHaveBeenCalledTimes(1);
      expect(button(h.tree(),"Stop").props.disabled).toBe(false);
      await click(h.tree(),"Stop");
      finish(status("preview",{previewAvailable:true}));
      await vi.advanceTimersByTimeAsync(0);
      const {state}=h.render().conversation;
      expect(state.status?.state).toBe("cancelled");
      expect(state.dxfCase.dismissed).toBe(true);
    }finally{cleanup();vi.useRealTimers();}
  });

  it("uses the existing native Preview, painter receipt, and a single Apply on the paired run",async()=>{
    const h=harness();
    h.poll.mockResolvedValue(status("preview",{previewAvailable:true,dxfCaseProgress:{state:"preview",completedStages:2}}));
    const viewportPreview={lease:{documentId:"project",revision:7},bodies:[],curves:[],points:[]};
    h.preview.mockResolvedValue(status("preview",{
      previewAvailable:true,applyAvailable:false,viewportPreview,
      appendReview:{id:"review-of-pair",rows:[],roots:{rootObjectIds:["wall"],rootInstanceIds:[]}},
    }));
    await attachPair(h);
    preparePair(h);
    await click(h.tree(),startLabel);
    vi.useFakeTimers();
    h.render();
    const cleanup=hooks.installEffects();
    try {
      await vi.advanceTimersByTimeAsync(1000);
      expect(h.poll.mock.calls).toEqual([[runId]]);
    } finally {
      cleanup();vi.useRealTimers();
    }
    expect(button(h.tree(),"Apply").props.disabled).toBe(true);
    expect(elements(h.tree()).some(n=>n.type==="small"&&content(n.props.children).includes("ready for review · Completed stages: 2"))).toBe(true);
    await click(h.tree(),"Preview");
    expect(h.preview.mock.calls).toEqual([[runId]]);
    expect(button(h.tree(),"Apply").props.disabled).toBe(true);
    expect(h.apply).not.toHaveBeenCalled();
    const viewport=h.render().conversation.viewportGhost;
    expect(viewport?.lease).toEqual(viewportPreview.lease);
    viewport!.rendered();
    await Promise.resolve();
    expect(h.acknowledgeReview.mock.calls).toEqual([[runId,"review-of-pair"]]);
    const apply=button(h.tree(),"Apply");
    expect(apply.props.disabled).toBe(false);
    apply.props.onClick!();
    apply.props.onClick!();
    await Promise.resolve();
    expect(h.apply.mock.calls).toEqual([[runId]]);
    expect(h.render().conversation.state.status?.nativeRevision).toBe(8);
  });

  it("keeps one recognized DXF on the original Send path",async()=>{
    const h=harness([architecture]);
    await click(h.tree(),"Attach file");
    change(h.tree(),"Modeling prompt",prompt);
    change(h.tree(),textGrantLabel,true);
    change(h.tree(),"Send derived drawing text and coordinates (not raw drawing)",true);
    expect(promote(h.tree(),startLabel)).toBeUndefined();
    await click(h.tree(),"Send");
    expect(h.start.mock.calls).toEqual([[expect.objectContaining({attachments:[architecture]})]]);
    expect(h.startDxfCase).not.toHaveBeenCalled();
  });

  it("does not offer paired start to a host without the paired capability",async()=>{
    const h=harness();
    h.host.startDxfCase=undefined;
    await click(h.tree(),"Attach file");
    expect(promote(h.tree(),startLabel)).toBeUndefined();
    expect(button(h.tree(),"Send").props.disabled).toBe(true);
    expect(h.startDxfCase).not.toHaveBeenCalled();
  });
});

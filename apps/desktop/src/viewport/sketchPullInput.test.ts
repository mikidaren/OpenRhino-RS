import {dispatchCommandLineWithFocus} from "../components/CommandBar";
import { Ray, Vector3 } from "three";
import { expect, it, vi } from "vitest";
import type {ExactPushPullOptionsV2} from "../app/exactPushPullOptionsV2";
import {parseModelLength} from "../core/measurement";
import { makeBox } from "../core/geometry/meshBuilders";
import { extractCoplanarFaceRegion } from "../rhino/arch";
import { installSketchPull, pullProjection, sameSketchPullView } from "./sketchPullInput";

import { PointerOwner } from "./pointerOwner";

const mesh = makeBox(8,7,6,{x:0,y:0,z:0});
const face = Array.from({length:12},(_,i)=>extractCoplanarFaceRegion(mesh,i)!).find(f=>f.normal[2]===1)!;

it("measures signed distance through the picked point instead of the centroid", () => {
  const eye = new Vector3(9,-8,13), hit = new Vector3(2,-1,3);
  const ray = (distance: number) => new Ray(eye, hit.clone().add(new Vector3(0,0,distance)).sub(eye).normalize());
  const project = pullProjection(face, ray(0))!;
  for (const d of [0, -.001, .225, -2.1]) expect(project(ray(d))).toBeCloseTo(d,10);
  expect(project(new Ray(eye, new Vector3(0,0,-1)))).toBeNull();
  expect(project(new Ray(eye, ray(1).direction.negate()))).toBeNull();
});

it("does not invent a drag depth for an end-on face", () => {
  expect(pullProjection(face, new Ray(new Vector3(2,-1,10), new Vector3(0,0,-1)))).toBeUndefined();
});


it("keeps a sketch pull alive for idle pose roundoff but not real navigation", () => {
  const frame = (camera = "camera-1", x = 61, q = 0.32, width = 860, zoom = 1) =>
    [camera, 52,146,width,579, x,-61,48, 0.5,0.2,q,0.77, zoom,...Array(15).fill(0)].join(",");
  const original = frame();
  expect(sameSketchPullView(original, frame("camera-1",61 + 6e-13,0.32 + 5e-15))).toBe(true);
  expect(sameSketchPullView(original, frame("camera-1",61 + 1e-4))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-1",61,0.32 + 1e-6))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-2"))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-1",61,0.32,861))).toBe(false);
  expect(sameSketchPullView(original, frame("camera-1",61,0.32,860,1.001))).toBe(false);
});

it("allows a verified end-on hit to take typed P distances without ever inferring mouse depth",()=>{
  const down=new Ray(new Vector3(2,-1,10),new Vector3(0,0,-1));
  const typed=pullProjection(face,down,true);
  expect(typed).toBeDefined();
  expect(typed!(new Ray(down.origin,new Vector3(1,1,-1).normalize()))).toBeNull();
  expect(pullProjection(face,new Ray(down.origin,new Vector3(0,0,1)),true)).toBeUndefined();
  expect(pullProjection({...face,normal:[0,0,0]},down,true)).toBeUndefined();
});

function v2Gesture(endOn=false,rhino=false,preselected=false,ordinaryPull=false) {
  class Surface extends EventTarget {
    setPointerCapture() {}
    hasPointerCapture(){return false;}
  }
  const canvas=new Surface(),windowTarget=new EventTarget(),frames=new Map<number,FrameRequestCallback>();
  let counter=0,frame:object|undefined={},render:()=>void=()=>{},blocked=false,activePane="top";
  const facePick={bodyId:"exact-A",kind:"face" as const,id:"f-4",documentId:"d1",revision:3};
  const cache={bodyId:facePick.bodyId,placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},
    y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[],normals:[],indices:[],edges:[],triangleFaceIds:[],edgeSegmentIds:[]};
  const markRendered=vi.fn((_receipt:unknown)=>true),confirm=vi.fn(async (_receipt:unknown)=>true),cancel=vi.fn();
  const preview=vi.fn(async (distance:number|null)=>distance===null?undefined:{cache,distance});
  const lease={closed:false,preview,markRendered,confirm,cancel};
  const claim=vi.fn((_pick:unknown,_current:()=>boolean,_options?:ExactPushPullOptionsV2)=>lease);
  const ordinary=vi.fn(()=>({face,source:mesh}));
  const beginOrdinary=ordinaryPull?vi.fn(()=>toolLease):vi.fn(()=>undefined),beginLegacyExact=vi.fn(()=>false);
  const ordinarySelect=ordinaryPull?vi.fn(()=>true):vi.fn(()=>false);
  const paint=vi.fn((_source:unknown,_mesh:unknown,done:()=>void,_point?:unknown)=>{render=done;});
  const clear=vi.fn(), hint=vi.fn(),hover=vi.fn();
  const shellPreview=vi.fn((distance:number|null)=>distance===null?undefined:{kind:"shell" as const,mesh,distance:distance??1});
  const confirmTool=vi.fn(()=>true);
  const toolLease=ordinaryPull?{phase:"ready" as const,select:()=>true,preview:shellPreview,confirm:confirmTool,cancel:()=>{}}:undefined;
  const setFront=vi.fn(()=>blocked?{kind:"claimed" as const}:
    {kind:"face" as const,pick:facePick,point:new Vector3(),normal:new Vector3(0,0,1)});
  vi.stubGlobal("window",windowTarget);
  const commandInput=new EventTarget(),doc={activeElement:canvas as EventTarget,querySelector:()=>null};
  const focus=(next:EventTarget)=>{
    const previous=doc.activeElement;
    if(previous===next)return;
    doc.activeElement=next;previous.dispatchEvent(new Event("blur"));next.dispatchEvent(new Event("focus"));
  };
  vi.stubGlobal("document",doc);
  vi.stubGlobal("requestAnimationFrame",(f:FrameRequestCallback)=>{frames.set(++counter,f);return counter;});
  vi.stubGlobal("cancelAnimationFrame",(id:number)=>frames.delete(id));
  const app=installSketchPull(canvas as never,{owner:new PointerOwner(),host:()=>({
    begin:beginOrdinary,select:ordinarySelect,clear:()=>{},beginExact:beginLegacyExact,beginV2:value=>value,exactV2Target:claim,
    registryScope:()=>rhino?"exclusive":undefined,
  }),profile:()=>rhino?"rhino":"sketchup",key:()=>activePane+"-camera",ray:({clientX})=>{
    const eye=endOn?new Vector3(0,0,10):new Vector3(activePane==="right"?12:5,-7,10),hit=new Vector3(0,0,(clientX-20)/20);
    return new Ray(eye,hit.sub(eye).normalize());
  },pick:ordinary,frameV2:ordinaryPull?undefined:()=>frame,pickV2:ordinaryPull?undefined:setFront,selectedV2:()=>preselected?{kind:"face",pick:facePick,point:new Vector3(),normal:new Vector3(0,0,1)}:undefined  ,paint,paintV2:(_,done)=>{render=done;},
  clear,hint,hoverV2:hover,parseDistance:text=>parseModelLength(text,"m")});
  function event(type:string,attrs:Record<string,unknown>){
    const e=Object.assign(new Event(type,{cancelable:true}),attrs);canvas.dispatchEvent(e);return e.defaultPrevented;
  }
  const key=(key:string)=>event("keydown",{key});
  const pointer=(type:string,x:number)=>event(type,{pointerId:1,pointerType:"mouse",button:0,clientX:x,clientY:20});
  const click=(x:number)=>{pointer("pointerdown",x);pointer("pointerup",x);};
  async function tick(){
    const active=[...frames.values()];frames.clear();
    for(const f of active)f(0);
    await Promise.resolve();
  }
  return {focusInput:()=>focus(commandInput),focusCanvas:()=>focus(canvas),canvasFocused:()=>doc.activeElement===canvas,lease,claim,hover,ordinary,beginOrdinary,beginLegacyExact,ordinarySelect,markRendered,confirm,cancel,preview,shellPreview,paint,clear,hint,confirmTool,click,key,pointer,tick,start:app.start,
    pane(next:string){activePane=next;},paintDone:()=>render(),newDoc:()=>{frame={};},block:()=>{blocked=true;},
    dispose(){app.dispose();vi.unstubAllGlobals();}};
}

it("P owns a v2 face receipt, awaits its real renderer acknowledgment, and confirms one exact edit",async()=>{
  const t=v2Gesture();
  try {
    t.key("p");t.click(20);
    expect(t.claim).toHaveBeenCalledTimes(1);
    expect(t.claim.mock.calls[0][0]).toMatchObject({bodyId:"exact-A",id:"f-4",revision:3});
    expect(t.ordinary).not.toHaveBeenCalled();
    t.pointer("pointermove",40);await t.tick();
    expect(t.preview.mock.calls[0][0]).toBeCloseTo(1,10);
    t.key("Enter");expect(t.confirm).not.toHaveBeenCalled();
    t.paintDone();t.click(40);t.key("Enter");
    expect(t.confirm).toHaveBeenCalledTimes(1);
    expect(t.confirm.mock.calls[0][0]).toBe(t.markRendered.mock.calls[0][0]);
    await Promise.resolve();
    expect(t.cancel).not.toHaveBeenCalled();
  }finally{t.dispose();}
});

it("P never commits a held-button drag or falls through a new document before the release",async()=>{
  const t=v2Gesture();
  try {
    t.key("p");t.pointer("pointerdown",20);t.newDoc();t.pointer("pointerup",20);
    expect(t.claim).not.toHaveBeenCalled();expect(t.ordinary).not.toHaveBeenCalled();
    t.click(20);t.pointer("pointermove",40);await t.tick();t.paintDone();
    t.pointer("pointerdown",40);t.pointer("pointermove",52);t.pointer("pointerup",40);
    expect(t.confirm).not.toHaveBeenCalled();expect(t.ordinarySelect).not.toHaveBeenCalled();
    t.key("Escape");expect(t.cancel).toHaveBeenCalledTimes(1);
  }finally{t.dispose();}
});


it("P consumes an exact foreground that does not authorize an edit instead of probing triangles behind it",()=>{
  const t=v2Gesture();
  try {
    t.block();t.key("p");t.click(20);t.pointer("pointermove",40);t.key("Enter");
    expect(t.claim).not.toHaveBeenCalled();
    expect(t.ordinary).not.toHaveBeenCalled();
    expect(t.ordinarySelect).not.toHaveBeenCalled();
    expect(t.preview).not.toHaveBeenCalled();
    expect(t.confirm).not.toHaveBeenCalled();
  }finally{t.dispose();}
});

it("end-on exact face accepts one typed millimetre confirmation, waiting for its native preview to be painted",async()=>{
  const t=v2Gesture(true);
  try{
    t.key("p");t.click(20);expect(t.claim).toHaveBeenCalledOnce();
    for(const k of ["6","0","0","m","m","Enter"])t.key(k);
    expect(t.confirm).not.toHaveBeenCalled();
    await t.tick();
    expect(t.preview.mock.calls[t.preview.mock.calls.length-1]?.[0]).toBe(.6);
    expect(t.confirm).not.toHaveBeenCalled();
    t.paintDone();
    expect(t.confirm).toHaveBeenCalledOnce();
    expect(t.confirm.mock.calls[0][0]).toBe(t.markRendered.mock.calls[0][0]);
    t.key("Enter");expect(t.confirm).toHaveBeenCalledOnce();
  }finally{t.dispose();}
});
it("a pending typed confirmation becomes invalid when the user corrects the distance before painter ack",async()=>{
  const t=v2Gesture(true);
  try{
    t.key("p");t.click(20);
    for(const k of ["2","m","Enter"])t.key(k);
    await t.tick();
    t.key("Backspace");t.key("5");t.paintDone();
    expect(t.confirm).not.toHaveBeenCalled();
    t.key("Enter");await t.tick();t.paintDone();
    expect(t.confirm).toHaveBeenCalledWith(expect.objectContaining({distance:25}));
  }finally{t.dispose();}
});

it("a live exact face in 4View survives a switch to another valid pane and uses its current physical ray",async()=>{
  const t=v2Gesture();
  try {
    t.key("p");t.click(20);expect(t.claim).toHaveBeenCalledOnce();
    t.pointer("pointermove",40);await t.tick();t.paintDone();
    expect(t.preview.mock.calls[0][0]).toBeCloseTo(1,10);
    t.pane("right");t.pointer("pointermove",60);await t.tick();t.paintDone();
    expect(t.cancel).not.toHaveBeenCalled();
    expect(t.preview.mock.calls[t.preview.mock.calls.length-1]?.[0]).toBeCloseTo(2,10);
    t.key("Enter");expect(t.confirm).toHaveBeenCalledOnce();
    expect(t.confirm.mock.calls[0][0]).toMatchObject({distance:expect.closeTo(2,10)});
  }finally{t.dispose();}
});

it("Rhino physical P is consumed by the focused native picker, never legacy or ordinary editing",async()=>{
  const t=v2Gesture(true,true);
  try{
    expect(t.key("p")).toBe(true);
    expect(t.beginOrdinary).not.toHaveBeenCalled();expect(t.beginLegacyExact).not.toHaveBeenCalled();
    t.click(20);expect(t.claim).toHaveBeenCalledOnce();expect(t.ordinary).not.toHaveBeenCalled();
    for(const k of ["-","6","0","0","m","m","Enter"])t.key(k);
    await t.tick();t.paintDone();
    expect(t.confirm).toHaveBeenCalledWith(expect.objectContaining({distance:-.6}));
  }finally{t.dispose();}
});
it("the same bare/explicit command start port uses a visible preselected native face and one painted commit",async()=>{
  const t=v2Gesture(true,true,true);
  try{
    expect(t.start("centerPull",{distance:.6,mode:"extend"})).toBe(true);
    expect(t.claim).toHaveBeenCalledOnce();
    expect(t.claim.mock.calls[0][0]).toMatchObject({bodyId:"exact-A",id:"f-4"});
    expect(t.claim.mock.calls[0][2]).toEqual({distance:.6,mode:"extend"});
    expect(t.confirm).not.toHaveBeenCalled();
    await t.tick();expect(t.preview.mock.calls[t.preview.mock.calls.length-1]?.[0]).toBe(.6);
    expect(t.confirm).not.toHaveBeenCalled();
    t.paintDone();expect(t.confirm).toHaveBeenCalledOnce();
    expect(t.beginLegacyExact).not.toHaveBeenCalled();expect(t.ordinary).not.toHaveBeenCalled();
  }finally{t.dispose();}
});

it("SketchUp P in an isometric pane previews with the pane point and confirms the ordinary face edit",async()=>{
  const t=v2Gesture(false,false,false,true);
  try {
    t.pane("isometric");
    expect(t.key("p")).toBe(true);
    expect(t.beginOrdinary).toHaveBeenCalledTimes(1);
    t.click(20);
    expect(t.ordinary).toHaveBeenCalledTimes(1);
    expect(t.ordinarySelect).toHaveBeenCalledTimes(1);
    expect(t.clear).not.toHaveBeenCalled();
    t.pointer("pointermove",40);
    await t.tick();
    expect(t.shellPreview.mock.calls[0]?.[0]).toBeCloseTo(0.7,10);
    expect(t.paint).toHaveBeenCalledTimes(1);
    expect(t.paint.mock.calls[0]?.[3]).toMatchObject({clientX:40,clientY:20});
    t.paintDone();
    t.key("Enter");
    expect(t.confirmTool).toHaveBeenCalledTimes(1);
  }finally{t.dispose();}
});

it("bare tool letters exit Push/Pull, while numeric distances with unit suffixes keep typing",async()=>{
  const t=v2Gesture(false,false,false,true);
  try {
    for(const sequence of [["5","0","0","m"],["1","0","f","t"],["2","0","c","m"],["1","e","2"]]){
      t.clear.mockClear();
      t.key("p");t.click(20);
      expect(t.clear).not.toHaveBeenCalled();
      const before=t.shellPreview.mock.calls.length;
      for(const k of sequence)t.key(k);
      await t.tick();
      expect(t.shellPreview.mock.calls.length).toBeGreaterThan(before);
      expect(t.shellPreview.mock.calls[t.shellPreview.mock.calls.length-1]?.[0]).toBeDefined();
      expect(t.paint).toHaveBeenCalled();
      t.key("Escape");
    }
    expect(t.confirmTool).not.toHaveBeenCalled();
    for(const letter of ["a","t","e","g"]){
      t.clear.mockClear();
      expect(t.key("p")).toBe(true);
      t.click(20);
      expect(t.key(letter)).toBe(false);
      expect(t.clear).toHaveBeenCalled();
      expect(t.key("p")).toBe(true);
      t.key("Escape");
    }
    expect(t.confirmTool).not.toHaveBeenCalled();
  }finally{t.dispose();}
});


it("CommandBar gives the bare PushPull picker the final focus ownership, never immediately blurring it",async()=>{
  const t=v2Gesture(true,true);
  try {
    t.focusInput();
    dispatchCommandLineWithFocus("PushPull",t.focusInput,raw=>{
      expect(raw).toBe("PushPull");t.focusCanvas();expect(t.start("centerPull")).toBe(true);
    });
    expect(t.canvasFocused()).toBe(true);
    t.click(20);expect(t.claim).toHaveBeenCalledOnce();expect(t.beginLegacyExact).not.toHaveBeenCalled();
    for(const k of ["-","6","0","0","m","m","Enter"])t.key(k);
    await t.tick();t.paintDone();
    expect(t.confirm).toHaveBeenCalledWith(expect.objectContaining({distance:-.6}));
  }finally{t.dispose();}
});

it("repeats the last confirmed exact V2 Push/Pull distance on double-click",async()=>{
  const t=v2Gesture();
  try {
    t.key("p");t.click(20);
    for(const k of ["1",".","5","m","Enter"])t.key(k);
    await t.tick();t.paintDone();
    expect(t.confirm).toHaveBeenCalledTimes(1);
    expect(t.confirm.mock.calls[0][0]).toMatchObject({distance:1.5});

    // Double-click a face immediately repeats 1.5m after preview renders.
    await Promise.resolve();
    t.key("p");
    t.click(20);
    t.click(20);
    await t.tick();
    expect(t.preview.mock.calls[t.preview.mock.calls.length-1]?.[0]).toBeCloseTo(1.5,10);
    t.paintDone();
    expect(t.confirm).toHaveBeenCalledTimes(2);
    expect(t.confirm.mock.calls[1][0]).toMatchObject({distance:1.5});
  }finally{t.dispose();}
});

it("repeats the last confirmed ordinary Push/Pull distance on double-click, and ignores double-click with no prior distance",()=>{
  class Surface extends EventTarget {
    setPointerCapture() {}
    hasPointerCapture(){return false;}
  }
  const canvas=new Surface(),windowTarget=new EventTarget(),frames=new Map<number,FrameRequestCallback>();
  let counter=0,render:()=>void=()=>{};
  const confirm=vi.fn((_sample:unknown)=>true),cancel=vi.fn();
  const preview=vi.fn((distance:number|null)=>distance===null||distance===0?undefined:{kind:"shell" as const,mesh,distance});
  const tool={phase:"picked" as const,select:vi.fn(()=>true),preview,confirm,cancel};
  vi.stubGlobal("window",windowTarget);
  const doc={activeElement:canvas as EventTarget,querySelector:()=>null};
  vi.stubGlobal("document",doc);
  vi.stubGlobal("requestAnimationFrame",(f:FrameRequestCallback)=>{frames.set(++counter,f);return counter;});
  vi.stubGlobal("cancelAnimationFrame",(id:number)=>frames.delete(id));
  const app=installSketchPull(canvas as never,{
    owner:new PointerOwner(),
    host:()=>({begin:()=>tool as never,select:()=>true,clear:()=>{}}),
    profile:()=>"sketchup",
    key:()=>"perspective-camera",
    ray:({clientX})=>{
      const eye=new Vector3(5,-7,10),hit=new Vector3(0,0,(clientX-20)/20);
      return new Ray(eye,hit.sub(eye).normalize());
    },
    pick:()=>({face,source:mesh}),
    paint:(_s,_m,done)=>{render=done;},
    clear:()=>{},hint:()=>{},
    parseDistance:text=>parseModelLength(text,"m"),
  });
  const event=(type:string,attrs:Record<string,unknown>)=>{
    const e=Object.assign(new Event(type,{cancelable:true}),attrs);canvas.dispatchEvent(e);
  };
  const key=(k:string)=>event("keydown",{key:k});
  const click=(x:number)=>{
    event("pointerdown",{pointerId:1,pointerType:"mouse",button:0,clientX:x,clientY:20});
    event("pointerup",{pointerId:1,pointerType:"mouse",button:0,clientX:x,clientY:20});
  };
  const tick=()=>{
    const active=[...frames.values()];frames.clear();
    for(const f of active)f(0);
  };
  try {
    // No prior distance: double-click does not commit.
    key("p");click(20);click(20);tick();
    expect(confirm).not.toHaveBeenCalled();

    // Confirm 2m via typed entry.
    for(const k of ["2","m"])key(k);
    tick();render();key("Enter");
    expect(confirm).toHaveBeenCalledTimes(1);
    expect(confirm.mock.calls[0][0]).toMatchObject({distance:2});

    // Next face double-click repeats 2m automatically.
    key("p");click(20);click(20);
    expect(preview.mock.calls[preview.mock.calls.length-1]?.[0]).toBeCloseTo(2,10);
    render();
    expect(confirm).toHaveBeenCalledTimes(2);
    expect(confirm.mock.calls[1][0]).toMatchObject({distance:2});
  }finally{app.dispose();vi.unstubAllGlobals();}
});


it("direct native hover highlights only the current face without selecting or opening a preview; first click advances",async()=>{
  const t=v2Gesture(false,true);
  try{
    expect(t.start("centerPull")).toBe(true);
    t.pointer("pointermove",20);
    expect(t.hover).toHaveBeenCalledWith(expect.objectContaining({pick:expect.objectContaining({id:"f-4"})}));
    t.pointer("pointermove",21);expect(t.hover).toHaveBeenCalledTimes(1);
    expect(t.claim).not.toHaveBeenCalled();expect(t.preview).not.toHaveBeenCalled();
    t.click(20);expect(t.claim).toHaveBeenCalledOnce();expect(t.hover).toHaveBeenLastCalledWith(undefined);
    t.pointer("pointermove",10);await t.tick();t.paintDone();
    expect(t.preview).toHaveBeenLastCalledWith(expect.closeTo(-.5,10));
    for(const k of ["1","m","Enter"])t.key(k);
    await t.tick();t.paintDone();
    expect(t.confirm).toHaveBeenCalledWith(expect.objectContaining({distance:-1}));
  }finally{t.dispose();}
});

it("a denied exact hover clears the face cue and never selects an ordinary object",()=>{
  const t=v2Gesture(false,true);
  try{
    t.start();t.pointer("pointermove",20);t.block();t.pointer("pointermove",21);
    expect(t.hover).toHaveBeenLastCalledWith(undefined);
    t.click(21);expect(t.claim).not.toHaveBeenCalled();expect(t.ordinary).not.toHaveBeenCalled();
  }finally{t.dispose();}
});

it("clears a hovered face when the actual committed document frame changes before another move",async()=>{
  const t=v2Gesture(false,true);
  try{
    t.start();t.pointer("pointermove",20);
    expect(t.hover).toHaveBeenCalledTimes(1);
    t.newDoc();await t.tick();
    expect(t.hover).toHaveBeenLastCalledWith(undefined);
    expect(t.claim).not.toHaveBeenCalled();
  }finally{t.dispose();}
});

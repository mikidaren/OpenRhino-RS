import { Ray, Vector3 } from "three";
import { expect, it, vi } from "vitest";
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

function v2Gesture() {
  class Surface extends EventTarget {
    setPointerCapture() {}
    hasPointerCapture(){return false;}
  }
  const canvas=new Surface(),windowTarget=new EventTarget(),frames=new Map<number,FrameRequestCallback>();
  let counter=0,frame:object|undefined={},render:()=>void=()=>{},blocked=false;
  const facePick={bodyId:"exact-A",kind:"face" as const,id:"f-4",documentId:"d1",revision:3};
  const cache={bodyId:facePick.bodyId,placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},
    y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}},positions:[],normals:[],indices:[],edges:[],triangleFaceIds:[],edgeSegmentIds:[]};
  const markRendered=vi.fn((_receipt:unknown)=>true),confirm=vi.fn(async (_receipt:unknown)=>true),cancel=vi.fn();
  const preview=vi.fn(async (distance:number|null)=>distance===null?undefined:{cache,distance});
  const lease={closed:false,preview,markRendered,confirm,cancel};
  const claim=vi.fn((_pick:unknown,_current:()=>boolean)=>lease);
  const ordinary=vi.fn(()=>({face,source:mesh}));
  const ordinarySelect=vi.fn(()=>false);
  const setFront=vi.fn(()=>blocked?{kind:"claimed" as const}:
    {kind:"face" as const,pick:facePick,point:new Vector3(),normal:new Vector3(0,0,1)});
  vi.stubGlobal("window",windowTarget);
  vi.stubGlobal("document",{activeElement:canvas,querySelector:()=>null});
  vi.stubGlobal("requestAnimationFrame",(f:FrameRequestCallback)=>{frames.set(++counter,f);return counter;});
  vi.stubGlobal("cancelAnimationFrame",(id:number)=>frames.delete(id));
  const app=installSketchPull(canvas as never,{owner:new PointerOwner(),host:()=>({
    begin:()=>undefined,select:ordinarySelect,clear:()=>{},beginV2:value=>value,exactV2Target:claim,
  }),key:()=>"same-camera",ray:({clientX})=>{
    const eye=new Vector3(5,-7,10),hit=new Vector3(0,0,(clientX-20)/20);
    return new Ray(eye,hit.sub(eye).normalize());
  },pick:ordinary,frameV2:()=>frame,pickV2:setFront,paint:()=>{},paintV2:(_,done)=>{render=done;},
  clear:()=>{},hint:()=>{},parseDistance:Number});
  function event(type:string,attrs:Record<string,unknown>){
    canvas.dispatchEvent(Object.assign(new Event(type,{cancelable:true}),attrs));
  }
  const key=(key:string)=>event("keydown",{key});
  const pointer=(type:string,x:number)=>event(type,{pointerId:1,pointerType:"mouse",button:0,clientX:x,clientY:20});
  const click=(x:number)=>{pointer("pointerdown",x);pointer("pointerup",x);};
  async function tick(){
    const active=[...frames.values()];frames.clear();
    for(const f of active)f(0);
    await Promise.resolve();
  }
  return {lease,claim,ordinary,ordinarySelect,markRendered,confirm,cancel,preview,click,key,pointer,tick,
    paintDone:()=>render(),newDoc:()=>{frame={};},block:()=>{blocked=true;},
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

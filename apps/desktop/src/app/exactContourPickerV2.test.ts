import {describe,expect,it,vi} from "vitest";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactProfileFrameV2} from "./exactProfileV2";
import {createExactContourPickerV2} from "./exactContourPickerV2";

const top:ExactProfileFrameV2={origin:[10,20,30],xAxis:[0,1,0],yAxis:[0,0,1],normal:[1,0,0]};
const bodyId="profile-draft";
type UV=readonly [number,number];
type Receipt={kind:"published";revision:number}|{kind:"rejected";code:string};
const initial:ExactAuthoringLeaseV2={documentId:"only-exact",revision:4};

function fixture(send?:()=>Promise<Receipt>){
  let lease:ExactAuthoringLeaseV2=initial;
  let frame=top;
  let watch:(()=>void)|undefined;
  const observeAuthority=vi.fn((callback:()=>void)=>{watch=callback;return ()=>{watch=undefined;};});
  const showDraft=vi.fn();
  const clearDraft=vi.fn();
  const publish=async():Promise<Receipt>=>{lease={documentId:initial.documentId,revision:5};watch?.();return {kind:"published",revision:5};};
  const extrudeProfile=vi.fn(send??publish);
  const picker=createExactContourPickerV2({currentLease:()=>lease,currentFrame:()=>frame,observeAuthority,showDraft,clearDraft,extrudeProfile},{bodyId})!;
  return {picker,showDraft,clearDraft,extrudeProfile,
    pick:(uv:UV,frameAtPick=frame,leaseAtPick=lease)=>picker.pick({uv,frame:frameAtPick,lease:leaseAtPick}),
    replace(next:ExactAuthoringLeaseV2,chart:ExactProfileFrameV2=top){lease=next;frame=chart;watch?.();},
    stillObserving:()=>!!watch};
}

function outline(s:ReturnType<typeof fixture>){
  expect(s.picker.tool("arc-center","CCW")).toBe(true);
  expect(s.pick([0,0])).toBe(true);
  expect(s.pick([5,0])).toBe(true);
  expect(s.pick([-8,0])).toBe(true);
  expect(s.picker.tool("line")).toBe(true);
  expect(s.pick([-5,0])).toBe(true);
  expect(s.pick([5,0])).toBe(true);
  expect(s.picker.sealRing()).toBe(true);
}

describe("exact contour viewport picker adapter",()=>{
  it("accepts authored line and directed arc rays, separates holes, and clears the entire overlay after one write",async()=>{
    const s=fixture();
    outline(s);
    expect(s.picker.startHole()).toBe(true);
    expect(s.picker.tool("arc-center","CW")).toBe(true);
    for(const [a,b] of [[1.5,0.5],[0.5,1.5]] as const){
      expect(s.pick([1,1.5])).toBe(true);
      expect(s.pick([a,1.5])).toBe(true);
      expect(s.pick([b,1.5])).toBe(true);
    }
    expect(s.picker.sealRing()).toBe(true);
    expect(s.extrudeProfile).not.toHaveBeenCalled();
    expect(s.showDraft.mock.calls[s.showDraft.mock.calls.length-1]![0].rings.map((r:{sealed:boolean})=>r.sealed)).toEqual([true,true]);
    expect(await s.picker.finish([2,0,0])).toEqual({kind:"published",revision:5});
    expect(s.extrudeProfile).toHaveBeenCalledTimes(1);
    expect(s.extrudeProfile).toHaveBeenCalledWith(initial,{bodyId,frame:top,
      outer:[{type:"arc",center:[0,0],radius:5,startAngle:0,sweepAngle:Math.PI},{type:"line",start:[-5,0],end:[5,0]}],
      holes:[[
        {type:"arc",center:[1,1.5],radius:0.5,startAngle:0,sweepAngle:-Math.PI},
        {type:"arc",center:[1,1.5],radius:0.5,startAngle:Math.PI,sweepAngle:-Math.PI},
      ]],displacement:[2,0,0]});
    expect(s.clearDraft).toHaveBeenCalledTimes(1);
    expect(s.stillObserving()).toBe(false);
    expect(s.pick([1,2])).toBe(false);
    expect(await s.picker.finish([2,0,0])).toEqual({kind:"picker-rejected",code:"revoked"});
  });

  it("refuses mismatched point chart/lease, rejects degenerate rays, and cannot leave a partial stroke in a sealed ring",()=>{
    const s=fixture();
    expect(s.picker.startHole()).toBe(false);
    expect(s.pick([0,0],{...top,origin:[10,20,31]})).toBe(false);
    expect(s.pick([0,0],top,{documentId:"wrong",revision:4})).toBe(false);
    expect(s.picker.tool("arc-center","CW")).toBe(true);
    expect(s.pick([0,0])).toBe(true);
    expect(s.pick([2,0])).toBe(true);
    expect(s.pick([10,0])).toBe(false);
    expect(s.picker.sealRing()).toBe(false);
    expect(s.pick([0,5])).toBe(true);
    const ring=s.showDraft.mock.calls[s.showDraft.mock.calls.length-1]![0].rings[0];
    expect(ring.segments[0].sweepAngle).toBeCloseTo(-3*Math.PI/2,12);
    expect(ring.segments[0].radius).toBe(2);
  });

  it("revokes transient participants once on Escape, same owner Undo, New, or live plane changes",async()=>{
    for(const change of [
      (s:ReturnType<typeof fixture>)=>expect(s.picker.escape()).toBe("cancelled"),
      (s:ReturnType<typeof fixture>)=>s.replace({documentId:initial.documentId,revision:5}),
      (s:ReturnType<typeof fixture>)=>s.replace({documentId:"fresh",revision:4}),
      (s:ReturnType<typeof fixture>)=>s.replace(initial,{...top,origin:[0,0,0]}),
    ]){
      const s=fixture();
      s.pick([1,0]); change(s);
      expect(s.clearDraft).toHaveBeenCalledTimes(1);
      expect(s.stillObserving()).toBe(false);
      expect(s.pick([2,0])).toBe(false);
      expect(await s.picker.finish([2,0,0])).toEqual({kind:"picker-rejected",code:"revoked"});
      expect(s.extrudeProfile).not.toHaveBeenCalled();
    }
  });

  it("Escape after dispatch revokes only transient visuals, never claims Rust cancelled",async()=>{
    let release!:(r:Receipt)=>void;
    const s=fixture(()=>new Promise(resolve=>{release=resolve;}));
    outline(s);
    const pending=s.picker.finish([2,0,0]);
    expect(s.picker.escape()).toBe("pending-write");
    expect(s.clearDraft).toHaveBeenCalledTimes(1);
    expect(s.pick([9,9])).toBe(false);
    s.replace({documentId:initial.documentId,revision:5});
    release({kind:"published",revision:5});
    expect(await pending).toEqual({kind:"published",revision:5});
    expect(s.extrudeProfile).toHaveBeenCalledTimes(1);
    expect(s.clearDraft).toHaveBeenCalledTimes(1);
    expect(s.stillObserving()).toBe(false);
  });
});

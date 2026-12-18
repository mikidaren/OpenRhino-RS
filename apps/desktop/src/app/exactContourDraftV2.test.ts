import {expect,it,vi} from "vitest";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {ExactProfileFrameV2} from "./exactProfileV2";
import {createExactContourDraftV2} from "./exactContourDraftV2";

const frame:ExactProfileFrameV2={origin:[10,20,30],xAxis:[0,1,0],yAxis:[0,0,1],normal:[1,0,0]};
const bodyId="contour";
const line={type:"line",start:[-5,0],end:[5,0]} as const;
const arc={type:"arc",center:[0,0],radius:5,startAngle:0,sweepAngle:Math.PI} as const;
const hole={type:"arc",center:[1,1],radius:0.25,startAngle:0,sweepAngle:-2*Math.PI} as const;

it("stages authored Line/ArcCenter loops locally and submits one immutable profile",async()=>{
  let lease:ExactAuthoringLeaseV2|undefined={documentId:"exact-one",revision:4};
  const extrudeProfile=vi.fn(async()=>{lease={documentId:"exact-one",revision:5};return {kind:"published",revision:5} as const;});
  const chart={...frame,origin:[10,20,30] as [number,number,number]};
  const draft=createExactContourDraftV2({current:()=>lease,extrudeProfile},{bodyId,frame:chart})!;
  const inputLine={...line,end:[5,0] as [number,number]};
  expect(draft.add(arc)).toBe(true);
  expect(draft.add(inputLine)).toBe(true);
  expect(draft.sealRing()).toBe(true);
  expect(draft.startHole()).toBe(true);
  expect(draft.add(hole)).toBe(true);
  expect(draft.sealRing()).toBe(true);
  inputLine.end[0]=99; chart.origin[0]=99;
  expect(extrudeProfile).not.toHaveBeenCalled();
  expect(await draft.finish([2,0,0])).toEqual({kind:"published",revision:5});
  expect(extrudeProfile).toHaveBeenCalledTimes(1);
  expect(extrudeProfile).toHaveBeenCalledWith({documentId:"exact-one",revision:4},
    {bodyId,frame,outer:[arc,line],holes:[[hole]],displacement:[2,0,0]});
  expect(await draft.finish([2,0,0])).toEqual({kind:"draft-rejected",code:"finished"});
});

it("invalidates a draft after either a document edit/Undo or a fresh New/cold adoption",async()=>{
  for(const replacement of [{documentId:"exact-one",revision:5},{documentId:"cold-copy",revision:4},undefined]){
    let lease:ExactAuthoringLeaseV2|undefined={documentId:"exact-one",revision:4};
    const extrudeProfile=vi.fn(async()=>({kind:"published",revision:5} as const));
    const draft=createExactContourDraftV2({current:()=>lease,extrudeProfile},{bodyId,frame})!;
    draft.add(arc); draft.add(line); draft.sealRing();
    lease=replacement;
    expect(draft.add(hole)).toBe(false);
    expect(await draft.finish([2,0,0])).toEqual({kind:"draft-rejected",code:"stale"});
    expect(extrudeProfile).not.toHaveBeenCalled();
  }
});

it("keeps unsealed picks and Back out of project history; cancellation dispatches nothing",async()=>{
  const lease={documentId:"exact-one",revision:0};
  const extrudeProfile=vi.fn(async()=>({kind:"published",revision:1} as const));
  const draft=createExactContourDraftV2({current:()=>lease,extrudeProfile},{bodyId,frame})!;
  draft.add(arc); draft.add(line);
  expect(await draft.finish([2,0,0])).toEqual({kind:"draft-rejected",code:"unfinished"});
  expect(draft.back()).toBe(true);
  expect(draft.add(line)).toBe(true);
  expect(draft.sealRing()).toBe(true);
  expect(draft.startHole()).toBe(true);
  expect(draft.back()).toBe(true); // cancel opening the empty hole; outer stays sealed
  expect(draft.cancel()).toBe(true);
  expect(await draft.finish([2,0,0])).toEqual({kind:"draft-rejected",code:"cancelled"});
  expect(extrudeProfile).not.toHaveBeenCalled();
});

it("does not repeat or report a late write as success in another document",async()=>{
  let lease={documentId:"exact-one",revision:0};
  let publish!:(r:{kind:"published";revision:number})=>void;
  const extrudeProfile=vi.fn(()=>new Promise<{kind:"published";revision:number}>(resolve=>{publish=resolve;}));
  const draft=createExactContourDraftV2({current:()=>lease,extrudeProfile},{bodyId,frame})!;
  draft.add(arc); draft.add(line); draft.sealRing();
  const pending=draft.finish([2,0,0]);
  expect(draft.cancel()).toBe(false);
  expect(await draft.finish([2,0,0])).toEqual({kind:"draft-rejected",code:"busy"});
  lease={documentId:"new-owner",revision:0};
  publish({kind:"published",revision:1});
  expect(await pending).toEqual({kind:"draft-rejected",code:"superseded"});
  expect(extrudeProfile).toHaveBeenCalledTimes(1);
});

it("lets the user correct a confirmed Rust geometry refusal, but never retries uncertainty",async()=>{
  const lease={documentId:"exact-one",revision:0};
  const extrudeProfile=vi.fn(async()=>({kind:"rejected",code:"profileRejected"} as const))
    .mockImplementationOnce(async()=>({kind:"rejected",code:"profileRejected"}));
  const draft=createExactContourDraftV2({current:()=>lease,extrudeProfile},{bodyId,frame})!;
  draft.add(arc); draft.sealRing();
  expect(await draft.finish([2,0,0])).toEqual({kind:"rejected",code:"profileRejected"});
  expect(draft.back()).toBe(true);
  expect(draft.add(line)).toBe(true);
  expect(draft.sealRing()).toBe(true);
  expect(await draft.finish([2,0,0])).toEqual({kind:"rejected",code:"profileRejected"});
  expect(extrudeProfile).toHaveBeenCalledTimes(2);
  const uncertain=vi.fn(async()=>({kind:"quarantined",write:"unknown",revision:0} as const));
  const now=createExactContourDraftV2({current:()=>lease,extrudeProfile:uncertain},{bodyId,frame})!;
  now.add(arc); now.add(line); now.sealRing();
  expect(await now.finish([2,0,0])).toEqual({kind:"quarantined",write:"unknown",revision:0});
  expect(now.back()).toBe(false);
  expect(await now.finish([2,0,0])).toEqual({kind:"draft-rejected",code:"finished"});
  expect(uncertain).toHaveBeenCalledTimes(1);
});

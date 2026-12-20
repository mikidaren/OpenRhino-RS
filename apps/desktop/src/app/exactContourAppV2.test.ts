import {describe,expect,it,vi} from "vitest";
import {armContourModeV2,contourFrameV2,contourGuidesV2} from "./exactContourAppV2";
import type {ExactContourDraftPreviewV2} from "./exactContourPickerV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {dispatchWorkbenchPointV2, workbenchOwnsPointSessionV2} from "./useExactPointToolsV2";

function harness(){
  const plane=WORLD_TOP_CPLANE,frame=contourFrameV2(plane),lease={documentId:"exact-contour-app",revision:0};
  let live=true, current=lease, preview:ExactContourDraftPreviewV2|undefined,clear=0,observe=0,reconcile:()=>void=()=>{};
  const writes:{lease:unknown;profile:unknown}[]=[];
  const tool=armContourModeV2({plane,frame,lease,currentFrame:()=>live?frame:undefined,currentLease:()=>live?current:undefined,
    observeAuthority(fn){reconcile=fn;observe++;return()=>observe--;},
    async extrudeProfile(pinned,profile){writes.push({lease:pinned,profile});current={...lease,revision:1};return {kind:"published",revision:1};},
    showDraft(value){preview=value;},clearDraft(){preview=undefined;clear++;},
  },"contour-fixture")!;
  return {tool,lease,plane,writes,preview:()=>preview,clear:()=>clear,observe:()=>observe,revoke(){live=false;reconcile();}};
}
describe("normal viewport exact contour mode",()=>{
  it("reuses authored endpoints, closes explicitly, and emits a single analytic profile with an arc hole",async()=>{
    const t=harness(),p=t.tool;
    expect((await p.finish(2)).kind).toBe("picker-rejected");
    expect(p.pick([0,0,0])).toBe(true);
    expect(p.pick([3,0,0])).toBe(true);
    expect(p.pick([3,3,0])).toBe(true);
    expect(p.pick([0,3,0])).toBe(true);
    expect(t.preview()?.rings[0].segments).toHaveLength(3);
    expect(p.closeRing()).toBe(true);
    expect(t.preview()?.rings[0].segments).toHaveLength(4);
    expect(p.startHole()).toBe(true);
    expect(p.select("arc-center","CW")).toBe(true);
    expect(p.pick([1.5,1.5,0])).toBe(true);
    expect(p.pick([2,1.5,0])).toBe(true);
    expect(p.pick([1,1.5,0])).toBe(true);
    expect(p.pick([1.5,1.5,0])).toBe(true);
    expect(p.pick([2,1.5,0])).toBe(true);
    expect(p.closeRing()).toBe(true);
    const overlay=contourGuidesV2(t.preview()!,t.plane);
    expect(overlay.guideLines.length).toBeGreaterThan(6);
    expect(overlay.meshes).toEqual([]);expect(overlay.curves).toEqual([]);
    expect((await p.finish(2)).kind).toBe("published");
    expect(t.writes).toHaveLength(1);
    expect(t.writes[0]).toMatchObject({lease:t.lease,profile:{bodyId:"contour-fixture",displacement:[0,0,2],
      outer:[{type:"line"},{type:"line"},{type:"line"},{type:"line"}],
      holes:[[{type:"arc",sweepAngle:-Math.PI},{type:"arc",sweepAngle:-Math.PI}]]}});
    expect(t.observe()).toBe(0);expect(t.clear()).toBe(1);
  });
  it("rejects off-plane picks and underlying snaps, and immediately revokes a detached draft",async()=>{
    const t=harness(),p=t.tool;
    expect(p.pick([1,1,1])).toBe(false);
    expect(p.pick([1,1,0],{point:[1,1,1]})).toBe(false);
    expect(p.pick([1,1,0])).toBe(true);
    t.revoke();
    expect(t.preview()).toBeUndefined();expect(t.observe()).toBe(0);
    expect(p.pick([2,2,0])).toBe(false);
    expect((await p.finish(2)).kind).toBe("picker-rejected");
    expect(t.writes).toEqual([]);
  });
  it("owns contour points and finish even when a snap is rejected; ordinary Polyline still falls through",()=>{
    const t=harness(), session={commandName:"ExtrudeContour"}, point=vi.fn(async()=>{});
    const tools={line:{point},move:{point},angle:{point},contour:{pick:t.tool.pick}};
    expect(workbenchOwnsPointSessionV2(session)).toBe(true);
    expect(dispatchWorkbenchPointV2(session,tools,[0,0,0])).toBe(true);
    expect(dispatchWorkbenchPointV2(session,tools,[1,0,0],{point:[1,0,4]})).toBe(true);
    expect(t.preview()?.rings[0].segments).toHaveLength(0);
    expect(dispatchWorkbenchPointV2(session,tools,[1,0,0])).toBe(true);
    expect(t.preview()?.rings[0].segments).toHaveLength(1);
    const ordinary={commandName:"Polyline"};
    expect(workbenchOwnsPointSessionV2(ordinary)).toBe(false);
    expect(dispatchWorkbenchPointV2(ordinary,tools,[2,0,0])).toBe(false);
    expect(point).not.toHaveBeenCalled();
    expect(t.writes).toEqual([]);
  });
});

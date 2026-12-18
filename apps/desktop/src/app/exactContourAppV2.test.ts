import {describe,expect,it} from "vitest";
import {armContourModeV2,contourFrameV2,contourGuidesV2} from "./exactContourAppV2";
import type {ExactContourDraftPreviewV2} from "./exactContourPickerV2";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
// @ts-expect-error -- Vite ?raw import
import source from "../App.tsx?raw";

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
  it("wires the ordinary interaction-point path, avoids legacy finish and preserves the App budget",()=>{
    expect(source).toContain('if(name==="ExtrudeContour")return exactContour.start(raw');
    expect(source).toContain('exactContour.pick(point,snap');
    expect(source).toContain('session.commandName==="ExtrudeContour")return;');
    expect(source).toContain('cameraPresetRef.current==="perspective"&&!clippingPlaneRef.current.enabled');
    expect(source.split(/\r?\n/).length).toBeLessThanOrEqual(12750);
  });
});

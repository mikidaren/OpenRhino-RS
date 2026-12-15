import {describe,expect,it} from "vitest";
import type {MixedCadContourEvidence} from "./mixedCadContourEvidence";
import {mixedContourViewBox,readMixedContourPresentation} from "./mixedContourPresentation";
import {createMixedContourPreviewLease,type MixedContourAnchor} from "./mixedContourPreviewLease";
import {syntheticMixedContourPresentation} from "./fixtures/mixedContourPresentationSynthetic";

type Mutable<T>=T extends object ? {-readonly [K in keyof T]:Mutable<T[K]>}:T;
const raw=()=>structuredClone(syntheticMixedContourPresentation("SYNTHETIC do not preserve drawing note"));
function mutable(){
  const data=raw() as Mutable<MixedCadContourEvidence>;
  if(data.status!=="complete") throw Error(data.reason);
  const group=data.scopes[0]!;
  if(group.status!=="eligible") throw Error(group.reason);
  const candidate=group.candidates[0]!;
  const arc=candidate.outer.edges[1]!;
  if(arc.kind!=="ARC") throw Error("expected an analytic arc");
  return {data,group,candidate,arc};
}
function fixture() {
  let doc:MixedContourAnchor|null={document:{},documentRevision:3,documentLease:"mixed-worker-unique",
    sourceRevision:3,draftRevision:4,reviewReceipt:"calibration-review-1"};
  const lease=createMixedContourPreviewLease(()=>doc);
  return {lease,get doc(){return doc},set doc(next:MixedContourAnchor|null){doc=next}};
}
describe("leased preview-only receive and visual data",()=>{
  it("receives only the newest request and does not silently select either region",()=>{
    const {lease}=fixture();
    const older=lease.begin(41)!;
    expect(lease.begin(41)).toBeNull();
    const newer=lease.begin(42)!;
    expect(lease.accept(older,{...older.key,value:raw()})).toBe(false);
    expect(lease.accept(newer,{...newer.key,requestId:41,value:raw()})).toBe(false);
    expect(lease.accept(newer,{...newer.key,reviewReceipt:"other",value:raw()})).toBe(false);
    expect(lease.read()).toBeNull();
    const report=raw();
    expect(lease.accept(newer,{...newer.key,value:report})).toBe(true);
    expect(lease.accept(newer,{...newer.key,value:report})).toBe(false);
    expect(lease.read()?.selected).toBeNull();
    expect(lease.read()?.presentation.options.map(o=>o.id)).toEqual(["contour-1","contour-7"]);
    expect(lease.choose("missing")).toBe(false);
    expect(lease.choose("contour-1")).toBe(true);
    expect(lease.read()?.selected?.holeCount).toBe(1);
    expect(lease.choose(null)).toBe(true);
    expect(lease.read()?.selected).toBeNull();
  });
  it.each(["document","documentRevision","documentLease","sourceRevision","draftRevision","reviewReceipt"] as const)(
    "revokes both in-flight and shown contour on changing %s",field=>{
      const x=fixture();
      const original=x.doc!;
      const first=x.lease.begin(1)!;
      expect(x.lease.accept(first,{...first.key,value:raw()})).toBe(true);
      expect(x.lease.choose("contour-1")).toBe(true);
      x.doc={...original,[field]:typeof original[field]==="number"?55:typeof original[field]==="string"?"next":{}};
      expect(x.lease.read()).toBeNull();
      expect(x.lease.choose("contour-1")).toBe(false);
      const second=x.lease.begin(2)!;
      x.doc=original;
      expect(x.lease.accept(second,{...second.key,value:raw()})).toBe(false);
    });
  it("supports cancel/close and retires the old ticket; a malformed addressed reply can never be replayed",()=>{
    const {lease}=fixture();
    const first=lease.begin(10)!;
    lease.clear();
    expect(lease.accept(first,{...first.key,value:raw()})).toBe(false);
    expect(lease.begin(10)).toBeNull();
    const next=lease.begin(11)!;
    expect(lease.accept(next,{...next.key,value:{authority:"geometry-write"}})).toBe(false);
    expect(lease.accept(next,{...next.key,value:raw()})).toBe(false);
    expect(lease.read()).toBeNull();
  });
  it("draws three actual signed SVG A segments and does not retain original drawing text or arbitrary payload fields",()=>{
    const {data,candidate}=mutable();
    Object.assign(candidate,{instructions:"UNTRUSTED PLOT THIS TEXT"});
    Object.assign(candidate.outer.edges[0]!.source,{script:"NOT A COMMAND"});
    Object.assign(data.text,{value:"DO NOT DISPLAY"});
    const p=readMixedContourPresentation(data)!;
    expect(p.noteCount).toBe(1);
    const serialized=JSON.stringify(p);
    expect(serialized).not.toMatch(/UNTRUSTED|SYNTHETIC|PLOT THIS|NOT A COMMAND|DO NOT DISPLAY|instructions/);
    const option=p.options[0]!;
    expect(option.holeCount).toBe(1);
    expect(option.outlinePath.match(/ A /g)).toHaveLength(3);
    expect(option.outlinePath.match(/Z/g)).toHaveLength(2);
    expect(option.outlinePath).toMatch(/ A 0\.25 0\.25 0 0 0 /);
    expect(option.outlinePath.match(/ A 0\.0625 0\.0625 0 0 1 /g)).toHaveLength(2);
    expect(option.bounds).toEqual({x:0,y:-.5,width:1,height:.5});
    expect(Object.isFrozen(option)).toBe(true);
    expect(Object.isFrozen(p.options)).toBe(true);
    candidate.outer.edges[0]!.startMetres[0]=999;
    expect(option.outlinePath.startsWith("M 0 0")).toBe(true);
    const full=mixedContourViewBox(option.bounds,1).split(" ").map(Number);
    const half=mixedContourViewBox(option.bounds,2).split(" ").map(Number);
    expect(half[2]).toBeCloseTo(full[2]!/2);
    expect(half[3]).toBeCloseTo(full[3]!/2);
    expect(mixedContourViewBox(option.bounds,100)).toBe(mixedContourViewBox(option.bounds,16));
    expect(mixedContourViewBox(option.bounds,NaN)).toBe(mixedContourViewBox(option.bounds,1));
  });
  it.each(["elevation","wrong-circle","not-closed","duplicate-id","forged-authority","miscount"] as const)(
    "refuses malformed visual geometry: %s",bad=>{
      const {data,group,candidate,arc}=mutable();
      if(bad==="elevation") arc.centerMetres[2]=900;
      if(bad==="wrong-circle") arc.radiusMetres=99;
      if(bad==="not-closed") candidate.outer.edges[0]!.startMetres=[-10,0,.5];
      if(bad==="duplicate-id") group.candidates.push(candidate);
      if(bad==="forged-authority") Object.assign(data,{authority:"ai"});
      if(bad==="miscount") group.recordCount++;
      expect(readMixedContourPresentation(data)).toBeNull();
    });
});

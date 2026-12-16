import { expect,it } from "vitest";
import { proveFacadeThroughOpening, type RegisteredAperture, type RegisteredVoidWitness } from "./facadeThroughEvidence";

const aperture:RegisteredAperture={
  axis:"X",reference:"synthetic-registration",units:"mm",unitsDeclared:true,
  wallDepth:[0,240],openingRun:[2500,4000],openingZ:[5100,6600],
};
const plan:RegisteredVoidWitness={
  kind:"plan-void",axis:"X",reference:"synthetic-registration",units:"mm",unitsDeclared:true,
  depth:[0,240],openingRun:[2500,4000],
};
const section:RegisteredVoidWitness={
  kind:"section-void",axis:"X",reference:"synthetic-registration",units:"m",unitsDeclared:true,
  depth:[0,.24],cutAt:3,openingZ:[5.1,6.6],
};

it("requires declared full-depth evidence and distinguishes the proof route",()=>{
  expect(proveFacadeThroughOpening(aperture,plan)).toEqual({ok:true,via:"plan-void"});
  expect(proveFacadeThroughOpening(aperture,section)).toEqual({ok:true,via:"section-void"});
});
it.each([[0,10],[20,220],[10,240],[-10,240],[0,250],[0,0]] as const)("does not grant authority to an incomplete or oversized cut %j",(...values)=>{
  const depth=values as readonly [number,number];
  expect(proveFacadeThroughOpening(aperture,{...plan,depth}).ok).toBe(false);
});
it("accepts reversed endpoint order, but not mirrored or switched world registration",()=>{
  expect(proveFacadeThroughOpening(aperture,{...plan,depth:[240,0],openingRun:[4000,2500]}).ok).toBe(true);
  expect(proveFacadeThroughOpening(aperture,{...section,depth:[.24,0],openingZ:[6.6,5.1]}).ok).toBe(true);
  expect(proveFacadeThroughOpening(aperture,{...plan,depth:[0,-240]}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...plan,axis:"Y"}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...plan,reference:"unrelated"}).ok).toBe(false);
});
it("validates the same aperture, not merely a wall cross section with similar depth",()=>{
  expect(proveFacadeThroughOpening(aperture,{...section,cutAt:7}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...section,cutAt:2.5}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...section,openingZ:[5.1,6.8]}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...plan,openingRun:[2550,4000]}).ok).toBe(false);
});
it("normalizes declared units before enforcing the same 0.01 mm tolerance",()=>{
  expect(proveFacadeThroughOpening(aperture,{...section,depth:[.000009,.240009]}).ok).toBe(true);
  expect(proveFacadeThroughOpening(aperture,{...section,depth:[.000011,.24]}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...section,units:"cm"}).ok).toBe(false);
  expect(proveFacadeThroughOpening(aperture,{...section,unitsDeclared:false} as unknown as RegisteredVoidWitness)).toEqual({ok:false,reason:"units"});
  expect(proveFacadeThroughOpening(aperture,{...section,depth:[0,Infinity]}).ok).toBe(false);
});

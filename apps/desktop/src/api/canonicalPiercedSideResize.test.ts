import {expect,it} from "vitest";
import type {CanonicalBody} from "./canonicalKernel";
import {resizeReceipt} from "./canonicalResize";
import witness from "../app/rhino/exactFaceSupportPiercedWitness.json";

const exterior="support-pierced/face/wall/1";
const inner="support-pierced/hole/face/wall/2";
const before=witness.body as unknown as CanonicalBody;

it("correlates a durable exterior wall move without letting the opening move",()=>{
  const next=structuredClone(before);
  for(const v of next.vertices) if(v.point[0]===8) v.point[0]=8.5;
  const receipt=resizeReceipt(before,exterior,.5);
  expect(receipt?.matches(next)).toBe(true);
  next.vertices.find(v=>v.point[0]===3)!.point[0]+=.25;
  expect(receipt?.matches(next)).toBe(false);
});

it("declines cutting into or just touching the hole, and editing the inner wall",()=>{
  expect(resizeReceipt(before,exterior,-5.125)).toBeUndefined();
  expect(resizeReceipt(before,exterior,-5)).toBeUndefined();
  expect(resizeReceipt(before,inner,.5)).toBeUndefined();
  expect(resizeReceipt(before,exterior,-4.5)).toBeDefined();
});


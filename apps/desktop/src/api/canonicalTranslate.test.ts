import {expect,it} from "vitest";
import type {CanonicalBody} from "./canonicalKernel";
import {translateReceipt} from "./canonicalTranslate";
import witness from "./canonicalBoxSideWitness.json";

const before=witness.before as unknown as CanonicalBody;
const delta:[number,number,number]=[1.25,-.5,.375];
const requested=()=>({...structuredClone(before),placement:{...before.placement,origin:{x:101.25,y:199.5,z:5.375}}});

it("preserves local entities by opaque ID, independently of table ordering",()=>{
  const after=requested();
  for (const rows of [after.vertices,after.edges,after.coedges,after.loops,after.faces]) rows.reverse();
  expect(translateReceipt(before,delta)?.matches(after)).toBe(true);
});

it.each([
  ["local coordinate", (b:CanonicalBody)=>{b.vertices[0]!.point[0]+=.125;}],
  ["vertex identity", (b:CanonicalBody)=>{b.vertices[0]!.id="replacement";}],
  ["edge endpoints", (b:CanonicalBody)=>{b.edges[0]!.start=b.edges[0]!.end;}],
  ["oriented twin", (b:CanonicalBody)=>{b.coedges[0]!.twin=b.coedges[0]!.id;}],
  ["loop seam", (b:CanonicalBody)=>{b.loops[0]!.first="replacement";}],
  ["face loop binding", (b:CanonicalBody)=>{b.faces[0]!.loops=[b.faces[1]!.loops[0]!];}],
  ["shell membership", (b:CanonicalBody)=>{b.shell.faces.pop();}],
  ["different origin", (b:CanonicalBody)=>{b.placement.origin.x+=.5;}],
  ["rotated frame", (b:CanonicalBody)=>{b.placement={...b.placement,y_axis:{x:0,y:0,z:-1}};}],
] as const)("rejects %s even for the requested shell",(_,mutate)=>{
  const after=requested();mutate(after);
  expect(translateReceipt(before,delta)?.matches(after)).toBe(false);
});

it("does not authorize a zero, nonfinite, or rounded-away displacement",()=>{
  for(const d of [[0,0,0],[Infinity,0,0],[1e-18,0,0]] as const)
    expect(translateReceipt(before,d)).toBeUndefined();
});

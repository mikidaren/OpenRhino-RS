import { describe, expect, it } from "vitest";
import { compareTransparentText, ordinaryDraftingTextMaterial, planOrderedTextDrawRuns,
  type DraftingTextDrawStamp } from "./orderedTextDrawRuns";

const options={isolatedTransparentRange:true};
const text=(id:number,clipZ:number,texture="first",binding=texture):DraftingTextDrawStamp=>
  ({id,clipZ,texture,binding,groupOrder:0,renderOrder:999,material:ordinaryDraftingTextMaterial});

// Bright glyph / gray glyph / black baked shadow intersect one screen pixel.
// Different UVs on the same texture can contribute all three types.
const layers=new Map<number,[color:number,alpha:number]>([[1,[1,.55]],[2,[0,.65]],[3,[.8,.3]]]);
const pixel=(ids:readonly number[])=>ids.reduce((dest,id)=>{
  const [c,a]=layers.get(id)!;return c*a+dest*(1-a);
},.2);

function idsInPlan(stamps: readonly DraftingTextDrawStamp[]) {
  const plan=planOrderedTextDrawRuns(stamps,options);
  if(plan.kind!=="batch")throw Error(plan.reason);
  return plan.runs.flatMap(run=>run.spriteIds);
}

describe("ordered drafting text instance runs",()=>{
  it("uses group/order/descending clip Z/original ID like the native transparent list",()=>{
    const between={...text(9,0),renderOrder:998};
    const previous={...text(8,-100),groupOrder:-1};
    const items=[text(3,.5),text(1,.5),between,text(2,.6),previous];
    expect([...items].sort(compareTransparentText).map(row=>row.id)).toEqual([8,9,2,1,3]);
    expect(idsInPlan(items)).toEqual([8,9,2,1,3]);
    const plan=planOrderedTextDrawRuns(items,options);
    expect(plan.kind==="batch"&&plan.runs.map(run=>run.spriteIds)).toEqual([[8],[9],[2,1,3]]);
    expect(items.map(item=>item.id)).toEqual([3,1,9,2,8]);
  });
  it("keeps overlapping UVs of one texture stable, even behind an equal-depth ID tie",()=>{
    const stamps=[text(2,.5),text(1,.5),text(3,.4)];
    const plan=planOrderedTextDrawRuns(stamps,options);
    expect(plan.kind==="batch"&&plan.runs.map(run=>run.spriteIds)).toEqual([[1,2,3]]);
    expect(pixel(idsInPlan(stamps))).toBeCloseTo(.3968);
    expect(Math.abs(pixel(idsInPlan(stamps))-pixel([1,3,2]))).toBeGreaterThan(.15);
  });
  it("does not coalesce intersecting A-B-A bindings, but one verified shared page can preserve order",()=>{
    const two=[text(3,.3,"a"),text(1,.8,"a"),text(2,.5,"b")];
    const split=planOrderedTextDrawRuns(two,options);
    expect(split.kind==="batch"&&split.runs.map(run=>[run.binding,run.spriteIds]))
      .toEqual([["a",[1]],["b",[2]],["a",[3]]]);
    const onPage=two.map(stamp=>({...stamp,binding:"atlas"}));
    const packed=planOrderedTextDrawRuns(onPage,options);
    expect(packed.kind==="batch"&&packed.runs.map(run=>run.spriteIds)).toEqual([[1,2,3]]);
    expect(pixel(idsInPlan(onPage))).toBeCloseTo(pixel(idsInPlan(two)));
    expect(pixel(idsInPlan(onPage))).not.toBeCloseTo(pixel([1,3,2]));
  });
  it("plans one exact ordered page for the 2,808/16 repeated-label fixture, not unproven texture reordering",()=>{
    const visible=Array.from({length:2808},(_,i)=>text(i+1,80-i/10000,"tag-"+i%16));
    expect(planOrderedTextDrawRuns(visible,options)).toEqual({kind:"native",reason:"budget"});
    const samePage=visible.map(stamp=>({...stamp,binding:"verified-page"}));
    const planned=planOrderedTextDrawRuns(samePage,options);
    expect(planned.kind==="batch"&&planned.runs.length).toBe(1);
    expect(idsInPlan(samePage)).toEqual(visible.map(stamp=>stamp.id));
  });
  it("retains native when scene order or material/depth-write/sampling cannot be proved",()=>{
    const original=text(1,.8);
    expect(planOrderedTextDrawRuns([original],{isolatedTransparentRange:false}))
      .toEqual({kind:"native",reason:"scene-order"});
    for (const patch of [{depthWrite:false},{depthTest:true},{visible:false},{normalBlend:false},
      {premultipliedAlpha:true},{opacity:.7},{clipping:true},{exactSourceSampler:false}]) {
      expect(planOrderedTextDrawRuns([{...original,material:{...original.material,...patch}}],options))
        .toEqual({kind:"native",reason:"material"});
    }
  });
  it("fails cleanly on duplicate IDs, invalid depths, inconsistent bindings and excessive split runs",()=>{
    expect(planOrderedTextDrawRuns([text(1,.8),text(1,.7)],options)).toEqual({kind:"native",reason:"invalid"});
    expect(planOrderedTextDrawRuns([text(1,Number.NaN)],options)).toEqual({kind:"native",reason:"invalid"});
    expect(planOrderedTextDrawRuns([text(1,.8,"a","1"),text(2,.7,"a","2")],options))
      .toEqual({kind:"native",reason:"invalid"});
    expect(planOrderedTextDrawRuns([text(1,.8,"a"),text(2,.7,"b"),text(3,.6,"a")],{...options,maxRuns:2}))
      .toEqual({kind:"native",reason:"budget"});
  });
});

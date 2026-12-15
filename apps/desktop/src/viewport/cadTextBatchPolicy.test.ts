import {describe,expect,it} from "vitest";
import {admitCadTextBatch,mergeOrderedTextPages,textPagesForFragmentUnits} from "./cadTextBatchPolicy";
import {ordinaryDraftingTextMaterial,planOrderedTextDrawRuns,type DraftingTextDrawStamp} from "./orderedTextDrawRuns";
import type {LayeredTextAtlasPlan} from "./layeredTextAtlasPlan";

const stamps=(n:number,binding:(i:number)=>string)=>
  Array.from({length:n},(_,i):DraftingTextDrawStamp=>({id:i+1,groupOrder:0,renderOrder:999,clipZ:-i,
    binding:binding(i),texture:binding(i)+"-source-"+i%16,material:ordinaryDraftingTextMaterial}));
function atlas(source:readonly DraftingTextDrawStamp[]):LayeredTextAtlasPlan {
  return {kind:"pages",pages:[...new Set(source.map(row=>row.binding))].map(binding=>({
    binding,ids:[...new Set(source.filter(row=>row.binding===binding).map(row=>row.texture))],width:80,height:10,baseBytes:3200,mipBytes:4266
  })),bytes:3200,readbackBytes:3200};
}
describe("opt-in text submission budget",()=>{
  it("merges A/B/A without changing sorted IDs; capacity-one retains all single-page runs",()=>{
    const source=stamps(2808,i=>String(i%2)), allocation=atlas(source);
    expect(admitCadTextBatch(source,allocation,true,3)).toMatchObject({kind:"native",reason:"fragmented",
      distribution:{pagesPerDraw:1,onePageRuns:2808,multiPageRuns:2808}});
    const result=admitCadTextBatch([...source].reverse(),allocation,true,4);
    expect(result.kind).toBe("batch");
    if(result.kind!=="batch")throw Error(result.reason);
    expect(result.distribution).toMatchObject({pagesPerDraw:2,onePageRuns:2808,multiPageRuns:1,
      usedPages:[{binding:"0",sprites:1404,singlePageRuns:1404},{binding:"1",sprites:1404,singlePageRuns:1404}]});
    expect(result.runs).toHaveLength(1);
    expect(result.runs[0].bindings).toEqual(["0","1"]);
    expect(result.runs[0].spriteIds).toEqual(source.map(row=>row.id));
  });
  it("does not cross material/order barriers and clips a contiguous prefix before the fifth page",()=>{
    const input=stamps(11,i=>"ABCDAEBCDAA"[i]).map((entry,i)=>({...entry,renderOrder:i===10?1000:999}));
    const planned=planOrderedTextDrawRuns(input,{isolatedTransparentRange:true});
    if(planned.kind!=="batch")throw Error(planned.reason);
    const runs=mergeOrderedTextPages(planned.runs,4);
    expect(runs.map(run=>run.bindings)).toEqual([["A","B","C","D"],["E","B","C","D"],["A"],["A"]]);
    expect(runs.map(run=>run.spriteIds)).toEqual([[1,2,3,4,5],[6,7,8,9],[10],[11]]);
    const wrongMaterial=input.map((entry,i)=>i===3?{...entry,material:{...entry.material,depthWrite:false}}:entry);
    expect(planOrderedTextDrawRuns(wrongMaterial,{isolatedTransparentRange:true})).toEqual({kind:"native",reason:"material"});
  });
  it("does not encode oversplit or trivial routes or assume texture limits",()=>{
    const oversplit=stamps(2808,i=>String(i%8));
    expect(admitCadTextBatch(oversplit,atlas(oversplit),true,32)).toMatchObject({kind:"native",reason:"fragmented",
      distribution:{pagesPerDraw:4,onePageRuns:2808,multiPageRuns:702}});
    expect(admitCadTextBatch(stamps(20,()=> "one"),atlas(oversplit),true,32)).toEqual({kind:"native",reason:"few-labels"});
    expect([0,2,3,4,5,6,32,NaN,6.5].map(textPagesForFragmentUnits)).toEqual([0,0,1,2,3,4,4,0,0]);
  });
  it("declines missing atlas allocation, material mismatch, or unproven scene order",()=>{
    const source=stamps(700,()=> "same"), allocation=atlas(source);
    expect(admitCadTextBatch(source,{kind:"native",reason:"budget"},true,32)).toEqual({kind:"native",reason:"atlas"});
    expect(admitCadTextBatch(source,atlas(stamps(700,()=> "different")),true,32)).toEqual({kind:"native",reason:"atlas"});
    expect(admitCadTextBatch(source,allocation,false,32)).toEqual({kind:"native",reason:"order"});
    expect(admitCadTextBatch(source.map(row=>({...row,material:{...row.material,depthWrite:false}})),allocation,true,32))
      .toEqual({kind:"native",reason:"order"});
  });
});

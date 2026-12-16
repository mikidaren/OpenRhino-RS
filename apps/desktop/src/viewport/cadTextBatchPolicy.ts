import { planOrderedTextDrawRuns, type DraftingTextDrawStamp, type TextDrawRun } from "./orderedTextDrawRuns";
import type { LayeredTextAtlasPlan } from "./layeredTextAtlasPlan";

export type MultiPageTextRun=Readonly<{
  groupOrder:number; renderOrder:number; bindings:readonly string[]; spriteIds:readonly number[];
}>;
export type TrialTextDistribution=Readonly<{
  sprites:number; onePageRuns:number; multiPageRuns:number; pagesPerDraw:number;
  usedPages:readonly Readonly<{binding:string; sprites:number; singlePageRuns:number}>[];
}>;
type TrialTextPlan =
  | {kind:"batch"; runs:readonly MultiPageTextRun[]; nativeDraws:number; estimatedDraws:number; distribution:TrialTextDistribution}
  | {kind:"native"; reason:"few-labels"|"atlas"|"order"|"fragmented"|"texture-units"; distribution?:TrialTextDistribution};

export const MAX_TEXT_BINDINGS_PER_DRAW=4;

/** Keep a conservative two fragment units in reserve; do not promote the trial
 * to the renderer's complete texture unit count or assume the WebGL2 minimum. */
export function textPagesForFragmentUnits(fragmentUnits:number):number {
  return Number.isSafeInteger(fragmentUnits)&&fragmentUnits>=3
    ? Math.min(MAX_TEXT_BINDINGS_PER_DRAW,fragmentUnits-2) : 0;
}

/** Merge consecutive single-page runs, never sorting by page. Equal
 * material/scene eligibility has already been proven by the native-order
 * planner. Adjacent batches do not cross group order or render order. */
export function mergeOrderedTextPages(runs:readonly TextDrawRun[],pagesPerDraw:number):readonly MultiPageTextRun[] {
  if(!Number.isSafeInteger(pagesPerDraw)||pagesPerDraw<1||pagesPerDraw>MAX_TEXT_BINDINGS_PER_DRAW)
    throw RangeError("Invalid drafting text page capacity");
  const output:{groupOrder:number;renderOrder:number;bindings:string[];spriteIds:number[]}[]=[];
  for(const next of runs){
    const active=output[output.length-1];
    if(active?.groupOrder===next.groupOrder&&active.renderOrder===next.renderOrder){
      if(active.bindings.includes(next.binding)||active.bindings.length<pagesPerDraw){
        if(!active.bindings.includes(next.binding))active.bindings.push(next.binding);
        for(const id of next.spriteIds)active.spriteIds.push(id);
        continue;
      }
    }
    output.push({groupOrder:next.groupOrder,renderOrder:next.renderOrder,bindings:[next.binding],spriteIds:[...next.spriteIds]});
  }
  return output;
}

/** An experiment only when the conservative *submission estimate* is useful.
 * It says nothing about shader performance, allocation or GPU frame time. */
export function admitCadTextBatch(stamps:readonly DraftingTextDrawStamp[], atlas:LayeredTextAtlasPlan,
  isolatedTransparentRange:boolean,fragmentUnits:number):TrialTextPlan {
  const nativeDraws=stamps.length;
  if(nativeDraws<512)return {kind:"native",reason:"few-labels"};
  if(atlas.kind!=="pages")return {kind:"native",reason:"atlas"};
  const pagesPerDraw=textPagesForFragmentUnits(fragmentUnits);
  if(pagesPerDraw===0)return {kind:"native",reason:"texture-units"};
  const recordedPages=new Map(atlas.pages.map(page=>[page.binding,new Set(page.ids)]));
  if(stamps.some(stamp=>!recordedPages.get(stamp.binding)?.has(stamp.texture)))return {kind:"native",reason:"atlas"};
  const planned=planOrderedTextDrawRuns(stamps,{isolatedTransparentRange,maxRuns:8192});
  if(planned.kind!=="batch")return {kind:"native",reason:"order"};
  const runs=mergeOrderedTextPages(planned.runs,pagesPerDraw);
  const byPage=new Map<string,{binding:string;sprites:number;singlePageRuns:number}>();
  for(const run of planned.runs){
    let counts=byPage.get(run.binding);
    if(!counts)byPage.set(run.binding,counts={binding:run.binding,sprites:0,singlePageRuns:0});
    counts.sprites+=run.spriteIds.length;counts.singlePageRuns++;
  }
  const distribution={sprites:nativeDraws,onePageRuns:planned.runs.length,multiPageRuns:runs.length,pagesPerDraw,
    usedPages:[...byPage.values()]};
  const maxRuns=Math.min(512,Math.floor(nativeDraws*.3),nativeDraws-128);
  if(runs.length>maxRuns)return {kind:"native",reason:"fragmented",distribution};
  return {kind:"batch",runs,nativeDraws,estimatedDraws:runs.length,distribution};
}

import type {NativeTomoAiViewportPreview} from "./nativeTomoAiViewportPreviewV2";
export type ReviewRoot={id:string;kind:"object"|"instance";name:string;entityId?:string};
export type ReviewRoots={rootObjectIds:string[];rootInstanceIds:string[]};
export type NativeAppendReview={id:string;rows:readonly ReviewRoot[];roots:ReviewRoots};
export function extractReviewRows(raw:NativeTomoAiViewportPreview):ReviewRoot[]{
  const graph=(raw.read as {result?:{documentGraph?:{objects?:unknown[];instances?:unknown[]}}})?.result?.documentGraph;
  function rows(kind:ReviewRoot["kind"],ids:readonly string[],all:unknown[]|undefined){
    const byId=new Map((all??[]).filter((r):r is {id:string;name?:string;entityId?:string}=>!!r&&typeof r==="object"&&typeof (r as {id?:unknown}).id==="string").map(r=>[r.id,r]));
    return ids.map(id=>{const row=byId.get(id);if(!row)throw Error("Native review root not found");return {id,kind,name:row.name||id,...(kind==="object"?{entityId:row.entityId}:{})};});
  }
  return [...rows("object",raw.addedRootObjectIds,graph?.objects),...rows("instance",raw.addedRootInstanceIds,graph?.instances)];
}
export const selectedReviewRoot=(roots:ReviewRoots,row:ReviewRoot)=> (row.kind==="object"?roots.rootObjectIds:roots.rootInstanceIds).includes(row.id);
export function reviewRoots(rows:readonly ReviewRoot[],selected:(row:ReviewRoot)=>boolean):ReviewRoots{
  return {rootObjectIds:rows.filter(r=>r.kind==="object"&&selected(r)).map(r=>r.id),rootInstanceIds:rows.filter(r=>r.kind==="instance"&&selected(r)).map(r=>r.id)};
}
export const reviewCount=(roots:ReviewRoots)=>roots.rootObjectIds.length+roots.rootInstanceIds.length;

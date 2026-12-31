import type {KernelCurveRenderCacheV2,KernelPointCacheV2,KernelReadProjectionV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";
import {collectExactSnapChunkV2,exactSnapPointKeyV2,exactSnapSegmentKeyV2} from "./exactInteractionV2";
import type {SnapCandidate,SnapSegment} from "./osnap";
import {composeSnapPointIndex} from "./snapPointIndex";
import {composeSegmentIndex} from "./snapSegmentIndex";
import {composePencilReferences} from "./exactPencilReferenceV2";

type Source =
  | {id:string;kind:"point";cache:KernelPointCacheV2}
  | {id:string;kind:"body";cache:KernelRenderCacheV2}
  | {id:string;kind:"curve";cache:KernelCurveRenderCacheV2};
type Rows={points:SnapCandidate[];segments:SnapSegment[]};
type Chunk={rows:readonly Source[];raw:Rows;pointKeys:string[];segmentKeys:string[];accepted:Rows;legacy?:true};
type Owners=Map<string,Chunk|Chunk[]>;
const CHUNK_SIZE=32;
const CHUNK_SOURCE_WORK=4096;
const sourceWork=(row:Source)=>row.kind==="body"?1+row.cache.edgeSegmentIds.length+(row.cache.topologyVertices?.length??0):row.kind==="curve"?row.cache.positions.length:1;
const sameRows=(a:readonly Source[],b:readonly Source[])=>a.length===b.length&&a.every((r,i)=>r.id===b[i].id&&r.cache===b[i].cache);
const make=(rows:readonly Source[],raw:Rows,legacy?:true):Chunk=>({
  rows,raw,pointKeys:raw.points.map(exactSnapPointKeyV2),segmentKeys:raw.segments.map(exactSnapSegmentKeyV2),accepted:raw,legacy,
});
const flatten=<T>(rows:T[][]):T[]=>{
  // Copy references, not geometry; bounded argument count for very large documents.
  if(rows.length<8192)return ([] as T[]).concat(...rows);
  const n=rows.reduce((sum,row)=>sum+row.length,0),all=new Array<T>(n);
  let i=0;for(const row of rows)for(const value of row)all[i++]=value;
  return all;
};

/** One retained owner table for a viewport. The native read is authoritative;
 * every pass checks real current visibility and compares actual immutable
 * cache objects, never merely a revision number or a transform guess.
 * Source order and duplicate winners survive chunk composition. */
export class IncrementalExactSnapsV2 {
  #chunks:Chunk[]=[];
  #pointOwners:Owners=new Map();
  #segmentOwners:Owners=new Map();
  #legacy?:Rows;
  #document?:string;

  sync(view:KernelReadProjectionV2,visible:(id:string)=>boolean,hiddenBodies:ReadonlySet<string>,hiddenCurves:ReadonlySet<string>,legacy:Rows):Rows {
    if(view.documentId!==this.#document){
      this.#document=view.documentId;this.#chunks=[];this.#pointOwners.clear();this.#segmentOwners.clear();this.#legacy=undefined;
    }
    const desired:Source[]=[];
    for(const cache of view.pointCaches??[])if(!hiddenCurves.has(cache.entityId)&&visible(cache.entityId))
      desired.push({id:"p:"+cache.entityId,kind:"point",cache});
    for(const cache of view.caches)if(!hiddenBodies.has(cache.bodyId)&&visible(cache.bodyId))
      desired.push({id:"b:"+cache.bodyId,kind:"body",cache});
    for(const cache of view.curveCaches??[])if(!hiddenCurves.has(cache.entityId)&&visible(cache.entityId)&&cache.positions.length>=2)
      desired.push({id:"c:"+cache.entityId,kind:"curve",cache});

    const old=this.#chunks,priorById=new Map<string,Chunk>();
    for(const chunk of old)for(const row of chunk.rows)priorById.set(row.id,chunk);
    const next:Chunk[]=[];
    if(legacy.points.length||legacy.segments.length)
      next.push(this.#legacy===legacy&&old[0]?.legacy?old[0]:make([],legacy,true));
    this.#legacy=legacy;
    // Retain previous chunk boundaries, including unaffected suffixes after a
    // deletion or insertion. Changed objects still occupy their real source
    // order. A new run is bounded independently of the total model size.
    for(let start=0;start<desired.length;){
      const prior=priorById.get(desired[start].id);
      let end=start+1,work=sourceWork(desired[start]);
      while(end<desired.length&&end-start<CHUNK_SIZE){
        const row=desired[end],owner=priorById.get(row.id),cost=sourceWork(row);
        // Never re-extract a large unchanged curve run when a body changes,
        // or bundle a complex source with unrelated small geometry.
        if(row.kind!==desired[start].kind||work+cost>CHUNK_SOURCE_WORK||owner!==prior&&owner!==undefined)break;
        work+=cost;end++;
      }
      const group=desired.slice(start,end);
      if(prior&&sameRows(prior.rows,group))next.push(prior);
      else{
        const pointCaches:KernelPointCacheV2[]=[],caches:KernelRenderCacheV2[]=[],curveCaches:KernelCurveRenderCacheV2[]=[];
        for(const row of group)switch(row.kind){
          case "point":pointCaches.push(row.cache);break;
          case "body":caches.push(row.cache);break;
          case "curve":curveCaches.push(row.cache);break;
        }
        next.push(make(group,collectExactSnapChunkV2({...view,pointCaches,caches,curveCaches})));
      }
      start=end;
    }

    const priorSet=new Set(old),nextSet=new Set(next),rank=new Map(next.map((chunk,i)=>[chunk,i]));
    const dirty=new Set<Chunk>();
    const mark=(bucket:Chunk|Chunk[]|undefined)=>{
      if(Array.isArray(bucket))for(const c of bucket)dirty.add(c);
      else if(bucket)dirty.add(bucket);
    };
    const remove=(owners:Owners,keys:string[],chunk:Chunk)=>{
      for(const k of chunk.legacy?new Set(keys):keys){
        const before=owners.get(k);
        if(before===chunk){owners.delete(k);continue;}
        if(Array.isArray(before)){
          mark(before);
          const i=before.indexOf(chunk);
          if(i>=0)before.splice(i,1);
          if(before.length===1)owners.set(k,before[0]);
          else if(!before.length)owners.delete(k);
        }
      }
    };
    const add=(owners:Owners,keys:string[],chunk:Chunk)=>{
      for(const k of chunk.legacy?new Set(keys):keys){
        const before=owners.get(k);
        if(before!==undefined){mark(before);dirty.add(chunk);}
        if(before===undefined)owners.set(k,chunk);
        else if(Array.isArray(before))before.push(chunk);
        else owners.set(k,[before,chunk]);
      }
    };
    for(const c of old)if(!nextSet.has(c)){
      remove(this.#pointOwners,c.pointKeys,c);remove(this.#segmentOwners,c.segmentKeys,c);
    }
    for(const c of next)if(!priorSet.has(c)){
      add(this.#pointOwners,c.pointKeys,c);add(this.#segmentOwners,c.segmentKeys,c);
    }
    // Reordering already-cached objects may change the first-source winner.
    // Refilter the retained raw rows without re-extracting their geometry.
    let last=-1;
    for(const c of old)if(nextSet.has(c)){
      const index=rank.get(c)!;
      if(index<last){for(const chunk of next)dirty.add(chunk);break;}
      last=index;
    }
    const wins=(owners:Owners,k:string,chunk:Chunk)=>{
      const bucket=owners.get(k);
      if(!Array.isArray(bucket))return bucket===chunk;
      const own=rank.get(chunk)!;
      return bucket.every(other=>rank.get(other)!>=own);
    };
    for(const chunk of dirty)if(nextSet.has(chunk)&&!chunk.legacy){
      // Preserve source order and exact legacy-first dedup semantics. Never
      // remove a point of a different kind at the same coordinate.
      const points=chunk.raw.points.filter((_,i)=>wins(this.#pointOwners,chunk.pointKeys[i],chunk));
      const segments=chunk.raw.segments.filter((_,i)=>wins(this.#segmentOwners,chunk.segmentKeys[i],chunk));
      chunk.accepted={points,segments};
    }
    this.#chunks=next;
    const pointRuns=next.map(c=>c.accepted.points),segmentRuns=next.map(c=>c.accepted.segments);
    const points=flatten(pointRuns),segments=flatten(segmentRuns);
    composeSnapPointIndex(points,pointRuns);composeSegmentIndex(segments,segmentRuns);
    composePencilReferences(segments,next.map(c=>c.raw.segments));
    return {points,segments};
  }
}
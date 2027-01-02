import {Matrix4,Ray,type Camera} from "three";
import type {ExactBatchSelectionV2} from "../app/exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {collectExactSnapChunkV2,exactSnapPointKeyV2,exactSnapSegmentKeyV2} from "./exactInteractionV2";
import type {PaneRect,SnapCandidate,SnapSegment} from "./osnap";
import {composeSnapPointIndex,prepareSnapPointIndex,visitSnapPointAperture} from "./snapPointIndex";
import {composeSegmentIndex,prepareSegmentIndex,visitSegmentAperture} from "./snapSegmentIndex";

export type ExactCopySnapSource={view:KernelReadProjectionV2;selection:ExactBatchSelectionV2};
type OccurrenceSnaps=(view:KernelReadProjectionV2,id:string)=>KernelReadProjectionV2|undefined;
type Rows={points:SnapCandidate[];segments:SnapSegment[]};
type SourceRun={rows:Rows;stations:Map<string,Rows>};
const sources=new WeakMap<ExactCopySnapSource,SourceRun>();
const staged=new WeakMap<InteractiveSessionState,Rows>();
function sourceRows(source:ExactCopySnapSource,occurrence?:OccurrenceSnaps):SourceRun|undefined{
  const found=sources.get(source);
  if(found)return found;
  const {view,selection}=source;
  const rows=collectExactSnapChunkV2({...view,caches:selection.bodies,curveCaches:selection.curves,pointCaches:selection.points??[]});
  // Only actual visible occurrence members, with their composed display
  // placement; do not infer endpoints from the detached ghost triangle mesh.
  for(const id of selection.instances??[]){
    const native=occurrence?.(view,id);
    if(!native)return;
    const member=collectExactSnapChunkV2(native);
    for(const p of member.points)rows.points.push(p);
    for(const s of member.segments)rows.segments.push(s);
  }
  prepareSnapPointIndex(rows.points);prepareSegmentIndex(rows.segments);
  const run={rows,stations:new Map<string,Rows>()};
  sources.set(source,run);
  return run;
}
function translateStation(source:Rows,dx:number,dy:number,dz:number):Rows{
  const translate=(p:SnapCandidate["point"]):SnapCandidate["point"]=>[p[0]+dx,p[1]+dy,p[2]+dz];
  const points=source.points.map(p=>({...p,point:translate(p.point)}));
  // A preview edge is not an authored Pencil reference.
  const segments=source.segments.map(s=>({a:translate(s.a),b:translate(s.b),closedCurve:false}));
  prepareSnapPointIndex(points);prepareSegmentIndex(segments);
  return {points,segments};
}
function appendUnique<T>(rows:T[],keys:Set<string>,key:(row:T)=>string,output:T[],runs:T[][]){
  const unique=rows.filter(row=>{const k=key(row);if(keys.has(k))return false;keys.add(k);return true;});
  // Preserve unchanged translated row/index ownership where there are no
  // coincident stations; only re-index the smaller actual overlapping subset.
  const run=unique.length===rows.length?rows:unique;
  if(run.length){runs.push(run);for(const row of run)output.push(row);}
}
/** Fixed Copy stations alone provide command-local snap geometry. The moving
 * cursor ghost is never an input. Unchanged stations reuse actual translated
 * records and indices; pointer moves reuse the immutable session's aggregate. */
export function stagedCopySnaps(session:InteractiveSessionState|undefined,occurrence?:OccurrenceSnaps):Rows|undefined{
  if(session?.commandName!=="Copy"||!session.exactCopySnapSource||session.pickedPoints.length<2){
    // Undo of the only station releases its index even while Copy is active.
    if(session?.exactCopySnapSource)sources.get(session.exactCopySnapSource)?.stations.clear();
    return;
  }
  const found=staged.get(session);
  if(found)return found;
  const source=sourceRows(session.exactCopySnapSource,occurrence);
  if(!source)return;
  const points:SnapCandidate[]=[],segments:SnapSegment[]=[];
  const pointKeys=new Set<string>(),segmentKeys=new Set<string>();
  const pointRuns:SnapCandidate[][]=[],segmentRuns:SnapSegment[][]=[];
  const previous=source.stations,next=new Map<string,Rows>();
  const [base,...stations]=session.pickedPoints;
  for(const station of stations){
    const dx=station[0]-base[0],dy=station[1]-base[1],dz=station[2]-base[2];
    if(dx===0&&dy===0&&dz===0)continue; // the native resident already supplies these
    const key=[dx,dy,dz].join(",");
    const run=previous.get(key)??translateStation(source.rows,dx,dy,dz);
    next.set(key,run);
    appendUnique(run.points,pointKeys,exactSnapPointKeyV2,points,pointRuns);
    appendUnique(run.segments,segmentKeys,exactSnapSegmentKeyV2,segments,segmentRuns);
  }
  source.stations=next;
  composeSnapPointIndex(points,pointRuns);composeSegmentIndex(segments,segmentRuns);
  const rows={points,segments};staged.set(session,rows);return rows;
}

export type StagedCopySnapQuery={
  points?:SnapCandidate[];segments?:SnapSegment[];
  visitPoints?:(camera:Camera,pane:PaneRect,x:number,y:number,radius:number,accept:(candidate:SnapCandidate)=>void)=>void;
  visitSegments?:(ray:Ray,pixels:()=>number,perspScale:number,orthoScale:number,accept:(segment:SnapSegment)=>void)=>void;
};
const queries=new WeakMap<InteractiveSessionState,StagedCopySnapQuery>();
// This is an algorithm switch, never an admission limit. A large fan-out
// visits the unchanged source spatial index with an inverse translation,
// materializing only the visible aperture hits at their true world points.
const STREAMING_ROWS=200_000;
export function stagedCopySnapQuery(session:InteractiveSessionState|undefined,occurrence?:OccurrenceSnaps):StagedCopySnapQuery|undefined{
  if(session?.commandName!=="Copy"||!session.exactCopySnapSource||session.pickedPoints.length<2){
    stagedCopySnaps(session,occurrence);return;
  }
  const found=queries.get(session);
  if(found)return found;
  const source=sourceRows(session.exactCopySnapSource,occurrence);
  if(!source)return;
  const {rows}=source;
  if((rows.points.length+rows.segments.length)*(session.pickedPoints.length-1)<=STREAMING_ROWS){
    const query=stagedCopySnaps(session,occurrence);if(query)queries.set(session,query);return query;
  }
  // Previously materialized rows need not remain in the active source's
  // station cache after switching to an indexed streaming representation.
  source.stations.clear();
  prepareSnapPointIndex(rows.points,true);prepareSegmentIndex(rows.segments,true);
  const [base,...stations]=session.pickedPoints;
  const deltas=stations.map(p=>[p[0]-base[0],p[1]-base[1],p[2]-base[2]] as const).filter(d=>d.some(v=>v!==0));
  const query:StagedCopySnapQuery={
    visitPoints(camera,pane,x,y,radius,accept){
      const shifted=camera.clone(false),translation=new Matrix4(),seen=new Set<string>();
      for(const [dx,dy,dz] of deltas){
        shifted.matrixWorldInverse.copy(camera.matrixWorldInverse).multiply(translation.makeTranslation(dx,dy,dz));
        visitSnapPointAperture(rows.points,shifted,pane,x,y,radius,p=>{
          const row:SnapCandidate={...p,point:[p.point[0]+dx,p.point[1]+dy,p.point[2]+dz]};
          const key=exactSnapPointKeyV2(row);if(!seen.has(key)){seen.add(key);accept(row);}
        });
      }
    },
    visitSegments(ray,pixels,perspScale,orthoScale,accept){
      const shifted=new Ray(),seen=new Set<string>();
      for(const [dx,dy,dz] of deltas){
        shifted.copy(ray);shifted.origin.set(ray.origin.x-dx,ray.origin.y-dy,ray.origin.z-dz);
        visitSegmentAperture(rows.segments,shifted,pixels,perspScale,orthoScale,s=>{
          const row:SnapSegment={a:[s.a[0]+dx,s.a[1]+dy,s.a[2]+dz],b:[s.b[0]+dx,s.b[1]+dy,s.b[2]+dz],closedCurve:false};
          const key=exactSnapSegmentKeyV2(row);if(!seen.has(key)){seen.add(key);accept(row);}
        });
      }
    },
  };
  queries.set(session,query);return query;
}

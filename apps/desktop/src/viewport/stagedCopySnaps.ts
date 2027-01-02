import type {ExactBatchSelectionV2} from "../app/exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "../app/kernelReadProjectionV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {collectExactSnapChunkV2,exactSnapPointKeyV2,exactSnapSegmentKeyV2} from "./exactInteractionV2";
import type {SnapCandidate,SnapSegment} from "./osnap";
import {composeSnapPointIndex,prepareSnapPointIndex} from "./snapPointIndex";
import {composeSegmentIndex,prepareSegmentIndex} from "./snapSegmentIndex";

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

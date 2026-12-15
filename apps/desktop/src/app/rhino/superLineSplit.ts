import type { CurveData } from "../../types/blueprint";
import { crossPt, dotPt, lengthPt, scalePt, subPt, toPt, toVec3, type Pt } from "../../core/geometry/math";

export type SuperLineEdgeReceipt = Readonly<{curve:CurveData; segmentIndex:number; point:Pt}>;

function validLine(curve:CurveData):curve is CurveData & {id:string;layer:string} {
  return !!curve.id && !!curve.layer && curve.kind==="Line" && !curve.closed &&
    !curve.bakeSource && curve.points.length===2 &&
    curve.points.every(p=>[p.x,p.y,p.z].every(Number.isFinite));
}
const equal=(a:Pt,b:Pt)=>a.every((v,i)=>v===b[i]);
const geometry=(curve:CurveData)=>curve.points.map(p=>toPt(p).join(",")).join(";");

/** IDs stay recognizable through Undo's detached ordinary scene snapshots.
 * A scope change, non-authored ID, or a transformed replacement revokes
 * eligibility until the exact authored geometry is restored by history. */
export function createSuperLineAuthority() {
  let owner:object|undefined;
  const byId=new Map<string,Set<string>>();
  function scope(session:object) {
    if(owner===session)return;
    owner=session;byId.clear();
  }
  return {
    record(session:object,curve:CurveData) {
      scope(session);
      if(!validLine(curve))return;
      const shapes=byId.get(curve.id)??new Set<string>();
      shapes.add(geometry(curve));byId.set(curve.id,shapes);
    },
    owns(session:object,curve:CurveData) {
      scope(session);
      return validLine(curve)&&!!byId.get(curve.id)?.has(geometry(curve));
    },
  };
}
type SplitPlan =
  | {kind:"interior-split";curves:CurveData[];lineage:{oldId:string;ids:[string,string,string];points:[Pt,Pt]}}
  | {kind:"overlap"|"id-conflict"|"unauthorized-overlap"}
  | {kind:"split";curves:CurveData[];lineage:{oldId:string;firstId:string;secondId:string;point:Pt}};
type Scope = {
  curves:readonly CurveData[];
  canEdit(curve:CurveData):boolean;
  nextName(name:string):string;
  /** Global scene/proxy owner IDs, computed only when a split is attempted. */
  modelIds?:ReadonlySet<string>;
};

/** Only one explicitly authored standalone Line and a real endpoint receipt.
 * Returns detached geometry, never writes the document or touches a reference guide. */
export function planSuperLineSplit(
  scope:Scope,
  stroke:CurveData,
  receipt:SuperLineEdgeReceipt,
  endpoint:0|1,
  oppositeReceipt?:SuperLineEdgeReceipt,
):SplitPlan|null {
  const source=receipt.curve;
  if(receipt.segmentIndex!==0||!validLine(source)||!validLine(stroke)||source===stroke||
      (!oppositeReceipt&&!scope.canEdit(source))||
      receipt.point.length!==3||!receipt.point.every(Number.isFinite)||
      scope.curves.filter(c=>c.id===source.id).length!==1||!scope.curves.includes(source)||
      !equal(toPt(stroke.points[endpoint]!),receipt.point))return null;
  const idsConflict=()=>scope.curves.some(c=>c.id===stroke.id)||scope.modelIds?.has(source.id)||
    scope.modelIds?.has(stroke.id);
  if(!oppositeReceipt&&idsConflict())return {kind:"id-conflict"};
  const [a,b]=source.points.map(toPt),p=receipt.point;
  const edge=subPt(b!,a!),length=lengthPt(edge);
  if(!(length>0&&Number.isFinite(length)))return null;
  const dir=scalePt(edge,1/length);
  const isInterior=(point:Pt)=>{
    if(point.length!==3||!point.every(Number.isFinite)) return false;
    const local=subPt(point,a!),t=dotPt(local,dir)/length;
    return Number.isFinite(t)&&t>1e-6&&t<1-1e-6&&
      lengthPt(crossPt(local,dir))<=64*Number.EPSILON*Math.max(1,length)&&
      point.every((v,k)=>a![k]!==b![k]||a![k]===v);
  };
  // Certify current 3D geometry independently of the pick radius. Reject
  // endpoint slivers (any ordinary End hit still draws without a split).
  if(!isInterior(p))return null;
  const q=toPt(stroke.points[endpoint===0?1:0]!);
  const leg=subPt(q,p),legLength=lengthPt(leg);
  if(!(legLength>1e-12&&Number.isFinite(legLength)))return null;
  if(lengthPt(crossPt(leg,dir))<=64*Number.EPSILON*Math.max(1,legLength)){
    // Without a fresh second receipt, retain the existing overlap refusal.
    if(oppositeReceipt?.curve!==source||oppositeReceipt.segmentIndex!==0||
        !equal(q,oppositeReceipt.point)||!isInterior(q)||
        Math.abs(dotPt(leg,dir))/length<=1e-6)return scope.canEdit(source)?{kind:"overlap"}:null;
    if(!scope.canEdit(source))return {kind:"unauthorized-overlap"};
    if(idsConflict())return {kind:"id-conflict"};
    const [lo,hi]=dotPt(leg,dir)>0?[p,q]:[q,p];
    const idAt=(point:Pt)=>source.id+"/superline/"+point.join(",");
    const ids:[string,string,string]=[source.id,idAt(lo),idAt(hi)];
    if(new Set(ids).size!==3||ids.slice(1).some(id=>id===stroke.id||
       scope.curves.some(c=>c.id===id)||scope.modelIds?.has(id)))return {kind:"id-conflict"};
    const pieces:CurveData[]=[
      {...source,points:[{...source.points[0]!},toVec3(lo)]},
      {...source,id:ids[1],name:scope.nextName((source.name||"Line")+" middle"),points:[toVec3(lo),toVec3(hi)]},
      {...source,id:ids[2],name:scope.nextName((source.name||"Line")+" end"),points:[toVec3(hi),{...source.points[1]!}]},
    ];
    return {kind:"interior-split",curves:scope.curves.flatMap(c=>c===source?pieces:[c]),
      lineage:{oldId:source.id,ids,points:[[...lo],[...hi]]}};
  }
  if(oppositeReceipt)return null;
  // Canonical parent-start retains the original object ID. The other ID derives
  // from the exact junction (not pixels, elapsed time, or click direction).
  const childId=source.id+"/superline/"+p.join(",");
  if(childId===stroke.id||scope.curves.some(c=>c.id===childId)||
    scope.modelIds?.has(childId))return {kind:"id-conflict"};
  const first={...source,points:[{...source.points[0]!},toVec3(p)]};
  const second={...source,id:childId,name:scope.nextName(source.name||"Line"),points:[toVec3(p),{...source.points[1]!}]};
  return {
    kind:"split",curves:[...scope.curves.flatMap(c=>c===source?[first,second]:[c]),stroke],
    lineage:{oldId:source.id,firstId:source.id,secondId:childId,point:[...p]},
  };
}

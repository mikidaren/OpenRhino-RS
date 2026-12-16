import { addPt, crossPt, dotPt, lengthPt, scalePt, subPt, toVec3, type Pt } from "./math";
import { rectangularCorners } from "./rectangleSurface";

type Four<T> = readonly [T,T,T,T];
type Pair<T> = readonly [T,T];

/** Supplied by the editing owner's authority. Do not infer this tag or IDs
 * from a mesh name, coordinate coincidence, or imported tessellation. */
export interface RectangleDividerSource {
  kind:"native-rectangle"|"imported";
  ownerId:string;
  regionId:string;
  corners:Four<Pt>;
  cornerIds:Four<string>;
  outerEdgeIds:Four<string>;
}
export interface RectangleDividerAnchor {
  edgeId:string;
  /** Parameter on the directed native outer edge, not from a trim ray. */
  t:number;
  point:Pt;
}
export interface RectangleDividerIds {
  /** Allocated by the caller, in canonical outer edge order (ascending). */
  newVertices:Pair<string>;
  splitEdges:Pair<Pair<string>>;
  dividerEdge:string;
  newRegions:Pair<string>;
}
type Edge = {id:string;from:string;to:string};
type Coedge = {edgeId:string;reversed:boolean};
type AreaRegion = {id:string;area:number;loop:Coedge[]};

const next = (edge:number) => (edge+1)%4;
const keysUnique = (ids:readonly string[]) =>
  ids.every(id=>typeof id==="string"&&id.length>0)&&new Set(ids).size===ids.length;
const fwd = (edgeId:string):Coedge=>({edgeId,reversed:false});
const edge = (id:string,from:string,to:string):Edge=>({id,from,to});

/** Returns the canonical point on an already-authoritative directed rim.
 * Authentication of the picked owner/edge remains the editor's job. */
export function certifyRectangleDividerContact(corners:Four<Readonly<Pt>>,edgeIds:Four<string>,a:RectangleDividerAnchor) {
  const i=edgeIds.indexOf(a.edgeId);
  // Avoid near-corner slivers; first support is strictly interior-to-interior.
  if(i<0||!Number.isFinite(a.t)||a.t<=1e-6||a.t>=1-1e-6||
    !Array.isArray(a.point)||a.point.length!==3||!a.point.every(Number.isFinite))return null;
  const start=[...corners[i]!] as Pt,end=[...corners[next(i)]!] as Pt,d=subPt(end,start);
  const expected=addPt(start,scalePt(d,a.t));
  if(!expected.every((v,k)=>{
    // A fixed world component must stay exact. Else allow only a small
    // numerical rounding allowance for the authoritative edge evaluation.
    const actual=a.point[k]!;
    return start[k]===end[k]?actual===v:
      Math.abs(actual-v)<=4*Number.EPSILON*Math.max(1,Math.abs(v),Math.abs(actual));
  })||expected.every((v,k)=>v===start[k])||expected.every((v,k)=>v===end[k]))return null;
  return {i,point:expected};
}

/** Proposes one same-owner split; no scene, preview, geometry, or file writes.
 * Existing perimeter edges not touched by the divider retain their IDs.
 * One unique divider is used in opposite directions by the two new loops. */
export function proveNativeRectangleDivider(source:RectangleDividerSource,
    first:RectangleDividerAnchor,second:RectangleDividerAnchor,ids:RectangleDividerIds) {
  if(source.kind!=="native-rectangle"||!keysUnique([source.ownerId,source.regionId])||
    !keysUnique([...source.cornerIds,...ids.newVertices])||
    !keysUnique([...source.outerEdgeIds,...ids.splitEdges[0],...ids.splitEdges[1],ids.dividerEdge])||
    !keysUnique([source.regionId,...ids.newRegions]))return null;
  const corners=rectangularCorners(source.corners.map(toVec3));
  if(!corners)return null;
  const p=certifyRectangleDividerContact(corners,source.outerEdgeIds,first),q=certifyRectangleDividerContact(corners,source.outerEdgeIds,second);
  if(!p||!q||p.i===q.i)return null;
  const [a,b]=p.i<q.i?[p,q]:[q,p];
  const plusA=next(a.i),plusB=next(b.i);
  const left=ids.splitEdges[0],right=ids.splitEdges[1], [va,vb]=ids.newVertices;
  const axis=crossPt(subPt(corners[1],corners[0]),subPt(corners[3],corners[0]));
  const full=lengthPt(axis);
  if(!(full>0&&Number.isFinite(full)))return null;
  const normal=scalePt(axis,1/full);
  // Walk the perimeter in winding order. Adjacent cuts leave zero
  // untouched edges on the triangle and two on the pentagon.
  function arc(from:number,to:number) {
    const edges:number[]=[];
    for(let i=next(from);i!==to;i=next(i))edges.push(i);
    return edges;
  }
  const ab=arc(a.i,b.i),ba=arc(b.i,a.i);
  function rimArea(points:Pt[]) {
    const origin=points[0]!;
    let area=0;
    for(let i=1;i+1<points.length;i++){
      area+=dotPt(crossPt(subPt(points[i]!,origin),subPt(points[i+1]!,origin)),normal)/2;
    }
    return area;
  }
  const areaA=rimArea([a.point,...ab.map(i=>corners[i]!),corners[b.i]!,b.point]);
  const areaB=rimArea([b.point,...ba.map(i=>corners[i]!),corners[a.i]!,a.point]);
  const originalArea=rimArea(corners);
  if(!(areaA>originalArea*1e-6&&areaB>originalArea*1e-6&&
    Math.abs(areaA+areaB-originalArea)<=originalArea*1e-9))return null;
  const regions:Pair<AreaRegion>=[
    {id:ids.newRegions[0],area:areaA,loop:[
      fwd(left[1]),...ab.map(i=>fwd(source.outerEdgeIds[i]!)),fwd(right[0]),{edgeId:ids.dividerEdge,reversed:true},
    ]},
    {id:ids.newRegions[1],area:areaB,loop:[
      fwd(right[1]),...ba.map(i=>fwd(source.outerEdgeIds[i]!)),fwd(left[0]),fwd(ids.dividerEdge),
    ]},
  ];
  return {
    ownerId:source.ownerId,replacedRegionId:source.regionId,
    newVertices:[{id:va,point:a.point},{id:vb,point:b.point}],
    untouchedEdgeIds:source.outerEdgeIds.filter((_,i)=>i!==a.i&&i!==b.i),
    lineage:[
      {oldEdgeId:source.outerEdgeIds[a.i]!,replacements:[edge(left[0],source.cornerIds[a.i]!,va),edge(left[1],va,source.cornerIds[plusA]!)]},
      {oldEdgeId:source.outerEdgeIds[b.i]!,replacements:[edge(right[0],source.cornerIds[b.i]!,vb),edge(right[1],vb,source.cornerIds[plusB]!)]},
    ],
    divider:edge(ids.dividerEdge,va,vb),
    regions,
  };
}

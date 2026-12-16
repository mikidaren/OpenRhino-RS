import type {MixedCadRecord} from "./mixedCadCalibrationSource";
import {
  CONTOUR_EPS,directedArea,dxfArcSweep,dxfArcVector,mixedContourContains,
  mixedSegmentsClear,minus,norm,type DirectedSegment,type P3,type Segment,type XY,
} from "./mixedContourGeometry";

const MAX_GEOMETRY=2048,MAX_SCOPES=64,MAX_SCOPE_EDGES=256,MAX_RINGS=32;
const STATE="read-only-geometry-evidence" as const;
type GeometryRecord=Exclude<MixedCadRecord,{kind:"TEXT"}>;
export type ContourCalibration=Readonly<{rawLength:number;knownMetres:number;metresPerRawUnit:number}>;
export type MixedContourRecordRef=Readonly<{record:number;handle?:string;type:"LINE"|"ARC"}>;
type EdgeBase=Readonly<{source:MixedContourRecordRef;startMetres:P3;endMetres:P3;reversed:boolean}>;
export type MixedContourEdge=EdgeBase & (
  | Readonly<{kind:"LINE"}>
  | Readonly<{kind:"ARC";centerMetres:P3;radiusMetres:number;signedSweepRadians:number}>
);
export type MixedContourRing=Readonly<{edges:readonly MixedContourEdge[];areaSquareMetres:number;
  orientation:"CCW"|"CW"}>;
export type MixedContourCandidate=Readonly<{
  id:string;outer:MixedContourRing;holes:readonly MixedContourRing[];netAreaSquareMetres:number;
}>;
export type MixedContourBlockReason="open-or-branched"|"scope-boundary"|"contact-or-uncertain"|
  "unrepresentable-geometry"|"nested-island"|"scope-budget";
export type MixedContourScope=Readonly<{
  layer:string; elevationMetres:number|null;recordCount:number;
}> & (
  | Readonly<{status:"eligible";candidates:readonly MixedContourCandidate[]}>
  | Readonly<{status:"blocked";reason:MixedContourBlockReason}>
);
export type MixedCadContourEvidence=Readonly<{
  schema:"tomo.mixed-dxf-contours/1";mode:typeof STATE;authority:"none";
  calibration:ContourCalibration;
  text:Readonly<{recordCount:number;role:"display-only";contentIncluded:false}>;
}> & (
  | Readonly<{status:"complete";scopes:readonly MixedContourScope[]}>
  | Readonly<{status:"unavailable";reason:"source-inventory"|"calibration"|"drawing-budget"}>
);

type Vertex={raw:XY;world:P3;normal:XY;edges:Edge[]};
type Edge={record:GeometryRecord;a:Vertex;b:Vertex;geometry:Segment};
type ArcRaw=Readonly<{center:P3;radius:number;angle:number;sweep:number}>;
type RawEdge={record:GeometryRecord;from:P3;to:P3;arc?:ArcRaw};
type RawScope={layer:string;z:number;edges:RawEdge[]};
type Use={edge:Edge;reversed:boolean};
type Ring={uses:Use[];geometry:DirectedSegment[];area:number};
const compareText=(a:string,b:string)=>a<b?-1:a>b?1:0;
const xy=(p:P3):XY=>[p[0],p[1]];
const xyKey=(p:readonly number[])=>p[0]+","+p[1];
const keyOf=(layer:string,z:number)=>JSON.stringify([layer,z]);
const across=(edge:Edge,v:Vertex)=>edge.a===v?edge.b:edge.a;
const direction=({edge,reversed}:Use)=>reversed?edge.b:edge.a;
function rawEdge(record:GeometryRecord):RawEdge|null {
  if(record.kind==="LINE"){
    if(!record.start.every(Number.isFinite)||!record.end.every(Number.isFinite)||record.start[2]!==record.end[2]||
       xyKey(record.start)===xyKey(record.end)) return null;
    return {record,from:record.start,to:record.end};
  }
  const {center,radius,startDegrees,endDegrees}=record;
  const sweep=dxfArcSweep(startDegrees,endDegrees);
  if(!center.every(Number.isFinite)||!Number.isFinite(radius)||!(radius>0)||
     !(startDegrees>=0&&startDegrees<=360&&endDegrees>=0&&endDegrees<=360)||
     !(sweep>0&&sweep<2*Math.PI-1e-6)) return null;
  const endpoint=(degrees:number):P3=>{
    const unit=dxfArcVector(degrees);
    return [center[0]+radius*unit[0],center[1]+radius*unit[1],center[2]];
  };
  const from=endpoint(startDegrees),to=endpoint(endDegrees);
  if(!from.every(Number.isFinite)||!to.every(Number.isFinite)||xyKey(from)===xyKey(to)) return null;
  return {record,from,to,arc:{center,radius,angle:(startDegrees%360)*Math.PI/180,sweep}};
}
const metric=(p:P3,k:number):P3=>[p[0]*k,p[1]*k,p[2]*k];

function reviewScope(scope:RawScope,k:number,projectionOwners:ReadonlyMap<string,ReadonlySet<string>>):MixedContourScope {
  const z=scope.z*k,base={layer:scope.layer,elevationMetres:Number.isFinite(z)?z:null,recordCount:scope.edges.length};
  const refuse=(reason:MixedContourBlockReason):MixedContourScope=>({...base,status:"blocked",reason});
  if(scope.edges.length>MAX_SCOPE_EDGES) return refuse("scope-budget");
  const anchor=xy(scope.edges[0]!.from);
  let scale=0;
  for(const raw of scope.edges){
    for(const p of [xy(raw.from),xy(raw.to)]){
      scale=Math.max(scale,Math.abs(p[0]-anchor[0]),Math.abs(p[1]-anchor[1]));
    }
    if(raw.arc) scale=Math.max(scale,Math.abs(raw.arc.center[0]-anchor[0])+raw.arc.radius,
      Math.abs(raw.arc.center[1]-anchor[1])+raw.arc.radius);
  }
  const scaleMetres=scale*k;
  if(!(scale>0&&Number.isFinite(scale)&&scaleMetres>0&&Number.isFinite(scaleMetres)&&Number.isFinite(z)))
    return refuse("unrepresentable-geometry");
  const normal=(p:XY):XY=>[(p[0]-anchor[0])/scale,(p[1]-anchor[1])/scale];
  const vertices=new Map<string,Vertex>(),metricKeys=new Set<string>();
  function vertex(p:P3):Vertex|null{
    const key=xyKey(p);
    const present=vertices.get(key);
    if(present) return present;
    const world=metric(p,k),mkey=xyKey(world);
    if(!world.every(Number.isFinite)||metricKeys.has(mkey)) return null;
    metricKeys.add(mkey);
    const newVertex={raw:xy(p),world,normal:normal(xy(p)),edges:[]};
    vertices.set(key,newVertex);
    return newVertex;
  }
  const edges:Edge[]=[];
  for(const raw of scope.edges){
    const a=vertex(raw.from),b=vertex(raw.to);
    if(!a||!b||norm(minus(a.normal,b.normal))<=32*CONTOUR_EPS) return refuse("unrepresentable-geometry");
    const arc=raw.arc?{center:normal(xy(raw.arc.center)),radius:raw.arc.radius/scale,
      angle:raw.arc.angle,sweep:raw.arc.sweep}:undefined;
    if(arc && !(arc.radius>32*CONTOUR_EPS && Number.isFinite(raw.arc!.radius*k) && raw.arc!.radius*k>0 &&
      metric(raw.arc!.center,k).every(Number.isFinite))) return refuse("unrepresentable-geometry");
    const edge={record:raw.record,a,b,geometry:{kind:arc?"arc" as const:"line" as const,from:a.normal,to:b.normal,arc}};
    edges.push(edge);a.edges.push(edge);b.edges.push(edge);
  }
  const irregular=[...vertices.values()].filter(v=>v.edges.length!==2);
  if(irregular.length) return refuse(irregular.some(v=>v.edges.length===1 &&
    (projectionOwners.get(xyKey(v.raw))?.size??0)>1) ? "scope-boundary":"open-or-branched");

  // Multiple contours in a scope must neither touch one another nor touch
  // themselves except at their explicitly shared graph endpoints.
  for(let i=0;i<edges.length;i++) for(let j=i+1;j<edges.length;j++){
    const a=edges[i]!,b=edges[j]!;
    const shared=[a.a,a.b].filter(v=>v===b.a||v===b.b).map(v=>v.normal);
    if(!mixedSegmentsClear(a.geometry,b.geometry,shared)) return refuse("contact-or-uncertain");
  }

  const visited=new Set<Edge>(),rings:Ring[]=[];
  for(const seed of edges){
    if(visited.has(seed)) continue;
    const uses:Use[]=[];
    let current=seed.a,next=seed;
    do{
      if(visited.has(next)) return refuse("open-or-branched");
      visited.add(next);
      uses.push({edge:next,reversed:next.b===current});
      current=across(next,current);
      next=current.edges[0]===next ? current.edges[1]! : current.edges[0]!;
    }while(current!==seed.a);
    if(uses.length<2) return refuse("unrepresentable-geometry");
    const geometry=uses.map(({edge,reversed})=>({segment:edge.geometry,reversed}));
    const area=geometry.reduce((sum,edge)=>sum+directedArea(edge),0);
    if(!Number.isFinite(area)||Math.abs(area)<=16*CONTOUR_EPS) return refuse("unrepresentable-geometry");
    rings.push({uses,geometry,area});
    if(rings.length>MAX_RINGS) return refuse("scope-budget");
  }

  // A vertex of one ring may classify the entire ring against another:
  // their analytic boundaries were already proved disjoint.
  const containers:number[][]=rings.map(()=>[]);
  for(const [i,ring] of rings.entries()){
    const query=direction(ring.uses[0]!).normal;
    for(const [j,other] of rings.entries()){
      if(i===j) continue;
      const inside=mixedContourContains(other.geometry,query);
      if(inside===null) return refuse("contact-or-uncertain");
      if(inside) containers[i]!.push(j);
    }
    if(containers[i]!.length>1) return refuse("nested-island");
    const parent=containers[i]![0];
    if(parent!==undefined && Math.abs(rings[parent]!.area)<=Math.abs(ring.area)) return refuse("contact-or-uncertain");
  }

  const outputRing=(ring:Ring,orientation:"CCW"|"CW"):MixedContourRing=>{
    const forward=(ring.area>0)===(orientation==="CCW");
    const uses=forward?ring.uses:[...ring.uses].reverse().map(use=>({...use,reversed:!use.reversed}));
    const output=uses.map(({edge,reversed}):MixedContourEdge=>{
      const {record}=edge;
      const source={record:record.ordinal,type:record.kind,...(record.handle ? {handle:record.handle}:{})};
      const startMetres=(reversed?edge.b:edge.a).world, endMetres=(reversed?edge.a:edge.b).world;
      const baseEdge={source,startMetres,endMetres,reversed};
      if(record.kind==="LINE") return {...baseEdge,kind:"LINE"};
      return {...baseEdge,kind:"ARC",centerMetres:metric(record.center,k),radiusMetres:record.radius*k,
        signedSweepRadians:dxfArcSweep(record.startDegrees,record.endDegrees)*(reversed?-1:1)};
    });
    return {edges:output,orientation,areaSquareMetres:Math.abs(ring.area)*scaleMetres*scaleMetres};
  };

  const candidates:MixedContourCandidate[]=[];
  for(const [i,ring] of rings.entries()){
    if(containers[i]!.length!==0) continue;
    const outer=outputRing(ring,"CCW");
    const holes=rings.flatMap((hole,j)=>containers[j]![0]===i?[outputRing(hole,"CW")]:[]);
    const net=outer.areaSquareMetres-holes.reduce((total,hole)=>total+hole.areaSquareMetres,0);
    if(!Number.isFinite(net)||!(net>0)||net/outer.areaSquareMetres<=16*CONTOUR_EPS||
      holes.some(hole=>!Number.isFinite(hole.areaSquareMetres)||!(hole.areaSquareMetres>0)))
      return refuse("unrepresentable-geometry");
    // Original raw record ordinal is the ephemeral picker key. Never infer a
    // model object, architectural semantic or authorization from this value.
    const id="contour-"+Math.min(...outer.edges.map(e=>e.source.record));
    candidates.push({id,outer,holes,netAreaSquareMetres:net});
  }
  return {...base,status:"eligible",candidates};
}

/** Evidence only. This has no commit operation, serialized import receipt,
 * model object IDs, or height. The production seam calls it only from a
 * successful strict calibration. Records source original WCS, not tessellation. */
export function buildMixedCadContourEvidence(records:readonly MixedCadRecord[],measure:ContourCalibration):MixedCadContourEvidence {
  const calibration={rawLength:measure.rawLength,knownMetres:measure.knownMetres,metresPerRawUnit:measure.metresPerRawUnit};
  const text={recordCount:records.filter(r=>r.kind==="TEXT").length,role:"display-only" as const,contentIncluded:false as const};
  const base={schema:"tomo.mixed-dxf-contours/1" as const,mode:STATE,authority:"none" as const,calibration,text};
  const refuse=(reason:"source-inventory"|"calibration"|"drawing-budget"):MixedCadContourEvidence=>({...base,status:"unavailable",reason});
  const {rawLength,knownMetres,metresPerRawUnit:k}=calibration;
  if([rawLength,knownMetres,k].some(n=>!Number.isFinite(n)||!(n>0)) ||
     !(Math.abs((rawLength*k)/knownMetres-1)<=1e-9)) return refuse("calibration");
  if(records.length-text.recordCount>MAX_GEOMETRY) return refuse("drawing-budget");

  const scopes=new Map<string,RawScope>(),projectionOwners=new Map<string,Set<string>>();
  const ordinal=new Set<number>(),handles=new Set<string>(),caseLayer=new Map<string,string>();
  for(const record of records){
    if(!Number.isSafeInteger(record.ordinal)||record.ordinal<=0||ordinal.has(record.ordinal)||!record.layer ||
       (record.handle!==undefined && handles.has(record.handle))) return refuse("source-inventory");
    ordinal.add(record.ordinal);if(record.handle) handles.add(record.handle);
    if(record.kind==="TEXT") continue;
    const folded=record.layer.toLowerCase(),prior=caseLayer.get(folded);
    if(prior!==undefined && prior!==record.layer) return refuse("source-inventory");
    caseLayer.set(folded,record.layer);
    const edge=rawEdge(record);
    if(!edge) return refuse("source-inventory");
    const z=edge.from[2]||0,key=keyOf(record.layer,z);
    let scope=scopes.get(key);
    if(!scope){
      scope={layer:record.layer,z,edges:[]};scopes.set(key,scope);
      if(scopes.size>MAX_SCOPES) return refuse("drawing-budget");
    }
    scope.edges.push(edge);
    for(const p of [edge.from,edge.to]){
      const index=xyKey(p),owners=projectionOwners.get(index)??new Set<string>();
      owners.add(key);projectionOwners.set(index,owners);
    }
  }
  return {...base,status:"complete",scopes:[...scopes.values()].sort((a,b)=>compareText(a.layer,b.layer)||a.z-b.z)
    .map(scope=>reviewScope(scope,k,projectionOwners))};
}

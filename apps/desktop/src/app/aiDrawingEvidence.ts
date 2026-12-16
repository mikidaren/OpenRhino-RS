import { closedLineLoops,type ModelLineEvidence } from "../cad/closedLineLoops";
import type { CadImportOptions,CadParsedDocument,CadSceneImportResult } from "../cad/tomoCad";
import type { CurveData,TriMeshData } from "../types/blueprint";
import { extrudeCurveMesh } from "../core/geometry/meshBuilders";
import { projectPlanarRing,simple,turn } from "../core/geometry/planarRing";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { triangleMetrics } from "../core/geometry/triangleMetrics";
import { facadeBandFromDrawing,facadeBandMesh,facadeLayer } from "./facadeBand";
import { createAiEditTransaction } from "./aiEditTransaction";
import type { Pt } from "./types";
import { CAD_REFERENCE_EXTRUSION,drawingHeightAuthority,type DrawingHeightIntent } from "./drawingHeightAuthority";

const MAX_RECORDS=10_000, MAX_PROFILE=128, MAX_CANDIDATES=128, MAX_LINE_EVIDENCE=2048;

export type DrawingEvidence = Readonly<{
  file:string; sourceRecord:number; entityId:string; layer:string;
  declaredUnit:string; metreScale:number; originOffsetMetres:readonly number[];
  lineRecords?:readonly Readonly<{entityId:string;sourceRecord:number}>[];
}>;
type BoundCurve = {curve:CurveData; world:Pt[]};
type Source = BoundCurve & {evidence:DrawingEvidence; members:readonly BoundCurve[]};
export type CadDrawingBatch = {
  session:object; units:"declared"|"unverified"; profiles:ReadonlyMap<string,Source>; loops:readonly Source[];
  facadeEvidenceCounts?:ReadonlyMap<string,number>;
};

function coordinates(curve:CurveData):Pt[] {
  return curve.points.map(({x,y,z})=>[x,y,z]);
}
function same(a:Pt[],b:Pt[]) {
  return a.length===b.length && a.every((p,i)=>p.every((v,k)=>v===b[i]![k]));
}
function key(layer:string,points:Pt[]) {return JSON.stringify([layer,points]);}

/** Verify the ordinary import's exact source-to-scene correspondence.
 * Ordinal = record in the parser's model-space list, not a native handle.
 * No INSERT expansion, implicit units, deduplication or inferred arcs. */
export function captureCadDrawingBatch(session:object,fileName:string,doc:CadParsedDocument,
  opts:CadImportOptions,result:CadSceneImportResult):CadDrawingBatch|null {
  const metreScale=result.stats.scaleApplied;
  const file=fileName.replace(/[\x00-\x1f\x7f]/g,"").slice(0,256);
  if(!/\.dxf$/i.test(file)) return null;
  // A picker override makes an import possible, not a source measurement.
  // Pilot authority requires an unambiguous declared scale; calibration against
  // an explicit known length is a separate workflow.
  if(opts.unitScaleOverride!==undefined || doc.invalidUnitDeclaration ||
    !doc.insunits || !doc.unitLabel || doc.unitLabel==="Unitless")
    return {session,units:"unverified",profiles:new Map(),loops:[]};
  if(doc.entityBreakdown.INSERT || result.skippedMInsert ||
    doc.entities.length>MAX_RECORDS || result.curves.length>MAX_RECORDS ||
    !Number.isFinite(metreScale) || metreScale<=0) return null;
  const originOffsetMetres=Object.freeze(result.originOffset.map(x=>x*metreScale));
  if(originOffsetMetres.length!==3 || !originOffsetMetres.every(Number.isFinite)) return null;
  const byShape=new Map<string,CurveData|null>(), byLine=new Map<string,CurveData|null>();
  let candidates=0,lines=0;
  const model=(p:Pt)=>p.map((x,i)=>(x-result.originOffset[i]!)*metreScale) as Pt;
  for(const curve of result.curves){
    if(!curve.id || !curve.layer) continue;
    if(!curve.closed && curve.kind==="Line" && curve.points.length===2){
      if(++lines<=MAX_LINE_EVIDENCE){
        const sig=key(curve.layer,coordinates(curve));
        byLine.set(sig,byLine.has(sig) ? null : curve);
      }
    } else if(curve.closed && curve.kind==="Polyline" && curve.points.length>=4 &&
       curve.points.length<=MAX_PROFILE+1){
      if(++candidates>MAX_CANDIDATES) return null;
      const sig=key(curve.layer,coordinates(curve));
      byShape.set(sig,byShape.has(sig) ? null : curve);
    }
  }
  const profiles=new Map<string,Source>(),ambiguous=new Set<string>();
  const selectedLayers=opts.includeLayers ? new Set(opts.includeLayers) : null;
  const lineSources=new Map<string,BoundCurve & {sourceRecord:number}>();
  const lineEdges:ModelLineEvidence[]=[];
  const incompleteLineLayers=new Set<string>();
  const layerSpellings=new Map<string,string|null>();
  doc.entities.forEach((entity,index)=>{
    if(selectedLayers && !selectedLayers.has(entity.layer)) return;
    if(lines<=MAX_LINE_EVIDENCE){
      const folded=entity.layer.toLowerCase();
      if(!layerSpellings.has(folded)) layerSpellings.set(folded,entity.layer);
      else if(layerSpellings.get(folded)!==entity.layer) layerSpellings.set(folded,null);
      // Never claim a closed LINE boundary on a layer whose other geometry
      // is not represented in this certificate. Do not drop mismatched lines.
      if(entity.kind!=="LINE" || !entity.start || !entity.end || entity.start[2]!==entity.end[2])
        incompleteLineLayers.add(entity.layer);
      else {
        const world=[model(entity.start),model(entity.end)];
        const curve=byLine.get(key(entity.layer,world));
        if(!curve?.id || lineSources.has(curve.id)) incompleteLineLayers.add(entity.layer);
        else {
          lineSources.set(curve.id,{curve,world,sourceRecord:index+1});
          lineEdges.push({id:curve.id,layer:entity.layer,start:world[0]!,end:world[1]!});
        }
      }
    }
    const pts=entity.vertices;
    if(entity.kind!=="LWPOLYLINE" || !entity.closed || entity.lwPlane || !pts ||
       pts.length<3 || pts.length>MAX_PROFILE || pts.some(v=>v.bulge!==0 || v.p.length!==3 ||
       !v.p.every(Number.isFinite) || v.p[2]!==pts[0]!.p[2])) return;
    const world=pts.map(({p})=>model(p));
    if(world.some(point=>!point.every(Number.isFinite))) return;
    if(new Set(world.map(point=>point.join(","))).size!==world.length) return;
    world.push([...world[0]!] as Pt);
    const curve=byShape.get(key(entity.layer,world));
    if(!curve?.id) return;
    if(profiles.has(curve.id) || ambiguous.has(curve.id)){
      profiles.delete(curve.id);ambiguous.add(curve.id);return;
    }
    profiles.set(curve.id,{curve,world,members:[{curve,world}],evidence:Object.freeze({file,sourceRecord:index+1,entityId:curve.id,layer:entity.layer,
      declaredUnit:doc.unitLabel,metreScale,originOffsetMetres})});
  });
  const loops:Source[]=[];
  const report=closedLineLoops(lineEdges.filter(edge=>!incompleteLineLayers.has(edge.layer) &&
    layerSpellings.get(edge.layer.toLowerCase())!==null));
  for(const loop of report.loops){
    if(loop.points.length>MAX_PROFILE) continue;
    const members=loop.objectIds.map(id=>lineSources.get(id)!);
    const world=loop.points.map(point=>[...point] as Pt);
    world.push([...world[0]!] as Pt);
    // Virtual profile for the existing extrusion builder; never added to
    // the document, selection or save file.
    const curve:CurveData={kind:"Polyline",layer:loop.layer,closed:true,
      points:world.map(([x,y,z])=>({x,y,z}))};
    const lineRecords=Object.freeze(members.map(({curve,sourceRecord})=>
      Object.freeze({entityId:curve.id!,sourceRecord})));
    loops.push({curve,world,members,evidence:Object.freeze({file,layer:loop.layer,
      ...lineRecords[0]!,lineRecords,declaredUnit:doc.unitLabel,metreScale,originOffsetMetres})});
  }
  // Unknown raw records could include rejected evidence. The registered
  // bridge is an intentionally small clean DXF; it never bypasses such loss.
  const facadeEvidenceCounts=new Map<string,number>();
  if(!doc.unreadModelRecords?.total) for(const e of doc.entities) {
    const key=facadeLayer.exec(e.layer)?.[1];
    if(key) facadeEvidenceCounts.set(key,(facadeEvidenceCounts.get(key)??0)+1);
  }
  return {session,units:"declared",profiles,loops,facadeEvidenceCounts};
}

export type DrawingPreparation =
  | {kind:"blocked";reason:"selection"|"units"|"source"|"geometry"|"separation"|"component-bounds"|"facade-evidence";facadeReason?:string;loopCount?:number}
  | {kind:"facade";evidence:DrawingEvidence;sources:readonly DrawingEvidence[];span:number;thickness:number;
      lower:number;upper:number;holes:readonly (readonly number[])[];volume:number;cancel:()=>void;confirm:()=>boolean}
  | {kind:"height";evidence:DrawingEvidence;sources?:readonly DrawingEvidence[]}
  | {kind:"ready";extentKind:"reference-only";evidence:DrawingEvidence;sources?:readonly DrawingEvidence[];heightInput:string;heightMetres:number;baseZ:number;area:number;volume:number;
     cancel:()=>void;confirm:()=>boolean};

export interface DrawingScope {
  session:object; revision:number; batch:CadDrawingBatch|null;
  curveIds:readonly string[]; sceneCurves:CurveData[];
  unavailable:ReadonlySet<string>;
  registeredFacadeExperiment?:boolean;
}
/** Geometry can be sourced while the physical vertical extent is unknown.
 * Only an explicitly requested reference body can use a typed height. */
export function prepareDrawingExtrusion(input:string,read:()=>DrawingScope|null,
  publish:(candidates:TriMeshData[])=>boolean,intent:DrawingHeightIntent="component-model"):DrawingPreparation {
  const start=read();
  if(!start) return {kind:"blocked",reason:"selection"};
  const batch=start.batch?.session===start.session ? start.batch : null;
  if(batch?.units==="unverified") return {kind:"blocked",reason:"units"};
  const selected=new Set(start.curveIds);
  const own=(live:DrawingScope)=>{
    const unique=new Map<string,CurveData|null>();
    for(const c of live.sceneCurves) if(c.id) unique.set(c.id,unique.has(c.id) ? null : c);
    return (source:Source)=>source.members.every(({curve,world})=>!!curve.id &&
      unique.get(curve.id)===curve && !live.unavailable.has(curve.id) && same(coordinates(curve),world));
  };
  const sourceIsCurrent=own(start);
  const loops=batch?.loops.filter(sourceIsCurrent) ?? [];
  const reported=loops.length ? {loopCount:loops.length} : {};
  if(!selected.size || selected.size!==start.curveIds.length) return {kind:"blocked",reason:"selection",...reported};
  if(intent==="component-model" && start.registeredFacadeExperiment===true && batch && selected.size===1) {
    const capturedSelection=start.curveIds;
    const target=batch.profiles.get(capturedSelection[0]!);
    const tag=target && facadeLayer.exec(target.evidence.layer);
    if(target && tag) {
      const reject=(why:string)=>({kind:"blocked" as const,reason:"facade-evidence" as const,facadeReason:why});
      const evidence=facadeBandFromDrawing([...batch.profiles.values()],target.evidence.entityId);
      if(!evidence.ok) return reject(evidence.reason);
      const {spec,supporting}=evidence;
      if(batch.facadeEvidenceCounts?.get(tag[1]!)!==supporting.length) return reject("source");
      if(!supporting.every(sourceIsCurrent)) return reject("stale");
      const tx=createAiEditTransaction({
        readBinding(){
          const live=read();
          if(!live || live.registeredFacadeExperiment!==true || live.batch!==batch || live.curveIds!==capturedSelection || live.curveIds.length!==1 ||
            live.curveIds[0]!==target.evidence.entityId || !supporting.every(own(live))) return null;
          return {session:live.session,revision:live.revision,targetIds:supporting.map(s=>s.evidence.entityId)};
        },
        readDraft:()=>spec,
        commit:publish,
      });
      let volume=0;
      const plan=tx.begin()?.prepare(draft=>{
        const mesh=facadeBandMesh(draft,target.evidence.layer);
        if(!mesh) return null;
        volume=triangleMetrics(mesh.positions,mesh.indices).signedVolume;
        return {preview:"drawing-matched-facade-band",patch:[mesh]};
      });
      if(!plan?.ok) return reject("geometry");
      return {kind:"facade",evidence:target.evidence,sources:supporting.map(s=>s.evidence),
        span:spec.u[1]-spec.u[0],thickness:spec.depth[1]-spec.depth[0],lower:spec.z[0],upper:spec.z[1],
        holes:spec.holes.map(h=>Object.freeze([...h])),volume,cancel:tx.invalidate,confirm:()=>tx.confirm(plan.ticket).ok};
    }
  }
  const profiles=start.curveIds.flatMap(id=>{
    const source=batch?.profiles.get(id);
    return source && sourceIsCurrent(source) ? [source] : [];
  });
  const matched=loops.filter(loop=>selected.size===1
    ? loop.members.some(({curve})=>selected.has(curve.id!))
    : loop.members.length===selected.size && loop.members.every(({curve})=>selected.has(curve.id!)));
  // Two independent modes: one certified LINE loop, or a selection of
  // top-level polylines. Never silently discard an unverified member.
  const sources=profiles.length===selected.size ? profiles : matched.length===1 ? matched : [];
  if(!sources.length) return {kind:"blocked",reason:selected.size===1 ? "source" : "selection",...reported};
  const evidence=sources[0]!.evidence,baseZ=sources[0]!.world[0]![2];
  const details=sources.length>1 ? {sources:Object.freeze(sources.map(s=>s.evidence))} : {};
  const bounds:{left:number;right:number;top:number;bottom:number}[]=[];
  const areas:number[]=[];
  for(const source of sources){
    const ring=source.world.slice(0,-1);
    if(source.evidence.layer!==evidence.layer || ring.some(p=>p[2]!==baseZ))
      return {kind:"blocked",reason:"separation"};
    // Conservative independence proof. Nested, touching and overlapping
    // bounds could indicate a hole or a compound profile, not separate solids.
    const xs=ring.map(p=>p[0]),ys=ring.map(p=>p[1]);
    const left=Math.min(...xs),right=Math.max(...xs),top=Math.max(...ys),bottom=Math.min(...ys);
    if(bounds.some(b=>left<=b.right && right>=b.left && bottom<=b.top && top>=b.bottom))
      return {kind:"blocked",reason:"separation"};
    bounds.push({left,right,top,bottom});
    const projected=projectPlanarRing(ring,ring.map((_,i)=>i));
    if(!projected.ok || !simple(projected.points)) return {kind:"blocked",reason:"geometry"};
    const area=projected.points.reduce((v,p,i)=>v+turn([0,0],p,projected.points[(i+1)%ring.length]!),0)
      * projected.scale*projected.scale/2;
    if(!Number.isFinite(area) || area<=0) return {kind:"blocked",reason:"geometry"};
    areas.push(area);
  }
  const extent=drawingHeightAuthority(intent,{kind:"manual",text:input});
  if(extent.kind==="needs-component-bounds") return {kind:"blocked",reason:"component-bounds"};
  if(extent.kind==="needs-manual-height") return {kind:"height",evidence,...details};
  const heightMetres=extent.metres;
  const area=areas.reduce((a,b)=>a+b,0);
  if(!Number.isFinite(area*heightMetres)) return {kind:"blocked",reason:"geometry"};
  const tx=createAiEditTransaction({
    readBinding(){
      const live=read();
      if(!live || live.batch!==batch || live.curveIds!==start.curveIds ||
        live.curveIds.length!==selected.size || new Set(live.curveIds).size!==selected.size ||
        !live.curveIds.every(id=>selected.has(id)) || !sources.every(own(live))) return null;
      return {session:live.session,revision:live.revision,
        targetIds:sources.flatMap(s=>s.members.map(({curve})=>curve.id!))};
    },
    readDraft:()=>sources.map(s=>s.curve),
    commit:publish,
  });
  let volume=0;
  const plan=tx.begin()?.prepare(curves=>{
    const patch:TriMeshData[]=[];
    for(const [i,curve] of curves.entries()){
      const mesh=extrudeCurveMesh(curve,{x:0,y:0,z:heightMetres},true);
      if(!hasClosedTriangleShell(mesh)) return null;
      const expected=areas[i]!*heightMetres;
      const actual=triangleMetrics(mesh.positions,mesh.indices).signedVolume;
      if(!(expected>0) || !(actual>0) || Math.abs(actual-expected)>expected*1e-7) return null;
      volume+=actual;
      patch.push({...mesh,layer:evidence.layer,name:CAD_REFERENCE_EXTRUSION});
    }
    return Number.isFinite(volume) ? {preview:"closed-extrusion",patch} : null;
  });
  if(!plan?.ok) return {kind:"blocked",reason:"geometry"};
  return {kind:"ready",extentKind:extent.kind,evidence,...details,heightInput:extent.text,heightMetres,baseZ,area,volume,
    cancel:tx.invalidate,confirm:()=>tx.confirm(plan.ticket).ok};
}

// SelGroup parses a single token. Keep the generated name usable from the
// command bar even for CAD layers with whitespace, punctuation or Unicode.
export function drawingGroupName(layer:string,existing:readonly string[]) {
  const stem="REF_CAD_"+layer.replace(/[^\p{L}\p{N}_-]+/gu,"_");
  const names=new Set(existing.map(name=>name.toLowerCase()));
  let name=stem;
  for(let n=2;names.has(name.toLowerCase());n++) name=stem+"_"+n;
  return name;
}

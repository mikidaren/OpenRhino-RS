import { closedLineLoops,type ModelLineEvidence } from "../cad/closedLineLoops";
import type { CadImportOptions,CadParsedDocument,CadSceneImportResult } from "../cad/tomoCad";
import type { CurveData,TriMeshData } from "../types/blueprint";
import { extrudeCurveMesh } from "../core/geometry/meshBuilders";
import { projectPlanarRing,simple,turn } from "../core/geometry/planarRing";
import { hasClosedTriangleShell } from "../core/meshVolumeGate";
import { triangleMetrics } from "../core/geometry/triangleMetrics";
import { createAiEditTransaction } from "./aiEditTransaction";
import type { ExtrudeSelection } from "../ai/selectedExactExtrudeIntent";
import type { LayerState,Pt } from "./types";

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
  if(opts.unitScaleOverride!==undefined || doc.invalidUnitDeclaration || doc.explicitModelUnitConflict ||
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
  return {session,units:"declared",profiles,loops};
}

export type DrawingPreparation =
  | {kind:"blocked";reason:"selection"|"units"|"source"|"geometry";loopCount?:number}
  | {kind:"height"|"read-only";evidence:DrawingEvidence}
  | {kind:"ready";evidence:DrawingEvidence;heightInput:string;heightMetres:number;baseZ:number;area:number;volume:number;
     cancel:()=>void;confirm:()=>boolean};

export interface DrawingScope {
  session:object; revision:number; batch:CadDrawingBatch|null;
  curveIds:readonly string[]; sceneCurves:CurveData[];
  unavailable:ReadonlySet<string>;
}
type Current<T> = Readonly<{ current: T }>;
interface CadDrawingRefs {
  aiCadBatch: Current<CadDrawingBatch|null>;
  selectedCurveIdsRef: Current<readonly string[]>;
  sceneCurvesRef: Current<CurveData[]>;
  layersRef: Current<readonly Pick<LayerState,"name"|"layerHidden"|"layerLocked">[]>;
  groupsRef: Current<readonly {ids:readonly string[]}[]>;
  blockInstancesRef: Current<readonly {objectIds:readonly string[]}[]>;
  historyLinksRef: Current<ReadonlyMap<string,string>>;
  hiddenCurveIdsRef: Current<Iterable<string>>;
  lockedCurveIdsRef: Current<Iterable<string>>;
}

/** Read only the live drawing and exclusion set; the App retains the write gate. */
export function readCadDrawingScope(store:Pick<DrawingScope,"session"|"revision">, refs:CadDrawingRefs,
  competingSelections:readonly unknown[]):DrawingScope|null {
  if(competingSelections.some(Boolean)) return null;
  const sceneCurves=refs.sceneCurvesRef.current;
  const blockedLayers=new Set(refs.layersRef.current.filter(l=>l.layerHidden || l.layerLocked).map(l=>l.name.toLowerCase()));
  const history=refs.historyLinksRef.current;
  return {
    session:store.session,revision:store.revision,batch:refs.aiCadBatch.current,
    curveIds:refs.selectedCurveIdsRef.current,sceneCurves,
    unavailable:new Set([...refs.hiddenCurveIdsRef.current,...refs.lockedCurveIdsRef.current,
      ...refs.groupsRef.current.flatMap(g=>g.ids),...refs.blockInstancesRef.current.flatMap(b=>b.objectIds),
      ...history.keys(),...history.values(),
      ...sceneCurves.flatMap(c=>c.id && (!c.layer || blockedLayers.has(c.layer.toLowerCase())) ? [c.id] : [])]),
  };
}

type SectionSource=Parameters<typeof import("../ai/manualSectionLinkView").loadManualSectionLinkView>[0];

/** Lazy, read-only section review. Retain the live owner identity to detect re-picks. */
export async function loadCadSectionLink(source:SectionSource,store:Readonly<{marker:number}>,
  readDrawing:()=>DrawingScope|null,readSelection:()=>ExtrudeSelection) {
  const {loadManualSectionLinkView}=await import("../ai/manualSectionLinkView");
  return loadManualSectionLinkView(source,()=>{
    const drawing=readDrawing(),selection=readSelection();
    const ownerIds=drawing && drawing.curveIds.length===1 && selection.ownerIds.length===1 &&
      selection.ownerIds[0]===drawing.curveIds[0] ? drawing.curveIds : selection.ownerIds;
    return {drawing,selection:{...selection,ownerIds},sessionMarker:store.marker};
  });
}

function heightValue(input:string) {
  const entry=/^(\d+(?:\.\d+)?|\.\d+)\s*(mm|cm|m|毫米|厘米|米)$/i.exec(input.trim());
  if(!entry) return null;
  const unit=entry[2]!.toLowerCase();
  const metres=Number(entry[1])/(unit==="mm"||unit==="毫米"?1000:unit==="cm"||unit==="厘米"?100:1);
  return Number.isFinite(metres) && metres>0 ? metres : null;
}

/** The local pilot only creates a neutral closed extrusion from an explicit
 * profile and an operator-entered height. No semantics or dimensions are
 * inferred from the filename, other entities, provider text, or the viewport. */
export function prepareDrawingExtrusion(input:string,read:()=>DrawingScope|null,
  publish:(candidate:TriMeshData)=>boolean, options?:{exactOnly:boolean}):DrawingPreparation {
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
  const one=selected.size===1 ? batch?.profiles.get(start.curveIds[0]!) : undefined;
  const matched=loops.filter(loop=>selected.size===1
    ? loop.members.some(({curve})=>selected.has(curve.id!))
    : loop.members.length===selected.size && loop.members.every(({curve})=>selected.has(curve.id!)));
  const source=one && sourceIsCurrent(one) ? one : matched.length===1 ? matched[0] : null;
  if(!source) return {kind:"blocked",reason:selected.size===1 ? "source" : "selection",...reported};
  const evidence=source.evidence;
  const ring=source.world.slice(0,-1);
  const projected=projectPlanarRing(ring,ring.map((_,i)=>i));
  if(!projected.ok || !simple(projected.points)) return {kind:"blocked",reason:"geometry"};
  const area=projected.points.reduce((v,p,i)=>v+turn([0,0],p,projected.points[(i+1)%ring.length]!),0)
    * projected.scale*projected.scale/2;
  if(!Number.isFinite(area) || area<=0) return {kind:"blocked",reason:"geometry"};
  // Verify the drawing above, but do not draft or authorize a legacy mesh in the exact pilot.
  if(options?.exactOnly) return {kind:"read-only",evidence};
  const heightMetres=heightValue(input);
  if(heightMetres===null) return {kind:"height",evidence};
  const expected=area*heightMetres;
  if(!Number.isFinite(expected) || expected<=0) return {kind:"blocked",reason:"geometry"};
  const tx=createAiEditTransaction({
    readBinding(){
      const live=read();
      if(!live || live.batch!==batch || live.curveIds!==start.curveIds || !own(live)(source)) return null;
      return {session:live.session,revision:live.revision,targetIds:source.members.map(({curve})=>curve.id!)};
    },
    readDraft:()=>source.curve,
    commit:publish,
  });
  let volume=0;
  const plan=tx.begin()?.prepare(curve=>{
    const mesh=extrudeCurveMesh(curve,{x:0,y:0,z:heightMetres},true);
    if(!hasClosedTriangleShell(mesh)) return null;
    volume=triangleMetrics(mesh.positions,mesh.indices).signedVolume;
    if(!(volume>0) || Math.abs(volume-expected)>expected*1e-7) return null;
    return {preview:"closed-extrusion",patch:{...mesh,layer:evidence.layer,name:"CAD profile extrusion"}};
  });
  if(!plan?.ok) return {kind:"blocked",reason:"geometry"};
  return {kind:"ready",evidence,heightInput:input.trim(),heightMetres,baseZ:ring[0]![2],area,volume,
    cancel:tx.invalidate,confirm:()=>tx.confirm(plan.ticket).ok};
}

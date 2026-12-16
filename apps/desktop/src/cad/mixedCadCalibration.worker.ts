import { readOwnedMixedCadDxf } from "./mixedCadCalibrationSource";
import { sameMixedCadView, type MixedCadCounts, type MixedCadPreview, type MixedCadResult,
  type MixedCadView, type MixedCadWorkerCommand, type MixedCadWorkerReply, type MixedCadWorkerRequest,
  type MixedCadWorkerRequestMeta } from "./mixedCadWorkerProtocol";
import { projectCadTopEndpoint, type CadRawTopView } from "./cadEndpointAperture";
import { createMixedCadPreviewSelection, type MixedCadEndpointPick, type MixedCadPreviewSelection } from "./mixedCadPreviewSelection";
import type { CadSceneImportResult } from "./tomoCad";

type Proof = NonNullable<Awaited<ReturnType<typeof readOwnedMixedCadDxf>>["proof"]>;
type Line = Extract<Proof["records"][number],{kind:"LINE"}>;
const PAGE=1200, GAP=18, MAX_WITNESSES=256;
let lease: Pick<MixedCadWorkerRequestMeta,"documentLease"|"sourceRevision"> | undefined;
let lastRequest=0, draftRevision=0;
let proof: Proof | undefined;
let selection:MixedCadPreviewSelection|undefined;
let previewedView:MixedCadView|undefined;
const pages=new Map<number,NonNullable<ReturnType<MixedCadPreviewSelection["forPage"]>>>();
let indexByOrdinal=new Map<number,number>();
let lines: readonly Line[]=[];
let layers: readonly {key:number; name:string}[]=[];
let keyByName=new Map<string,number>(), nameByKey=new Map<number,string>();
let receipt: {id:string; draftRevision:number; result:CadSceneImportResult;
  preview:ReturnType<Proof["stage"]>["previewContours"]} | undefined;
const witnesses=new Map<string,MixedCadEndpointPick>();
const witnessIds=new Map<string,string>();
function refuse(code:string): never { throw Error(code); }
function reason(error:unknown) {
  const text=error instanceof Error ? error.message : "";
  return /^(?:CAD_MIXED_[A-Z0-9_]+(?: record \d+)?|DXF_ENCODING_UNSUPPORTED)$/.test(text) ? text : "CAD_MIXED_WORKER";
}
function reply<K extends MixedCadWorkerCommand>(op:K,m:MixedCadWorkerRequestMeta,value:MixedCadResult<K>) {
  // Metadata only: never spread a request and accidentally echo its payload.
  self.postMessage({...metadata(m),op,ok:true,value});
}
function metadata(m:MixedCadWorkerRequestMeta): MixedCadWorkerRequestMeta {
  return {documentLease:m.documentLease,sourceRevision:m.sourceRevision,requestId:m.requestId,draftRevision:m.draftRevision};
}
function pageCount(){ return Math.ceil(lines.length/PAGE); }
function project(view:MixedCadView) {
  const {page,width,height}=view;
  if (!Number.isSafeInteger(page) || page<0 || page>=pageCount() || !Number.isFinite(width) ||
      !Number.isFinite(height) || width<96 || height<96 || width>4096 || height>4096) return refuse("CAD_MIXED_VIEW");
  const start=page*PAGE, end=Math.min(start+PAGE,lines.length);
  let loX=Infinity, loY=Infinity, hiX=-Infinity, hiY=-Infinity;
  for(let i=start;i<end;i++) for(const [x,y] of [lines[i].start,lines[i].end]){
    loX=Math.min(loX,x); loY=Math.min(loY,y); hiX=Math.max(hiX,x); hiY=Math.max(hiY,y);
  }
  const sizeX=hiX-loX, sizeY=hiY-loY;
  const k=Math.min(sizeX>0 ? (width-2*GAP)/sizeX : Infinity,sizeY>0 ? (height-2*GAP)/sizeY : Infinity);
  if (!Number.isFinite(k) || !(k>0)) return refuse("CAD_MIXED_VIEW");
  const top:CadRawTopView={rawAnchorXY:[loX,loY],anchorCssXY:[GAP,height-GAP],
    cssWidth:width,cssHeight:height,cssPxPerRawUnit:k};
  return {start,end,top,point:([x,y]:readonly number[])=>projectCadTopEndpoint(top,[x,y])!};
}
function layerKey(name:string){ return keyByName.get(name)!; }
function counts(filter?:ReadonlySet<string>):MixedCadCounts {
  const result={LINE:0,ARC:0,TEXT:0};
  for(const r of proof!.records) if (!filter || filter.has(r.layer)) result[r.kind]++;
  return result;
}

self.onmessage=async ({data:m}:MessageEvent<MixedCadWorkerRequest>)=>{
  if (!m || typeof m!=="object") return;
  try {
    if (!Number.isSafeInteger(m.sourceRevision) || m.sourceRevision<0 ||
        !Number.isSafeInteger(m.requestId) || m.requestId<=lastRequest ||
        !Number.isSafeInteger(m.draftRevision) || m.draftRevision<draftRevision || !m.documentLease)
      return refuse("CAD_MIXED_STALE");
    if (m.op==="prepare") {
      if (lease || m.draftRevision!==0 || !(m.payload.buffer instanceof ArrayBuffer)) return refuse("CAD_MIXED_LEASE");
      lease={documentLease:m.documentLease,sourceRevision:m.sourceRevision};
      lastRequest=m.requestId;
      const opened=await readOwnedMixedCadDxf(m.payload.buffer);
      proof=opened.proof;
      if (!proof) {
        reply("prepare",m,{ordinary:opened.doc,eligibility:{eligible:false,reason:opened.reason!}});
        return;
      }
      const usedNames=new Set(proof.records.map(r=>r.layer));
      const aperture=createMixedCadPreviewSelection(proof,[...usedNames]);
      if (!aperture){
        proof=undefined;
        reply("prepare",m,{ordinary:opened.doc,eligibility:{eligible:false,reason:"CAD_MIXED_APERTURE"}});
        return;
      }
      selection=aperture;
      lines=aperture.lines;
      indexByOrdinal=new Map(lines.map((line,i)=>[line.ordinal,i]));
      layers=opened.doc.layers.filter(l=>usedNames.has(l.name)).map((l,i)=>({key:i+1,name:l.name}));
      keyByName=new Map(layers.map(l=>[l.name,l.key])); nameByKey=new Map(layers.map(l=>[l.key,l.name]));
      reply("prepare",m,{ordinary:opened.doc,eligibility:{eligible:true,summary:{counts:counts(),layers,pageCount:pageCount()}}});
      return;
    }
    if (!lease || lease.documentLease!==m.documentLease || lease.sourceRevision!==m.sourceRevision)
      return refuse("CAD_MIXED_LEASE");
    lastRequest=m.requestId;
    if (m.draftRevision!==draftRevision) {
      draftRevision=m.draftRevision;
      receipt=undefined;
    }
    if (m.op==="invalidate") { receipt=undefined; reply("invalidate",m,null); return; }
    if (!proof) return refuse("CAD_MIXED_REFUSED");
    switch(m.op){
      case "preview":{
        previewedView=undefined;
        const {start,end,point}=project(m.payload.view);
        const segments:MixedCadPreview["segments"]=lines.slice(start,end).map(line=>
          ({a:point(line.start),b:point(line.end),layerKey:layerKey(line.layer)}));
        previewedView={...m.payload.view};
        reply("preview",m,{segments,pageCount:pageCount()});
        return;
      }
      case "pick":{
        const {view}=m.payload;
        if (!sameMixedCadView(previewedView,view)) return refuse("CAD_MIXED_VIEW_STALE");
        const {start,end,top}=project(view);
        let page=pages.get(view.page);
        if (!page){
          page=selection!.forPage(lines.slice(start,end).map(l=>l.ordinal))??undefined;
          if (!page) return refuse("CAD_MIXED_VIEW");
          pages.set(view.page,page);
        }
        let hit;
        if ("slot" in m.payload) {
          const {slot,end:side}=m.payload;
          if (!Number.isSafeInteger(slot)||slot<0||start+slot>=end||(side!==0&&side!==1)){
            reply("pick",m,{ok:false,reason:"off-page"}); return;
          }
          hit=page.named(top,lines[start+slot].ordinal,side);
        } else hit=page.pointer(top,[m.payload.x,m.payload.y]);
        if (hit.kind!=="unique"){
          reply("pick",m,{ok:false,reason:hit.kind==="invalid-view" ? "none" : hit.kind}); return;
        }
        const [ordinal]=hit.endpoint.entityPath, side=hit.endpoint.endpoint;
        const key=ordinal+":"+side;
        let witness=witnessIds.get(key);
        if (!witness){
          if (witnesses.size>=MAX_WITNESSES) return refuse("CAD_MIXED_WITNESS_LIMIT");
          witness=crypto.randomUUID();
          witnessIds.set(key,witness);
          witnesses.set(witness,hit);
        }
        const index=indexByOrdinal.get(ordinal)!;
        reply("pick",m,{ok:true,witness,layerKey:layerKey(lines[index].layer),marker:hit.markerCssXY,slot:index-start,end:side});
        return;
      }
      case "review":{
        receipt=undefined;
        const {input}=m.payload;
        if (!Array.isArray(input.witnesses) || input.witnesses.length!==2 || !Array.isArray(input.layerKeys))
          return refuse("CAD_MIXED_SCOPE");
        const a=witnesses.get(input.witnesses[0]), b=witnesses.get(input.witnesses[1]);
        const selected=input.layerKeys.map(key=>nameByKey.get(key));
        if (!a || !b || selected.some(name=>name===undefined)) return refuse("CAD_MIXED_WITNESS");
        const pair=selection!.pair(a,b);
        if (!pair.ok) return refuse("CAD_MIXED_WITNESS_PAIR");
        const names=selected as string[];
        const {measurement,result,previewContours}=proof.stage({source:proof.source,endpoints:pair.endpoints,known:input.known,
          mode:{kind:"preserve-source-origin"}},names);
        receipt={id:crypto.randomUUID(),draftRevision:m.draftRevision,result,preview:previewContours};
        const {rawLength,knownMetres}=measurement.evidence;
        reply("review",m,{receipt:receipt.id,rawLength,knownMetres,
          metresPerRawUnit:measurement.metresPerRawUnit,counts:counts(new Set(names))});
        return;
      }
      case "contours":{
        const review=receipt;
        if (!review || review.id!==m.payload.reviewReceipt || review.draftRevision!==m.draftRevision)
          return refuse("CAD_MIXED_STALE");
        const evidence=review.preview();
        if (!evidence) return refuse("CAD_MIXED_CONTOUR_REFUSED");
        // Reading is not adoption: leave the one existing import receipt
        // alone, and return no source bytes, annotation text or edit handle.
        reply("contours",m,{reviewReceipt:review.id,evidence});
        return;
      }
      case "adopt":{
        const current=receipt;
        if (!current || current.id!==m.payload.receipt || current.draftRevision!==m.draftRevision)
          return refuse("CAD_MIXED_STALE");
        receipt=undefined;
        reply("adopt",m,current.result);
        return;
      }
    }
  } catch (error) {
    self.postMessage({...metadata(m),op:m.op,ok:false,reason:reason(error)} satisfies MixedCadWorkerReply);
  }
};

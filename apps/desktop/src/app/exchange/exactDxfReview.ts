import type {createExactAppSessionV2} from "../exactAppSessionV2";
import type {CadImportOptions} from "../../cad/tomoCad";
export type DxfSource=Readonly<{file:File;current:()=>boolean}>;
type Owner=ReturnType<typeof createExactAppSessionV2>;
export type DxfReview=Readonly<{curves:number;layers:number;sourceUnits:number|null;resolvedUnits:number;metresPerUnit:number;
  excludedByLayers:number;omittedRecords:number;omittedSegments:number;excludedBlockRecords:number;shiftMetres:number[];
  discard:()=>void;accept:()=>Promise<void>}>;
export type DxfReviewFlow={prepare:(source:DxfSource,options:CadImportOptions)=>Promise<DxfReview>;newProject:()=>void};
const knownUnits=new Map<number,number>([[0.0254,1],[0.3048,2],[1609.344,3],[0.001,4],[0.01,5],[1,6],[1000,7],[1200/3937,21]]);
const natural=(v:unknown):v is number=>typeof v==="number"&&Number.isSafeInteger(v)&&v>=0;
export async function prepareExactDxfReview(owner:Owner,eligible:()=>boolean,source:DxfSource,options:CadImportOptions,
  bindLayer:(lease:{documentId:string;revision:number},layers:readonly string[])=>boolean):Promise<DxfReview>{
  const original=owner.active(),lease=owner.current(),unchanged=()=>source.current()&&owner.active()===original&&owner.current()?.documentId===lease?.documentId&&owner.current()?.revision===lease?.revision;
  if(!source.current())throw Error("staleDxfReview");
  if(!eligible()||lease&&lease.revision!==0||original&&!lease)throw Error("nonemptyDxfDestination");
  if(source.file.size>2*1024*1024)throw Error("dxfReviewTooLarge");
  const code=options.unitScaleOverride===undefined?null:knownUnits.get(options.unitScaleOverride);
  if(code===undefined)throw Error("invalidDxfUnit");
  const bytes=await source.file.arrayBuffer();if(!unchanged())throw Error("staleDxfReview");
  let text:string;try{text=new TextDecoder("utf-8",{fatal:true,ignoreBOM:true}).decode(bytes);}catch{throw Error("dxfReviewEncoding");}
  const scope=original??await owner.ensure(()=>source.current()&&eligible());const pinned=owner.current();
  const fresh=()=>source.current()&&!!scope&&owner.active()===scope&&!!pinned&&pinned.revision===0&&
      owner.current()?.documentId===pinned.documentId&&owner.current()?.revision===0&&eligible();
  if(!scope||!pinned||!fresh())throw Error("staleDxfReview");
  const r=await scope.client.send(JSON.stringify({protocolVersion:2,documentId:pinned.documentId,expectedRevision:0,op:"review_dxf",
    source:text,options:{units:code,layers:options.includeLayers??[],centerToOrigin:!!options.centerToOrigin}}));
  if(r.kind!=="reply")throw Error("staleDxfReview");
  const w=JSON.parse(r.output);
  if(w.documentId!==pinned.documentId||w.revision!==0||w.protocolVersion!==2)throw Error("invalidDxfReview");
  if(!w.ok)throw Error(w.error?.code==="dxfReviewRejected"?"unsupportedDxfScope":"invalidDxfReview");
  const s=w.result?.summary;
  if(w.result?.op!=="review_dxf"||!s||typeof s.token!=="string"||!/^[0-9a-f-]{36}$/.test(s.token)||
     ![s.curves,s.layers,s.excludedByLayers,s.omittedRecords,s.omittedSegments,s.excludedBlockRecords].every(natural)||
     s.curves<1||s.layers<1||!(s.sourceUnits===null||natural(s.sourceUnits))||!natural(s.resolvedUnits)||
     !Number.isFinite(s.metresPerUnit)||s.metresPerUnit<=0||!Array.isArray(s.shiftMetres)||s.shiftMetres.length!==3||
     !s.shiftMetres.every(Number.isFinite)||s.geometryOnly!==true||s.completeDrawing!==false)throw Error("invalidDxfReview");
  let consumed=false;
  const discard=()=>{
    if(consumed)return;consumed=true;
    if(owner.active()===scope&&owner.current()?.documentId===pinned.documentId&&owner.current()?.revision===0)
      void scope.client.send(JSON.stringify({protocolVersion:2,documentId:pinned.documentId,expectedRevision:0,op:"discard_dxf",review:{token:s.token}}));
  };
  if(!fresh()){discard();throw Error("staleDxfReview");}
  return Object.freeze({...s,discard,accept:async()=>{
    if(consumed||!fresh())throw Error("staleDxfReview");consumed=true;
    const result=await scope.controller.acceptDxf(pinned,{token:s.token});
    if(result.kind!=="published")throw Error(result.kind==="quarantined"?"uncertainDxfPublication":"staleDxfReview");
    if(owner.active()!==scope||owner.current()?.documentId!==pinned.documentId||owner.current()?.revision!==result.revision||
       !bindLayer({documentId:pinned.documentId,revision:result.revision},options.includeLayers??[]))throw Error("uncertainDxfPublication");
  }});
}

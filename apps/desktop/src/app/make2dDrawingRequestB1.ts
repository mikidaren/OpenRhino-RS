import type {DrawingCamera,DrawingOptions,DrawSection} from "./make2dWorkbenchB1";
import type {ExactExchangeScope} from "./exactExchangeV2";

export type DrawingStroke={source:string;edge?:string|null;layer:"visible"|"hidden"|"section";sourceLayer?:string|null;points:[number,number][]};
export type NativeDrawing={op:"export_exact";format:"make2d";views:{name:string;strokes:DrawingStroke[]}[];summary:{bodies:number;curves:number;skipped:number}};
export type DrawingInputs={scope?:{ids:string[]};camera?:DrawingCamera;section?:DrawSection};
export function readDrawingSummary(result:unknown):NativeDrawing["summary"]|undefined {
  const s=(result as Partial<NativeDrawing>|null)?.summary;
  return s&&[s.bodies,s.curves,s.skipped].every(n=>Number.isSafeInteger(n)&&n>=0)?s:undefined;
}
export function readDrawing(result:unknown):NativeDrawing {
  const r=result as NativeDrawing|undefined;
  if(r?.op==="export_exact"&&r.format==="make2d"&&readDrawingSummary(r)&&
     Array.isArray(r.views)&&r.views.every(v=>typeof v.name==="string"&&Array.isArray(v.strokes)&&v.strokes.every(s=>
       ["visible","hidden","section"].includes(s.layer)&&typeof s.source==="string"&&Array.isArray(s.points)&&
       s.points.every(p=>Array.isArray(p)&&p.length===2&&p.every(Number.isFinite)))))return r;
  throw Error("Invalid native drawing response.");
}

/** No authoring or cache re-import. Only Rust-projected vector points leave this read request. */
export async function issueDrawing(session:ExactExchangeScope,opts:DrawingOptions,inputs:DrawingInputs) {
  const owner=session.active(),lease=session.current();
  if(!owner||!lease||lease.documentId!==owner.documentId||!owner.controller.canSave())
    throw Error("Finish the current edit before making a drawing.");
  const {view,unit,includeHidden,includeTangents,keepSourceLayers,scaleDenominator,output}=opts;
  const request={protocolVersion:2,op:"export_exact",documentId:lease.documentId,expectedRevision:lease.revision,
    export:{format:"make2d",output,view,unit,includeHidden,includeTangents,keepSourceLayers,scaleDenominator,...inputs}};
  const wire=await owner.client.send(JSON.stringify(request));
  const now=session.current();
  if(session.active()!==owner||now?.documentId!==lease.documentId||now.revision!==lease.revision)
    throw Error("The document changed; generate the drawing again.");
  if(wire.kind!=="reply")throw Error("The kernel did not return a drawing: "+wire.code);
  const reply=JSON.parse(wire.output);
  if(reply.ok===false)throw Error(reply.error?.message||reply.error?.code||"The kernel could not project this view.");
  if(reply.protocolVersion!==2||reply.ok!==true||reply.documentId!==lease.documentId||reply.revision!==lease.revision)
    throw Error("The drawing did not match the active document.");
  return reply.result as unknown;
}

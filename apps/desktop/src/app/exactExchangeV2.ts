import {nativePickerV2,saveToPickedExportV2,type SaveReceiptV2} from "./saveExactExchangeV2";
import type {AppLanguage} from "../i18n";
import type { KernelSessionV2TransportReceipt } from "../api/kernelSessionV2";

export type IndustrialExportOptionsV2=Readonly<{format:"3dm"|"step"|"ifc"|"skp";version?:7|8;schema?:"ap214"|"ap242";assembly?:"geometry";ids?:readonly string[];unit?:"mm"|"cm"|"m"|"ft"|"in"}>;
export type ExactExportOptionsV2 =
  | IndustrialExportOptionsV2
  | Readonly<{format:"dxf";geometry:"model";ids?:readonly string[]}>
  | Readonly<{format:"svg"|"dxf";view:"top"|"bottom"|"front"|"back"|"left"|"right";sourceBody?:string}>;

type Owner = {
  documentId:string;
  controller:{canSave():boolean};
  client:{send(input:string):Promise<KernelSessionV2TransportReceipt>};
};
export type ExactExchangeScope = {
  active():Owner|undefined;
  current():Readonly<{documentId:string;revision:number}>|null|undefined;
};
type Save = (name:string, bytes:Uint8Array, mime:string)=>void;
type Result = Readonly<SaveReceiptV2 & {omitted?:readonly {entityId:string;reason:string}[];assemblyProjection?:{linksPreserved:false;rootInstances:number;occurrenceLeaves:number;exportedOccurrenceLeaves:number;exportedLooseObjects:number;linkedDefinitions:number}}>;
const mime = {"3dm":"application/octet-stream",svg:"image/svg+xml",pdf:"application/pdf",dxf:"application/dxf",step:"application/step",ifc:"application/x-step",skp:"application/octet-stream"} as const;
const MAX_BYTES=32*1024*1024;
const fail = (code:string,message:string):Result=>({ok:false,code,message});
const invalidFile = ()=>fail("invalidExportReply","The exact kernel returned an invalid export file.");
const stale = ()=>fail("staleRevision","The exact document changed before the file was ready.");

function download(name:string,bytes:Uint8Array,mimeType:string):void {
  // Do not introduce a host primitive for arbitrary filesystem writes. The
  // web browser or native WebView owns the user-mediated file download.
  const link=document.createElement("a");
  link.download=name;
  const url=URL.createObjectURL(new Blob([new Uint8Array(bytes)],{type:mimeType}));
  try {
    link.href=url; document.body.appendChild(link); link.click();
  } finally {
    link.remove(); window.setTimeout(()=>URL.revokeObjectURL(url),1000);
  }
}

function filename(projectName:string,format:FileSignature["format"]):string {
  const base=(projectName.split(/[\\/]/).pop()??"").trim().replace(/[<>:"|?*\x00-\x1f\x7f]/g,"_")
    .replace(/[. ]+$/,"").slice(0,160) || "TOMO3D";
  return base.toLowerCase().endsWith("."+format)?base:base+"."+format;
}

type FileSignature = {format:"svg"|"dxf"|"pdf"}|IndustrialExportOptionsV2;
function decodeBytes(data:unknown,options:FileSignature):Uint8Array|undefined {
  if(!data||typeof data!=="object")return;
  const {op,format,byteLength,bytesBase64}=data as Record<string,unknown>;
  if(op!=="export_exact"||format!==options.format||typeof byteLength!=="number"||
    !Number.isSafeInteger(byteLength)||byteLength<=0||byteLength>MAX_BYTES||
    typeof bytesBase64!=="string"||bytesBase64.length!==4*Math.ceil(byteLength/3))return;
  let binary:string;
  try { binary=atob(bytesBase64); } catch { return; }
  if(binary.length!==byteLength)return;
  // Detect a mismatched payload before offering it with the requested extension.
  if(options.format==="3dm" && (binary.length<32 || binary.slice(0,32)!=="3D Geometry File Format "+String((options.version??8)*10).padStart(8," ")))return;
  if((options.format==="step"||options.format==="ifc")&&(!binary.startsWith("ISO-10303-21;")||!binary.trimEnd().endsWith("END-ISO-10303-21;")))return;
  if(options.format==="skp"&&!(binary.startsWith("SketchUp")||binary.startsWith("VFF")||binary.startsWith("\xff\xfe\xff\x0e")||binary.slice(0,64).replace(/\x00/g,"").includes("SketchUp")))return;
  if(options.format==="pdf" && (!binary.startsWith("%PDF-1.")||!binary.trimEnd().endsWith("%%EOF")))return;
  if(options.format==="svg" && (!binary.startsWith('<?xml version="1.0"')||!binary.slice(0,200).includes("<svg ")||!binary.slice(-16).trimEnd().endsWith("</svg>")))return;
  if(options.format==="dxf" && (!/^0\r?\nSECTION\r?\n2\r?\nHEADER\r?\n/.test(binary)||!/(?:^|\n)0\r?\nEOF\s*$/.test(binary.slice(-16))))return;
  const bytes=new Uint8Array(byteLength);
  for(let i=0;i<bytes.length;i++)bytes[i]=binary.charCodeAt(i);
  return bytes;
}

/** Export only an immutable, live exact document. No mesh fallback, checkpoint
 * re-import, authoring transaction, or fabricated document metadata. */
export async function exportExactExchangeV2(
  operation:ExactExchangeScope,options:ExactExportOptionsV2,projectName:string,saveOrLanguage:Save|AppLanguage="en",
):Promise<Result> {
  const owner=operation.active(),lease=operation.current();
  if(!owner||!lease||owner.documentId!==lease.documentId||!owner.controller.canSave())
    return fail("documentNotReady","Exact export requires a committed, ready Rust document.");
  const {documentId,revision}=lease;
  const current=()=>{const live=operation.current();return operation.active()===owner&&owner.controller.canSave()&&
    live?.documentId===documentId&&live.revision===revision;};
  let wire:KernelSessionV2TransportReceipt;
  try {wire=await owner.client.send(JSON.stringify({protocolVersion:2,op:"export_exact",documentId,expectedRevision:revision,export:options}));}
  catch {return fail("kernelUnavailable","The exact export transport is unavailable.");}
  if(!current())return stale();
  if(wire.kind!=="reply")return fail(wire.code,"The exact kernel could not complete the export: "+wire.code);
  let reply;
  try {reply=JSON.parse(wire.output);} catch {return invalidFile();}
  if(!reply||reply.protocolVersion!==2||reply.documentId!==documentId||reply.revision!==revision)return invalidFile();
  if(reply.ok===false&&typeof reply.error?.code==="string"){
    const detail=typeof reply.error.message==="string"?reply.error.message.slice(0,512):reply.error.code;
    return fail(reply.error.code,detail);
  }
  if(reply.ok!==true)return invalidFile();
  const omitted=reply.result?.omitted;
  const projection=reply.result?.assemblyProjection;
  const valid=projection?.linksPreserved===false&&["rootInstances","occurrenceLeaves","exportedOccurrenceLeaves","exportedLooseObjects","linkedDefinitions"]
    .every(k=>Number.isSafeInteger(projection[k])&&projection[k]>=0)&&projection.exportedOccurrenceLeaves<=projection.occurrenceLeaves;
  if("assembly" in options&&options.assembly==="geometry"&&!valid)return invalidFile();
  const receipt=await deliverExactExchangeFile(reply.result,options,projectName,current,saveOrLanguage);
  if(!receipt.ok)return receipt;
  return {...receipt,...(Array.isArray(omitted)?{omitted:omitted.filter((r:unknown)=>r&&typeof r==="object"&&"entityId" in r&&"reason" in r)}:{}),
    ...(valid?{assemblyProjection:projection}:{})};
}

/** A shared native picker / browser download, used for read-only exact model and drawing exports. */
export async function deliverExactExchangeFile(result:unknown,options:FileSignature,projectName:string,
    current:()=>boolean,saveOrLanguage:Save|AppLanguage="en"):Promise<Result> {
  const bytes=decodeBytes(result,options);
  if(!bytes)return invalidFile();
  if(!current())return stale();
  const name=filename(projectName,options.format);
  const save=typeof saveOrLanguage==="function"?saveOrLanguage:download;
  const picker=typeof saveOrLanguage==="string"?nativePickerV2(name,mime[options.format],saveOrLanguage):undefined;
  if(picker)return saveToPickedExportV2(picker,name,mime[options.format],bytes,current);
  try {save(name,bytes,mime[options.format]);}
  catch {return fail("saveUnavailable","The file was generated, but the download could not be started.");}
  return {ok:true,filename:name,delivery:"downloadRequested"};
}

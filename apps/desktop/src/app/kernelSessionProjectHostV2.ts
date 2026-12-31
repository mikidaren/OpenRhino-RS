import {runNativeDisplayOpenV2,type NativeOpeningPreviewV2} from "./nativeDisplayOpenV2";
import {readKernelSessionReplyV2,type KernelSessionReplyInputV2} from "../api/kernelSessionReplyV2";
import {decodeIfcProjectSources,verifyIfcProjectSources,type IfcProjectSource,type CertifiedIfcSource} from "../bim/projectSources";
import {findNativeLayerV2} from "./exactLayerCreationV2";
import {libraryMetadataFits} from "../api/projectLibraryPort";
import {
  fitsProjectUtf8Bytes, MAX_KERNEL_HISTORY_BYTES, MAX_KERNEL_PROJECT_BYTES, projectByteLimitLabel,
} from "./projectSizeProbe";
import {checkKernelSessionProjectKeys} from "../core/exactProjectKeys";
import {
  deserializeTomo3DProject, serializeTomo3DProjectStrict,
  type Tomo3DProjectFile, type Tomo3DProjectState,
} from "../core/projectIO";
import {
  projectKernelReadReplyV2, type KernelReadLeaseV2, type KernelReadProjectionV2,
} from "./kernelReadProjectionV2";

export const KERNEL_SESSION_PROJECT_VERSION_V2 = "tomo3d.project.kernel-session/2" as const;
const SNAPSHOT_DATE = "2000-01-01T00:00:00.000Z";
const utf8 = new TextEncoder();

type Port = (request: string) => Promise<KernelSessionReplyInputV2>;
type CheckpointProjectV2 = Readonly<{
  app: "TOMO3D";
  schemaVersion: typeof KERNEL_SESSION_PROJECT_VERSION_V2;
  kernelRevision: number;
  kernelCheckpoint: string;
  projectMetadata: Tomo3DProjectFile;
  ifcSources?:readonly IfcProjectSource[];
}>;
export type DecodedKernelSessionProjectV2=Readonly<{kind:"session";archive:CheckpointProjectV2;pendingNativeLayer?:string}>;
export type KernelSessionProjectSourceV2=string|DecodedKernelSessionProjectV2;
type Decoded = {kind:"legacy"} | {kind:"error"; message:string} | DecodedKernelSessionProjectV2;
const admittedProjects=new WeakSet<DecodedKernelSessionProjectV2>();
type ColdOpenOptions = Readonly<{documentId:string; chordTolerance:number; current:()=>boolean; openingPreview?:NativeOpeningPreviewV2}>;
export type ColdKernelOpenV2 = KernelReadLeaseV2 & Readonly<{
  token: object;
  projectMetadata: Tomo3DProjectFile;
  projection: KernelReadProjectionV2;
  ifcSources?:readonly CertifiedIfcSource[];
  /** Resolved only from the staged Rust layer table, never supplied by the archive label. */
  nativeActiveLayerId?:string;
  current: ()=>boolean;
  retire: ()=>Promise<void>;
}>;

class KernelProjectError extends Error {
  constructor(readonly code:string, message:string) {
    super(message);
    this.name = "KernelProjectError";
  }
}
const record = (v:unknown): v is Record<string,unknown> => v !== null && typeof v === "object" && !Array.isArray(v);
const own = (v:object,k:string) => Object.prototype.hasOwnProperty.call(v,k);
const empty = (v:unknown) => Array.isArray(v) && v.length === 0;
const counter = (v:unknown): v is number => typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const requireProjectSize = (text:string) => {
  if(!fitsProjectUtf8Bytes(text, MAX_KERNEL_PROJECT_BYTES))
    throw Error("Rust project file exceeds "+projectByteLimitLabel(MAX_KERNEL_PROJECT_BYTES)+".");
};
const requireHistorySize = (archive:string) => {
  if(!fitsProjectUtf8Bytes(archive, MAX_KERNEL_HISTORY_BYTES))
    throw Error("Rust checkpoint exceeds "+projectByteLimitLabel(MAX_KERNEL_HISTORY_BYTES)+".");
};
const incarnation = (id:string) => typeof id === "string" && id.length > 0 && utf8.encode(id).length <= 256 && !/\p{Cc}/u.test(id);

const envelopeKeys = ["app","schemaVersion","kernelRevision","kernelCheckpoint","projectMetadata"];
const metadataKeys = new Set([
  "schemaVersion","app","savedAt","name","meshes","curves","layers","activeLayer","blueprint",
  "commentGroups","annotations","layoutSheet","namedViews","cplane","lights","displayMode","options",
  "sunStudy","layerStates","referenceImages","environment",
]);

function sameJson(a:unknown,b:unknown):boolean {
  if (a === b) return true;
  if (Array.isArray(a)) return Array.isArray(b) && a.length === b.length && a.every((v,i)=>sameJson(v,b[i]));
  if (!record(a) || !record(b)) return false;
  const keys=Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every(k=>own(b,k) && sameJson(a[k],b[k]));
}

function externalLayerName(raw:unknown):string|undefined {
  if(!record(raw)||typeof raw.activeLayer!=="string"||!Array.isArray(raw.layers))return;
  const name=raw.activeLayer;
  if(raw.layers.some(row=>record(row)&&row.name===name))return;
  // Do not silently normalize, conflate case variants or accept an unbounded label.
  if(!name||name.trim()!==name||name.length>128||/[\u0000-\u001f\u007f-\u009f]/.test(name)||
     raw.layers.some(row=>record(row)&&typeof row.name==="string"&&row.name.trim().toLowerCase()===name.toLowerCase()))
    throw Error("Invalid or ambiguous current layer label.");
  return name;
}
function resolveNativeLayer(name:string,view:KernelReadProjectionV2|undefined,lease:KernelReadLeaseV2):string {
  const graph=view?.documentGraph;
  if(view?.documentId!==lease.documentId||view?.revision!==lease.revision||graph?.status!=="ready")
    throw Error("Cannot verify the current native layer in this exact document.");
  // This is the complete ADOPTED graph, not a claim about omitted source archives.
  const matches=graph.layers.filter(row=>row.name.trim().toLowerCase()===name.toLowerCase());
  const row=matches[0];
  if(matches.length!==1||row.name!==name||!/^([0-9a-f]{8}-)([0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(row.id)||
    row.id==="00000000-0000-0000-0000-000000000000"||graph.layers.some(other=>other!==row&&other.id===row.id))
    throw Error("Current native layer is missing or ambiguous.");
  return row.id;
}

/** Mirror the existing conservative v1 metadata admission: never sanitize away authored content. */
function metadataEnvelope(raw:unknown,pendingLayer?:string):Tomo3DProjectFile {
  if (!record(raw) || raw.app !== "TOMO3D" || raw.schemaVersion !== 2 ||
      !empty(raw.meshes) || !empty(raw.curves) || Object.keys(raw).some(k=>!metadataKeys.has(k)))
    throw Error("Unrepresentable Rust project metadata.");
  const parsed=deserializeTomo3DProject(JSON.stringify(raw));
  if (!parsed.ok)throw Error("Invalid Rust project metadata.");
  const project=pendingLayer!==undefined&&externalLayerName(raw)===pendingLayer
    ? {...parsed.project,activeLayer:pendingLayer} : parsed.project;
  if(!sameJson(raw,project))throw Error("Rust project metadata would change during validation.");
  if (parsed.project.layers.some(layer=>[layer.layerHidden,layer.layerLocked].some(link=>
      link && (link.meshIds.length || link.curveIds.length))))
    throw Error("Rust project metadata cannot assign unsupported object relationships.");
  return project;
}

export function captureMetadata(state:Tomo3DProjectState,native?:{view:KernelReadProjectionV2|undefined;lease:KernelReadLeaseV2}):Tomo3DProjectFile {
  if (state.meshes?.length || state.curves?.length) throw Error("Rust project metadata cannot own mixed scene objects.");
  const allowed:Record<string,unknown> = {};
  for (const [k,v] of Object.entries(state)) {
    if (v === undefined) continue;
    if (!metadataKeys.has(k)) {
      if (empty(v) || (record(v) && !Object.keys(v).length)) continue;
      throw Error("Unsupported Rust project metadata: "+k);
    }
    // Build a plain metadata snapshot without mutating the shell or prototype.
    Object.defineProperty(allowed,k,{value:v,enumerable:true});
  }
  try {
    const wire:unknown=JSON.parse(serializeTomo3DProjectStrict({...allowed,savedAt:SNAPSHOT_DATE}));
    const name=native&&externalLayerName(allowed);
    if(name!==undefined&&native){
      resolveNativeLayer(name,native.view,native.lease);
      if(!record(wire))throw Error("Invalid Rust project metadata.");
      // Preserve only the proven label. The shell layer list stays untouched.
      wire.activeLayer=name;
    }
    const validated=metadataEnvelope(wire,name);
    for (const [k,v] of Object.entries(JSON.parse(JSON.stringify(allowed))))
      if (k !== "savedAt" && (!record(wire) || !sameJson(v,wire[k])))
        throw Error("cannot be preserved: "+k);
    return validated;
  } catch(e) {
    throw Error("Rust project metadata: "+(e instanceof Error ? e.message : "invalid snapshot"));
  }
}

/** Only the workspace chooser metadata is supplemented. The kernel checkpoint
 * remains the only authority for native layer UUIDs, hierarchy and object links. */
export function nativeLayerMetadataV2<T extends Tomo3DProjectState>(state:T,view:KernelReadProjectionV2|undefined,
    lease:KernelReadLeaseV2):T {
  if(!view||view.documentId!==lease.documentId||view.revision!==lease.revision)
    throw Error("The native document changed. Try Save again.");
  if(view.documentGraph?.status==="unavailable")throw Error("Native layers are not readable. Reopen the project before saving.");
  const graph=view.documentGraph;
  if(graph?.status!=="ready")return state;
  const name=state.activeLayer??"Default";
  const selected=findNativeLayerV2(graph,name);
  if(!selected)return state; // An unprovisioned shell layer is not part of the native checkpoint.
  const layers=state.layers??[];
  if(layers.some(l=>l.name===selected.name)&&name===selected.name)return state;
  const row={name:selected.name,color:selected.color.slice(0,3) as [number,number,number]};
  return {...state,activeLayer:selected.name,layers:layers.some(l=>l.name===row.name)?layers:[...layers,row]};
}

/** Only framing is parsed. The checkpoint is opaque until Rust accepts it under a new incarnation. */
export function decodeKernelSessionProjectV2(text:string):Decoded {
  try {
    requireProjectSize(text);
    const raw:unknown=JSON.parse(text);
    if (!record(raw)) return {kind:"legacy"};
    const v2Family = typeof raw.schemaVersion === "string" &&
      raw.schemaVersion.startsWith("tomo3d.project.kernel-session/") &&
      raw.schemaVersion !== "tomo3d.project.kernel-session/1";
    if (!v2Family && typeof raw.kernelCheckpoint !== "string" && !own(raw,"kernelRevision"))
      return {kind:"legacy"};
    checkKernelSessionProjectKeys(text);
    if (raw.app==="TOMO3D" && (
        raw.schemaVersion==="tomo3d.project.kernel-session/3" || raw.schemaVersion==="tomo3d.project.kernel-session/4"))
      throw Error("Native project archive cannot be opened by this file reader; the document was not changed.");
    if (Object.keys(raw).length !== envelopeKeys.length+(own(raw,"ifcSources")?1:0) || !envelopeKeys.every(k=>own(raw,k)) ||
        raw.app !== "TOMO3D" || raw.schemaVersion !== KERNEL_SESSION_PROJECT_VERSION_V2 ||
        !counter(raw.kernelRevision) || typeof raw.kernelCheckpoint !== "string" || !raw.kernelCheckpoint.length)
      throw Error("Invalid V2 Rust project archive header.");
    requireHistorySize(raw.kernelCheckpoint);
    const pendingNativeLayer=externalLayerName(raw.projectMetadata);
    const ifcSources=own(raw,"ifcSources")?decodeIfcProjectSources(raw.ifcSources,raw.kernelRevision):undefined;
    // Framing only: an external label cannot be installed unless finishStage sees it in Rust.
    const decoded:DecodedKernelSessionProjectV2=Object.freeze({kind:"session",...(pendingNativeLayer===undefined?{}:{pendingNativeLayer}),archive:Object.freeze({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION_V2,
      kernelRevision:raw.kernelRevision,kernelCheckpoint:raw.kernelCheckpoint,projectMetadata:metadataEnvelope(raw.projectMetadata,pendingNativeLayer),...(ifcSources?{ifcSources}:{})})});
    admittedProjects.add(decoded);
    return decoded;
  } catch(e) {
    return {kind:"error",message:e instanceof Error ? e.message : "Invalid V2 Rust project archive."};
  }
}

async function request(port:Port, command:Record<string,unknown>) {
  const text=await port(JSON.stringify({protocolVersion:2,...command}));
  let raw:unknown;
  try { raw=readKernelSessionReplyV2(text); } catch { /* Correlation checks below reject malformed transport. */ }
  const op=command.op;
  if (record(raw) && raw.protocolVersion === 2) {
    if (raw.ok === false && (raw.documentId === undefined || raw.documentId === command.documentId) &&
        record(raw.error) && typeof raw.error.code === "string" && typeof raw.error.message === "string")
      throw new KernelProjectError(raw.error.code,raw.error.message);
    if (raw.ok === true && raw.documentId === command.documentId && counter(raw.revision) &&
        record(raw.result) && raw.result.op === op) return {raw,revision:raw.revision,result:raw.result};
  }
  throw new KernelProjectError("invalidReceipt","Invalid Rust "+op+" receipt.");
}

export async function prepareKernelSessionDownloadV2(
  port:Port, lease:KernelReadLeaseV2, readMetadata:()=>Tomo3DProjectState, current:()=>boolean,
  readView?:()=>KernelReadProjectionV2|undefined,
  readSources?:()=>readonly CertifiedIfcSource[],
) {
  const {documentId,revision}=lease;
  if (!current() || !incarnation(documentId) || !counter(revision)) throw Error("Rust project changed before Save.");
  const view=readView?.(),native=readView?{view,lease}:undefined;
  const projectMetadata=captureMetadata(readMetadata(),native), stable=JSON.stringify(projectMetadata);
  const sources=readSources?.();
  const isCurrent=()=>{
    try { return current() && view===readView?.() && sources===readSources?.() && JSON.stringify(captureMetadata(readMetadata(),native)) === stable; }
    catch { return false; }
  };
  const saved=await request(port,{op:"checkpoint",documentId,expectedRevision:revision});
  const {archive}=saved.result;
  if (saved.revision !== revision || typeof archive !== "string" || !archive.length)
    throw new KernelProjectError("invalidReceipt","Invalid Rust checkpoint receipt.");
  if (!isCurrent()) throw Error("Rust session or project metadata changed during Save.");
  requireHistorySize(archive);
  const text=JSON.stringify({app:"TOMO3D",schemaVersion:KERNEL_SESSION_PROJECT_VERSION_V2,
    kernelRevision:revision,kernelCheckpoint:archive,projectMetadata:{...projectMetadata,savedAt:new Date().toISOString()},
    ...(sources?.length?{ifcSources:sources.map(s=>s.attachment)}:{})})+"\n";
  requireProjectSize(text);
  return {text,current:isCurrent};
}

/** An open candidate does not mutate any Store. The caller atomically adopts it only while
 * current and must call retire if it discards an accepted candidate. A failed/cancelled
 * candidate retires only its own acknowledged staging incarnation, never the prior document. */
export async function stageColdKernelV2(source:KernelSessionProjectSourceV2,port:Port,options:ColdOpenOptions):Promise<ColdKernelOpenV2> {
  const {documentId,chordTolerance,current}=options;
  if (!current()) throw Error("Rust project open was superseded.");
  if (!incarnation(documentId) || !Number.isFinite(chordTolerance) || chordTolerance <= 0)
    throw Error("Invalid V2 Rust project staging parameters.");
  const decoded=typeof source==="string"?decodeKernelSessionProjectV2(source):source;
  if(typeof source!=="string"&&!admittedProjects.has(source))throw Error("Invalid V2 Rust project admission.");
  if (decoded.kind !== "session")
    throw Error(decoded.kind === "error" ? decoded.message : "Not a V2 Rust project.");
  const {archive}=decoded;
  if (!current()) throw Error("Rust project open was superseded.");
  const {revision}=await request(port,{op:"stage_open",documentId,archive:archive.kernelCheckpoint});
  return finishStage(port,options,revision,()=>{
    if (revision !== archive.kernelRevision) throw Error("Rust checkpoint does not match the saved revision.");
    return archive.projectMetadata;
  },decoded.pendingNativeLayer,archive.ifcSources);
}

/** The metadata and revision are the same native stage receipt. Do not
 * request a checkpoint or parse the underlying v3/v4 file in the renderer. */
export async function stageManagedKernelV2(projectId:string,port:Port,options:ColdOpenOptions,
    stage:(projectId:string,id:string)=>Promise<{revision:number;metadataJson:unknown;ifcSourcesJson?:unknown}>) {
  if(!options.current())throw Error("Library open was superseded.");
  const result=await stage(projectId,options.documentId);
  return finishStage(port,options,result.revision,()=>{
    if(!libraryMetadataFits(result.metadataJson))throw Error("Unsupported native metadata size.");
    const value:unknown=JSON.parse(result.metadataJson);
    checkKernelSessionProjectKeys('{"projectMetadata":'+result.metadataJson+'}');
    return metadataEnvelope(value);
  },undefined,undefined,()=>{
    if(result.ifcSourcesJson===undefined)return undefined;
    if(typeof result.ifcSourcesJson!=="string")throw Error("Invalid IFC attachment receipt.");
    return decodeIfcProjectSources(JSON.parse(result.ifcSourcesJson),result.revision);
  });
}
async function finishStage(port:Port,{documentId,chordTolerance,current,openingPreview}:ColdOpenOptions,revision:number,
    readMetadata:()=>Tomo3DProjectFile,pendingNativeLayer?:string,attachments?:readonly IfcProjectSource[],readAttachments?:()=>readonly IfcProjectSource[]|undefined):Promise<ColdKernelOpenV2> {
  const lease={documentId,revision};
  let retirement:Promise<void>|undefined;
  const retire=()=>retirement ??= request(port,{op:"close",documentId,expectedRevision:revision}).then(closed=>{
    if (closed.revision !== revision) throw Error("Invalid Rust close receipt.");
  });
  const stillCurrent=()=>!retirement && current();
  try {
    if (!stillCurrent()) throw Error("Rust project open was superseded.");
    let projectMetadata=readMetadata();
    let projection=openingPreview&&await runNativeDisplayOpenV2(port,lease,chordTolerance,stillCurrent,projectMetadata,openingPreview);
    if (!stillCurrent()) throw Error("Rust project open was superseded.");
    if(!projection){
      const snapshot=await request(port,{op:"read",documentId,expectedRevision:revision,chordTolerance});
      if(!stillCurrent())throw Error("Rust project open was superseded.");
      projection=projectKernelReadReplyV2(snapshot.raw,lease);
    }
    if (!projection) throw Error("Invalid Rust read receipt for the staged project.");
    const nativeActiveLayerId=pendingNativeLayer===undefined?undefined:resolveNativeLayer(pendingNativeLayer,projection,lease);
    const sourceRows=readAttachments?.()??attachments;
    const ifcSources=sourceRows?await verifyIfcProjectSources(sourceRows,async input=>{const reply=await port(input);return typeof reply==="string"?reply:reply.output;},lease,stillCurrent):undefined;
    return Object.freeze({...lease,token:Object.freeze({}),projection,projectMetadata,...(nativeActiveLayerId?{nativeActiveLayerId}:{}),
      ...(ifcSources?{ifcSources}:{}),current:stillCurrent,retire});
  } catch(e) {
    await retire().catch(()=>{}); // Best effort only after a correlated successful stage.
    throw e;
  }
}

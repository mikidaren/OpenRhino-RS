import {readKernelSessionReplyV2,type KernelSessionReplyInputV2} from "../api/kernelSessionReplyV2";
import {boundOffsetSourceV2,boundOffsetObjectIdsV2,decodeBoundOffsetV2,boundOffsetPublishedV2,type BoundOffsetBindingV2,type BoundOffsetSourceV2} from "./boundOffsetBindingV2";
import {exactExtrudeBatchExpectedV2,isExactExtrudeBatchV2,matchesExactExtrudeBatchChangeV2,matchesExactExtrudeBatchProjectionV2,type ExactExtrudeBatchExpectedV2} from "./exactExtrudeBatchReceiptV2";
import {blueprintProvisionIdentitiesV2,isBlueprintLayerProvisionV2,isLayerCreationCommandV2,layerCreationIdentityV2,layerCreationIdentitiesV2,layerCreationDisplayKindV2,matchesLayerCreationChangeV2,matchesLayerCreationProjectionV2} from "./exactLayerCreationV2";
import {m2PreviewPlan,m2PreviewIds,m2PreviewRows} from "./m2PreviewV2";
import type {M2Command} from "./m2ToolPortsV2";
import type {ExactCornerCommandV2} from "./exactCurveEditV2";
import type { KernelSessionV2TransportReceipt, TomoAiApplySource } from "../api/kernelSessionV2";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import {preferredKernelMutationReceiptV2} from "../api/kernelMutationReceiptV2";
import type {ExactSurfaceFeatureV2,PreparedSurfaceV2} from "./exactSurfacePickToolV2";
import {decodeExactPlanarProfileV2} from "./exactProfileV2";
import {decodeExactMeasurementV2,prepareExactMeasurementV2} from "./exactMeasurementV2";
import {hasKernelReadDeltaFieldsV2,hasKernelReadGraphPatchV2,kernelReadProjectionSupportsGraphPatchV2,type KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {ExactEdgeFeatureBatchV2} from "./exactSolidFeatureV2";
import {isSolidBatchCommandV2,type ExactSolidBatchFeatureCommandV2} from "./exactSolidBatchFeatureV2";
import {exactBooleanPreviewScopeV2,exactEdgePreviewScopeV2,exactSolidBatchPreviewScopeV2,readExactBooleanPreviewReceiptV2,type ExactBooleanPreviewReceiptV2,
  type ExactBooleanReplacementCommandV2} from "./exactBooleanPreviewReceiptV2";
export type {ExactBooleanReplacementCommandV2} from "./exactBooleanPreviewReceiptV2";

export type ExactTranslatedCopyV2 = Readonly<{sourceId:string;newBodyId:string;displacement:Readonly<{x:number;y:number;z:number}>}>;
export type ExactAuthoringLeaseV2 = Readonly<{ documentId: string; revision: number }>;
type PreviewOwnerV2 = Readonly<ExactAuthoringLeaseV2 & {owner:string;generation:number}>;
export type ExactPreviewLeaseV2 = PreviewOwnerV2 & Readonly<{bodyId:string}>;
export type ExactPreviewOutputV2 = Readonly<{id:string;kind:"body"|"curve"|"point"}>;
export type ExactPreviewOutputsLeaseV2 = PreviewOwnerV2 & Readonly<{outputs:readonly ExactPreviewOutputV2[];boundOffset?:BoundOffsetBindingV2}>;
/** A distinct replacement contract; additive previews cannot acknowledge or commit it. */
export type ExactUnionPreviewLeaseV2 = ExactPreviewOutputsLeaseV2 & Readonly<{unionOperands:readonly string[];maskedIds?:readonly string[];edgeFeature?:true}>;
type PreviewTokenV2 = ExactPreviewLeaseV2 | ExactPreviewOutputsLeaseV2 | ExactUnionPreviewLeaseV2;
type SinglePreviewTargetV2 = {bodyId:string;layerPeekKind?:ExactPreviewOutputV2["kind"];curveSources?:readonly string[];m2?:NonNullable<ReturnType<typeof m2PreviewPlan>>};
type MultiPreviewTargetV2 = Pick<ExactPreviewOutputsLeaseV2,"outputs">&{boundSource?:BoundOffsetSourceV2;stillCurrent:()=>boolean;unionOperands?:readonly string[];booleanScope?:NonNullable<ReturnType<typeof exactBooleanPreviewScopeV2>|ReturnType<typeof exactEdgePreviewScopeV2>|ReturnType<typeof exactSolidBatchPreviewScopeV2>>;extrude?:ExactExtrudeBatchExpectedV2};
type UnionPreviewTargetV2 = MultiPreviewTargetV2 & {unionOperands:readonly string[]};
type OffsetSideReadV2 = {previewLease:WirePreviewLeaseV2;source:string;pick:readonly [number,number]};
type PreviewReadV2 = {previewLease:WirePreviewLeaseV2}&({entityId:string}|{entityIds:readonly string[]});
export const EXACT_PREVIEW_OUTPUT_LIMIT_V2=256; // Match the bounded native preview_entities contract.
function previewAuthorityMatches(check?:()=>boolean):boolean {
  try{return check===undefined||check()===true;}catch{return false;}
}
type PreviewChangeV2 = {upserted?:unknown;removed?:unknown;document_changed?:unknown;
  document_upserted?:unknown;document_removed?:unknown;topology?:unknown};
export type KernelEditChangeV2=Readonly<PreviewChangeV2 & {rootTopologyIdsPreserved?:true}>;
export type CommittedExactEditV2<T>=Readonly<{lease:ExactAuthoringLeaseV2;projection:T;change:KernelEditChangeV2;declaredNewOccurrenceId?:string}>;

function exactOutputIdsV2(outputs:readonly ExactPreviewOutputV2[],ids:unknown):boolean {
  if(!Array.isArray(ids)||ids.length!==outputs.length)return false;
  const seen=new Set(ids);
  return seen.size===outputs.length&&outputs.every(({id})=>seen.has(id));
}
function onlyOutputUpsertsV2(outputs:readonly ExactPreviewOutputV2[],change?:PreviewChangeV2):boolean {
  const empty=(value:unknown)=>Array.isArray(value)&&value.length===0;
  return !!change&&exactOutputIdsV2(outputs,change.upserted)&&empty(change.removed)&&
    (change.document_changed===undefined||change.document_changed===false)&&
    (change.document_upserted===undefined||empty(change.document_upserted))&&
    (change.document_removed===undefined||empty(change.document_removed));
}
function unionReplacementChangeV2(token:ExactUnionPreviewLeaseV2,change?:PreviewChangeV2):boolean {
  const empty=(v:unknown)=>Array.isArray(v)&&v.length===0;
  return !!change&&exactOutputIdsV2(token.outputs,change.upserted)&&
    exactOutputIdsV2(token.unionOperands.slice(1).map(id=>({id,kind:"body"})),change.removed)&&
    (change.document_changed===undefined||change.document_changed===false)&&
    (change.document_upserted===undefined||empty(change.document_upserted))&&
    (change.document_removed===undefined||empty(change.document_removed));
}
type WirePreviewLeaseV2 = Readonly<{session:string;owner:string;generation:number;base_revision:number}>;
type ActivePreviewV2<T> = {lease:PreviewTokenV2;wire:WirePreviewLeaseV2;rendered:boolean;
  stillCurrent?:()=>boolean;projection?:T;maskCurrent?:()=>boolean;booleanReceipt?:ExactBooleanPreviewReceiptV2};
export type ExactPreviewOutcomeV2<T,L extends PreviewTokenV2 = ExactPreviewLeaseV2> = Outcome |
  {kind:"preview";revision:number;lease:L;projection:T};
type Phase = "new" | "ready" | "closed" | "pending" | "quarantined";
const writePayload = {accept_dxf:"review",execute:"command",extrude_profile:"profile",loft_sections:"loft",planar_srf:"profile",bake_blueprint_exact:"blueprint",copy_bodies_translated:"transfers"} as const;
type WriteOperation = keyof typeof writePayload;
type Operation = "query_offset_preview_side" | "open" | "read" | "prepare_surface_feature" | "measure_angle" | "measure_curve_length" | WriteOperation | "close";
type WritePayload = Partial<Record<typeof writePayload[WriteOperation],unknown>> & {deltaChordTolerance?:number;copyReceiptId?:string;mutationReceiptId?:string};
type ReadBaseV2 = {baseRevision:number;baseChordTolerance:number;baseGraphPatchVersion?:1};
type Write = "none" | "unknown" | "committed";
export type ExactStepSchemaV2 = "ap214" | "ap242";
type Outcome =
  | { kind: "published" | "unchanged" | "closed"; revision: number }
  | { kind: "rejected"; code: string; message?: string }
  | { kind: "quarantined"; write: Write; revision: number };
type Reply =
  | { ok: true; revision: number; data: unknown }
  | { ok: false; code: string; uncertain: boolean; message?: string; previewUnchanged?:true };

export type StagedExactAuthoringCandidateV2<T> = ExactAuthoringLeaseV2 & Readonly<{
  projection: T;
  current(): boolean;
  retire(): Promise<void>;
}>;
type PrepareCheckpointV2<W> = (
  lease: ExactAuthoringLeaseV2, current: () => boolean, send: (request: string) => Promise<KernelSessionReplyInputV2>,
) => Promise<W>;

export interface ExactAuthoringPortsV2<T> {
  documentId: string;
  chordTolerance: number;
  client: { send(input: string, signal?: AbortSignal): Promise<KernelSessionV2TransportReceipt>; applyTomoAi?(id:string,source:TomoAiApplySource):Promise<KernelSessionV2TransportReceipt> };
  project(fullCommittedRead: unknown, current: ExactAuthoringLeaseV2): T | undefined;
  deltaRead?: {
    canUseBase(projection:T): boolean;
    project(reply:unknown,current:ExactAuthoringLeaseV2,base:T): T | undefined;
  };
  publish(projection: T, current: ExactAuthoringLeaseV2): boolean;
  onCommitted?(edit:CommittedExactEditV2<T>):void;
  leaseOwner?: {
    current(): ExactAuthoringLeaseV2 | undefined | null;
    holdAuthoring(): boolean;
    releaseAuthoring(): void;
  };
}
const rejected = (code: string): Outcome => ({kind:"rejected",code});
const invalid = {ok:false,code:"invalidReply",uncertain:true} as const;
const mutates = (op: Operation): op is WriteOperation => Object.prototype.hasOwnProperty.call(writePayload,op);
const lost = (r: Extract<Reply,{ok:false}>) =>
  r.uncertain || ["documentQuarantined","documentNotOpen","staleRevision","documentAlreadyOpen"].includes(r.code);

export function createExactAuthoringV2<T>({ documentId, chordTolerance, client, project, publish, leaseOwner, deltaRead, onCommitted }: ExactAuthoringPortsV2<T>) {
  let phase: Phase = "new";
  let revision = 0;
  let held = false;
  let operation = 0;
  let activePreview:ActivePreviewV2<T>|undefined;
  let committed: {revision:number;projection:T} | undefined;
  const stateListeners=new Set<()=>void>();
  const notifyState=()=>{for(const fn of stateListeners)try{fn();}catch{/* observer only */}};
  const lockReason=():"quarantined"|"previewActive"|undefined=>
    phase==="quarantined"?"quarantined":activePreview?"previewActive":undefined;
  const begin = () => { phase = "pending"; return ++operation; };
  const lease = (): ExactAuthoringLeaseV2 => Object.freeze({documentId,revision});
  const matches = (expected: ExactAuthoringLeaseV2 | undefined | null) =>
    expected?.documentId === documentId && expected.revision === revision;
  const bindingMatches = () => !leaseOwner || matches(leaseOwner.current());
  function hold(): boolean {
    if (held || !leaseOwner) return true;
    if (!leaseOwner.holdAuthoring()) return false;
    held = true;
    return true;
  }
  function settle(next: Phase) {
    if (held && leaseOwner) { leaseOwner.releaseAuthoring(); held = false; }
    phase = next;
    notifyState();
  }
  function quarantine(write: Write): Outcome {
    hold();
    phase = "quarantined";
    notifyState();
    return {kind:"quarantined",write,revision};
  }
  async function request(
    op: Operation, signal?: AbortSignal, payload?: WritePayload | {pencil:unknown} | {boxDraft:unknown} | {creationDraft:unknown} | PreviewReadV2 | OffsetSideReadV2 | {feature:ExactSurfaceFeatureV2} | ReadBaseV2,
    preparedInput?:string,
  ): Promise<Reply> {
    let input: string;
    try {
      input = preparedInput ?? JSON.stringify({
        protocolVersion:2,documentId,op,
        ...(op === "open" ? {} : {expectedRevision:revision}),
        ...(op === "read" ? {chordTolerance} : {}),
        ...payload,
      });
    } catch { return {ok:false,code:"invalidRequest",uncertain:false}; }
    try {
      const r = await client.send(input,signal);
      if (r.kind === "transportError") return {ok:false,code:r.code,uncertain:r.uncertain};
      const data = readKernelSessionReplyV2(r);
      if (data.protocolVersion !== 2 || (data.documentId !== undefined && data.documentId !== documentId))
        return invalid;
      if (data.ok === false && typeof data.error?.code === "string") {
        const uncertain = data.revision !== undefined && data.revision !== revision;
        const type=op==="execute"&&payload&&"command" in payload?(payload.command as {type?:unknown})?.type:undefined;
        const edit=type==="preview"?(payload as {command?:{edit?:{type?:unknown}}}).command?.edit?.type:undefined;
        const solidPreview=typeof edit==="string"&&["fillet_edge","chamfer_edge","fillet_edges","chamfer_edges","shell_solid","offset_solid","shell_solids","offset_solids","cap_solids","boolean_many","boolean_sets","extrude_sources_batch"].includes(edit);
        const detailAllowed=typeof type==="string"&&["super_line","super_line_ring","super_line_trace","super_line_project","super_line_split","resize_super_line","heal_edge","erase_insert","remove_faces","transform_batch","transform_subobject","transform_subobjects","copy_batch","array_batch","remove_batch","document_edit","curve_edit","extrude_sources_batch"].includes(type)||
          (solidPreview||type==="commit_preview")&&data.documentId===documentId&&data.revision===revision;
        const detail=detailAllowed&&typeof data.error.message==="string"?data.error.message.replace(/[\u0000-\u001f\u007f]/g," ").trim().slice(0,400):"";
        const previewUnchanged=type==="preview"&&data.error.code==="previewUnchanged"&&data.documentId===documentId&&data.revision===revision;
        return {ok:false,code:data.error.code,uncertain,...(detail?{message:detail}:{}),...(previewUnchanged?{previewUnchanged:true}: {})};
      }
      const rev = data.revision;
      if (data.ok !== true || data.result?.op !== op || data.documentId !== documentId ||
          !Number.isSafeInteger(rev) || !(rev === revision || (mutates(op) && rev === revision + 1)) ||
          ((op==="accept_dxf" || op === "planar_srf" || op === "bake_blueprint_exact" || op === "copy_bodies_translated") && rev !== revision + 1) ||
          (mutates(op) && (data.result.reply?.revision !== rev || data.result.reply?.base_revision !== revision)))
        return invalid;
      return {ok:true,revision:rev,data};
    } catch { return invalid; }
  }
  async function readCommitted(signal?:AbortSignal) {
    const base=committed&&deltaRead?.canUseBase(committed.projection)?committed:undefined;
    const r=await request("read",signal,base?{baseRevision:base.revision,baseChordTolerance:chordTolerance,
      ...(kernelReadProjectionSupportsGraphPatchV2(base.projection)?{baseGraphPatchVersion:1 as const}:{})}:undefined);
    return {r,base};
  }
  function projectCommitted(data:unknown,current:ExactAuthoringLeaseV2,base:typeof committed) {
    return hasKernelReadDeltaFieldsV2(data)
      ? base&&deltaRead?.project(data,current,base.projection)
      : project(data,current);
  }
  async function projectWithGraphFallback(data:unknown,current:ExactAuthoringLeaseV2,base:typeof committed,signal?:AbortSignal) {
    const projected=projectCommitted(data,current,base);
    if(projected!==undefined||!base||!kernelReadProjectionSupportsGraphPatchV2(base.projection)||
      !hasKernelReadGraphPatchV2(data)||signal?.aborted)return projected;
    // One ordinary read for a rejected negotiated graph patch; never replay
    // the write, retry an arbitrary malformed delta, or accept a sparse fallback.
    const full=await request("read",signal);
    if(!full.ok||hasKernelReadDeltaFieldsV2(full.data))return;
    return project(full.data,current);
  }
  async function readAndPublish(write:Write,signal?:AbortSignal,validate?:(projection:T)=>boolean,change?:KernelEditChangeV2,declaredNewOccurrenceId?:string):Promise<Outcome> {
    const {r,base}=await readCommitted(signal);
    if(!r.ok)return quarantine(write);
    return publishRead(write,r.data,base,validate,change,signal,declaredNewOccurrenceId);
  }
  async function publishRead(write:Write,data:unknown,base:typeof committed,validate?: (projection:T)=>boolean,change?:KernelEditChangeV2,signal?:AbortSignal,declaredNewOccurrenceId?:string):Promise<Outcome> {
    try {
      const current=lease(), projection=await projectWithGraphFallback(data,current,base,signal);
      if(projection===undefined||validate&&!validate(projection)||!publish(projection,current))return quarantine(write);
      committed={revision,projection};
    }catch{return quarantine(write);}
    settle("ready");
    // Presentation observers are never write authority, and cannot change the
    // successful native outcome even if a view was retired during publication.
    if(change&&committed)try{onCommitted?.({lease:lease(),projection:committed.projection,change,...(declaredNewOccurrenceId?{declaredNewOccurrenceId}:{})});}catch{/* UI observer only */}
    return {kind:"published",revision};
  }
  const canSave = () => phase === "ready" && !activePreview && bindingMatches();
  const canOpenAnother = () => phase === "new" || phase === "closed" || canSave();
  const readyError = (expected: ExactAuthoringLeaseV2, previewOperation=false): string | undefined =>
    phase !== "ready" ? phase === "pending" ? "busy" : phase :
      !matches(expected) || !bindingMatches() ? "staleRevision" : activePreview && !previewOperation ? "previewActive" : undefined;
  async function open(signal?: AbortSignal): Promise<Outcome> {
    if (phase !== "new") return rejected(phase === "pending" ? "busy" : "alreadyUsed");
    if (!documentId.trim() || !Number.isFinite(chordTolerance) || chordTolerance <= 0)
      return rejected("invalidRequest");
    begin();
    const r = await request("open",signal);
    if (r.ok) return readAndPublish("none",signal);
    if (lost(r)) return quarantine("none");
    settle("new");
    return rejected(r.code);
  }
  async function refresh(expected: ExactAuthoringLeaseV2, signal?: AbortSignal): Promise<Outcome> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (signal?.aborted) return rejected("cancelled");
    begin();
    const {r,base} = await readCommitted(signal);
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    try {
      if (await projectWithGraphFallback(r.data,lease(),base,signal) === undefined || !bindingMatches()) return quarantine("none");
    } catch { return quarantine("none"); }
    // This Store already owns the committed revision; it admits only advances.
    settle("ready");
    return {kind:"unchanged",revision};
  }
  async function prepareSurfaceFeature(expected:ExactAuthoringLeaseV2,feature:ExactSurfaceFeatureV2):Promise<PreparedSurfaceV2>{
    const error=readyError(expected);
    if(error)return {kind:"rejected",code:error};
    if(!hold())return {kind:"rejected",code:"busy"};
    begin();
    const r=await request("prepare_surface_feature",undefined,{feature});
    if(!r.ok){
      if(lost(r))quarantine("none");else settle("ready");
      return {kind:"rejected",code:r.code};
    }
    const command=(r.data as {result?:{command?:Record<string,unknown>}}).result?.command;
    if(!matchesSurfacePreparationV2(feature,command)||!bindingMatches()){
      quarantine("none");
      return {kind:"rejected",code:"invalidSurfacePreparation"};
    }
    settle("ready");
    return {kind:"prepared",command};
  }

  async function dispatchWrite(
    expected: ExactAuthoringLeaseV2, op: WriteOperation, value: unknown, signal?: AbortSignal,
  ): Promise<Outcome> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (!value || typeof value !== "object" || Array.isArray(value) !== (op==="copy_bodies_translated")) return rejected("invalidRequest");
    if(op==="planar_srf"){
      const decoded=decodeExactPlanarProfileV2(value);
      if(decoded.kind==="rejected")return rejected(decoded.code);
      value=decoded.profile;
    }
    if(op==="execute"&&["preview","commit_preview","cancel_preview"].includes((value as {type?:string}).type??""))
      return rejected("previewApiRequired");
    const batch=op==="execute"?value as {type?:string;copies?:unknown[];outputs?:unknown[];pattern?:{kind?:string}}:undefined;
    const copies=batch?.type==="copy_batch"?batch.copies:
      batch?.type==="array_batch"&&batch.pattern?.kind==="translations"?batch.outputs:undefined;
    const bulkCopy=Array.isArray(copies)&&copies.length>=256;
    const authored=op==="execute"&&isLayerCreationCommandV2(value);
    const bakingLayer=op==="bake_blueprint_exact"&&isBlueprintLayerProvisionV2(value);
    const identity=authored?layerCreationIdentitiesV2(value):bakingLayer?blueprintProvisionIdentitiesV2(value):undefined;
    if((authored||bakingLayer)&&!identity)return rejected("invalidRequest");
    const extrude=op==="execute"&&isExactExtrudeBatchV2(value)?exactExtrudeBatchExpectedV2(value):undefined;
    if(op==="execute"&&isExactExtrudeBatchV2(value)&&!extrude)return rejected("invalidRequest");
    if (signal?.aborted) return rejected("cancelled");
    if (!hold()) return rejected("busy");
    const opOrdinal=begin();
    const copyReceiptId=bulkCopy?`copy-${opOrdinal}-${revision}`:undefined;
    const mutationKind=op==="execute"&&!copyReceiptId?preferredKernelMutationReceiptV2(value):undefined;
    const mutationReceiptId=mutationKind?`mutation-${opOrdinal}-${revision}`:undefined;
    const pencil=op==="execute"&&(value as {type?:string}).type==="super_line";
    const base=pencil&&committed?.revision===revision&&deltaRead?.canUseBase(committed.projection)?committed:undefined;
    const r = await request(op,signal,{[writePayload[op]]:value,...(base?{deltaChordTolerance:chordTolerance}:{}),
      ...(copyReceiptId?{copyReceiptId}:mutationReceiptId?{mutationReceiptId}:{})});
    if (!r.ok) {
      if (lost(r)) return quarantine("unknown");
      settle("ready");
      return r.message?{kind:"rejected",code:r.code,message:r.message}:rejected(r.code);
    }
    if (r.revision === revision) {
      if(identity||extrude)return quarantine("unknown");
      if (!bindingMatches()) return quarantine("none");
      settle("ready");
      return {kind:"unchanged",revision};
    }
    if(op==="copy_bodies_translated"){
      const expectedIds=new Set((value as readonly ExactTranslatedCopyV2[]).map(t=>t.newBodyId));
      const output=(r.data as {result?:{reply?:{output?:{kind:string;change?:{upserted?:unknown[];removed?:unknown[]}}}}}).result?.reply?.output;
      const returned=output?.change?.upserted;
      if(output?.kind!=="edited" || !Array.isArray(returned) || !Array.isArray(output.change?.removed) ||
         output.change.removed.length || returned.length!==expectedIds.size ||
         returned.some(id=>typeof id!=="string"||!expectedIds.delete(id))) return quarantine("unknown");
    }
    revision = r.revision;
    if(identity&&!matchesLayerCreationChangeV2(identity,(r.data as {result:{reply:{output?:unknown}}}).result.reply.output))return quarantine("committed");
    // No projection means we cannot publish or pretend Rust rolled back.
    const output=executeOutput(r);
    if(extrude&&(output?.kind!=="edited"||!matchesExactExtrudeBatchChangeV2(extrude,output.change)))return quarantine("committed");
    const validate=identity?(projection:T)=>matchesLayerCreationProjectionV2(identity,projection):
      extrude?(projection:T)=>matchesExactExtrudeBatchProjectionV2(extrude,projection):undefined;
    const data=r.data as {result:{delta?:unknown;mutationReceipt?:{id?:unknown;kind?:unknown;revision?:unknown;topology?:unknown}}};
    const rawChange=output?.kind==="edited"?output.change:undefined;
    // Native root transforms verify that the original topology ID sets
    // remain identical even when a compact receipt omits the identity rows.
    const compact=data.result.mutationReceipt;
    const change:KernelEditChangeV2|undefined=rawChange&&mutationKind==="transform_batch"&&
      compact?.id===mutationReceiptId&&compact?.kind===mutationKind&&compact.revision===revision&&compact.topology==="on_demand"?
      {...rawChange,rootTopologyIdsPreserved:true}:rawChange;
    // Legacy Block creation/Insert receipts can omit graph row IDs. Retain
    // the declared occurrence only as a hint attached to this successful
    // write; the observer must authenticate it against adjacent projections.
    const block=op==="execute"?(value as {type?:unknown;edit?:{kind?:unknown;edit?:{operation?:unknown;instance?:{id?:unknown;owner?:{kind?:unknown}}}}}):undefined;
    const placement=block?.type==="document_edit"&&block.edit?.kind==="block"?block.edit.edit:undefined;
    const instance=placement?.instance;
    const declaredNewOccurrenceId=placement&&["define_with_initial_instance","define_at_base_with_initial_instance","insert"].includes(String(placement.operation))&&
      instance?.owner?.kind==="model"&&typeof instance.id==="string"?instance.id:undefined;
    if(base&&data.result.delta!==undefined)
      return publishRead("committed",{...data,result:data.result.delta},base,validate,change,signal,declaredNewOccurrenceId);
    return readAndPublish("committed",signal,validate,change,declaredNewOccurrenceId);
  }

  async function applyTomoAi(expected:ExactAuthoringLeaseV2,id:string,selectionIds:string[]):Promise<Outcome>{
    const error=readyError(expected);if(error)return rejected(error);
    if(!client.applyTomoAi)return rejected("kernelUnavailable");
    if(!hold())return rejected("busy");
    begin();
    let r:KernelSessionV2TransportReceipt;
    try{r=await client.applyTomoAi(id,{...expected,selectionIds});}catch{return quarantine("unknown");}
    if(r.kind==="transportError"){if(r.uncertain)return quarantine("unknown");settle("ready");return rejected(r.code);}
    try{const data=readKernelSessionReplyV2(r),native=data.result?.reply;
      if(data.protocolVersion!==2||data.ok!==true||data.documentId!==documentId||data.result?.op!=="execute"||data.revision!==revision+1||native?.revision!==revision+1||native?.base_revision!==revision||native.output?.kind!=="edited")return quarantine("unknown");
      revision=data.revision;return readAndPublish("committed",undefined,undefined,native.output.change);
    }catch{return quarantine("unknown");}
  }
  const acceptDxf=(expected:ExactAuthoringLeaseV2,review:{token:string})=>dispatchWrite(expected,"accept_dxf",review);
  const execute=(expected:ExactAuthoringLeaseV2,command:unknown,signal?:AbortSignal)=>
    dispatchWrite(expected,"execute",command,signal);
  const extrudeProfile = (expected: ExactAuthoringLeaseV2, profile: unknown, signal?: AbortSignal) =>
    dispatchWrite(expected,"extrude_profile",profile,signal);
  const loftSections = (expected: ExactAuthoringLeaseV2, loft: unknown, signal?: AbortSignal) =>
    dispatchWrite(expected,"loft_sections",loft,signal);
  const planarSrf = (expected: ExactAuthoringLeaseV2, literalProfile: unknown, signal?: AbortSignal) =>
    dispatchWrite(expected,"planar_srf",literalProfile,signal);
  const bakeBlueprint = (expected: ExactAuthoringLeaseV2, blueprint: unknown, signal?: AbortSignal) =>
    dispatchWrite(expected,"bake_blueprint_exact",blueprint,signal);

  const copyBodiesTranslated = (expected:ExactAuthoringLeaseV2, transfers:readonly ExactTranslatedCopyV2[], signal?:AbortSignal) =>
    dispatchWrite(expected,"copy_bodies_translated",transfers,signal);

  /** Open is staged by project IO against this controller's fresh incarnation.
   * Adoption synchronously accepts the validated projection AND metadata, or
   * returns false without writing either. Never stage twice or retire an adopted body. */
  async function stageOpen<C extends StagedExactAuthoringCandidateV2<T>>(
    loadDetached: () => Promise<C>, adopt: (candidate: C, lease: ExactAuthoringLeaseV2) => boolean,
  ): Promise<Outcome> {
    if (phase !== "new") return rejected(phase === "pending" ? "busy" : "alreadyUsed");
    begin();
    let candidate: C;
    try { candidate = await loadDetached(); }
    catch { settle("closed"); return rejected("stageOpenFailed"); }
    if (candidate.documentId !== documentId || !Number.isSafeInteger(candidate.revision) || candidate.revision < 0) {
      settle("closed");
      return rejected("invalidStagedLease");
    }
    async function retire(code: string): Promise<Outcome> {
      try { await candidate.retire(); } catch { /* Detached only; never retry an uncertain close. */ }
      settle("closed");
      return rejected(code);
    }
    let current = false;
    try { current = candidate.current(); } catch { /* Superseded. */ }
    if (!current) return retire("staleStage");
    const next = Object.freeze({documentId,revision:candidate.revision});
    try {
      if (!adopt(candidate,next)) return retire("stageRejected");
    } catch {
      // Adoption could already have published before an unexpected throw.
      // Do not close an incarnation that could now be the live document.
      revision = next.revision;
      return quarantine("none");
    }
    revision = next.revision;
    committed={revision,projection:candidate.projection};
    settle("ready");
    return {kind:"published",revision};
  }

  /** The IO owner captures/validates metadata and returns a deferred download.
   * The supplied port can send exactly one checkpoint at this owned revision. */
  async function librarySave(expected:ExactAuthoringLeaseV2,write:()=>Promise<string>) {
    if(readyError(expected))throw Error("SaveToLibrary: exact document is busy or changed.");
    begin();
    try{return await write();}
    finally{settle("ready");} // persistence cannot mutate the kernel model
  }
  async function checkpoint<W>(
    expected: ExactAuthoringLeaseV2, prepare: PrepareCheckpointV2<W>, signal?: AbortSignal,
  ): Promise<Outcome | {kind:"checkpoint";revision:number;prepared:W}> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (signal?.aborted) return rejected("cancelled");
    const token = begin(), pinned = lease();
    let requested = false, acknowledged = false, uncertain = false;
    const current = () => !signal?.aborted && token === operation && matches(pinned) && bindingMatches() &&
      (phase === "ready" || phase === "pending");
    const port = async (input: string) => {
      const q = JSON.parse(input);
      if (!current() || phase !== "pending" || requested || q.protocolVersion !== 2 ||
          q.op !== "checkpoint" || q.documentId !== pinned.documentId || q.expectedRevision !== pinned.revision)
        throw Error("Invalid exact checkpoint request.");
      requested = true;
      let r: KernelSessionV2TransportReceipt;
      try { r = await client.send(input,signal); }
      catch (e) { uncertain = true; throw e; }
      if (r.kind === "transportError") {
        uncertain = r.uncertain || ["documentQuarantined","documentNotOpen","staleRevision"].includes(r.code);
        throw Error(r.code);
      }
      try {
        const data = readKernelSessionReplyV2(r);
        if (data.protocolVersion !== 2 ||
            (data.documentId !== undefined && data.documentId !== pinned.documentId)) throw Error("invalidReply");
        if (data.ok === false && typeof data.error?.code === "string") {
          uncertain = ["documentQuarantined","documentNotOpen","staleRevision"].includes(data.error.code) ||
            (data.revision !== undefined && data.revision !== pinned.revision);
          return r.output;
        }
        if (data.ok !== true || data.documentId !== pinned.documentId || data.revision !== pinned.revision ||
            data.result?.op !== "checkpoint" || typeof data.result.archive !== "string" || !data.result.archive.length)
          throw Error("invalidReply");
        acknowledged = true;
        return r;
      } catch (e) { uncertain = true; throw e; }
    };
    try {
      const prepared = await prepare(pinned,current,port);
      if (uncertain || !bindingMatches()) return quarantine("none");
      if (!acknowledged || !current()) { settle("ready"); return rejected("checkpointRejected"); }
      settle("ready");
      return {kind:"checkpoint",revision,prepared};
    } catch(error) {
      if (uncertain || !bindingMatches()) return quarantine("none");
      settle("ready");
      return {kind:"rejected" as const,code:"checkpointRejected",message:error instanceof Error?error.message:"Try Save again from the current project."};
    }
  }
  function executeOutput(r:Extract<Reply,{ok:true}>) {
    return (r.data as {result:{reply:{output?:{kind?:string;lease?:WirePreviewLeaseV2;
      change?:PreviewChangeV2}}}}).result.reply.output;
  }
  function unexpectedAdvance(next:number):Outcome {
    revision=next;
    return quarantine("committed");
  }
  // Cleanup is never aborted after a preview request is dispatched: Rust may
  // already hold a lease even if the pointer or document moved in the UI.
  async function discardPreview():Promise<Outcome> {
    const draft=activePreview;
    if(draft){
      const r=await request("execute",undefined,{command:{type:"cancel_preview",lease:draft.wire}});
      if(!r.ok)return quarantine("none");
      if(r.revision!==revision)return unexpectedAdvance(r.revision);
      if(executeOutput(r)?.kind!=="preview_cancelled")return quarantine("none");
      activePreview=undefined;
      notifyState();
    }
    settle("ready");
    return {kind:"unchanged",revision};
  }
  async function rejectPreview(code:string,message?:string):Promise<Outcome> {
    const cleaned=await discardPreview();
    return cleaned.kind!=="unchanged"?cleaned:message?{kind:"rejected",code,message}:rejected(code);
  }
  function previewTarget(expected:ExactAuthoringLeaseV2,owner:string,target:SinglePreviewTargetV2,command:unknown,
    signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T>>;
  function previewTarget(expected:ExactAuthoringLeaseV2,owner:string,target:UnionPreviewTargetV2,command:unknown,
    signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactUnionPreviewLeaseV2>>;
  function previewTarget(expected:ExactAuthoringLeaseV2,owner:string,target:MultiPreviewTargetV2,command:unknown,
    signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactPreviewOutputsLeaseV2>>;
  async function previewTarget(
    expected:ExactAuthoringLeaseV2,owner:string,target:SinglePreviewTargetV2|MultiPreviewTargetV2,command:unknown,
    signal?:AbortSignal,
  ):Promise<ExactPreviewOutcomeV2<T,PreviewTokenV2>> {
    const error=readyError(expected,true);
    if(error)return rejected(error);
    if(isLayerCreationCommandV2(command)&&!("bodyId" in target&&
      (target.layerPeekKind||target.m2?.kind==="curve")))return rejected("invalidPreviewTarget");
    if(!owner.trim()||("bodyId" in target&&!target.bodyId.trim())||
       !command||typeof command!=="object"||Array.isArray(command))return rejected("invalidRequest");
    if(signal?.aborted)return rejected("cancelled");
    const stillCurrent="outputs" in target?target.stillCurrent:undefined;
    if(!previewAuthorityMatches(stillCurrent))return rejected("stalePreviewAuthority");
    const previous=activePreview?.lease;
    if(previous&&(previous.owner!==owner||
       ("outputs" in previous ? !("outputs" in target)||
         ("unionOperands" in previous)!==!!target.unionOperands : !("bodyId" in target)||previous.bodyId!==target.bodyId)))
      return rejected("previewOwned");
    if(!hold())return rejected("busy");
    begin();
    if(activePreview)activePreview.rendered=false;
    const r=await request("execute",undefined,{command:{type:"preview",owner,base_revision:revision,edit:command}});
    if(!r.ok){
      if(lost(r))return quarantine("none");
      const retired=await rejectPreview(r.code,r.message);
      return "bodyId" in target&&target.m2?.setPt&&r.previewUnchanged&&retired.kind==="rejected"
        ?{kind:"unchanged",revision}:retired;
    }
    if(r.revision!==revision)return unexpectedAdvance(r.revision);
    const output=executeOutput(r),native=output?.lease,priorWire=activePreview?.wire;
    if(output?.kind!=="preview"||!native||typeof native.session!=="string"||!native.session||
      native.owner!==owner||native.base_revision!==revision||!Number.isSafeInteger(native.generation)||native.generation<1||
      (priorWire&&(priorWire.session!==native.session||priorWire.generation>=native.generation)))return quarantine("none");
    const wire=Object.freeze({session:native.session,owner,generation:native.generation,base_revision:revision});
    let pending=Object.freeze({...lease(),owner,generation:wire.generation,
      ...("outputs" in target?{outputs:target.outputs,
        ...(target.unionOperands?{unionOperands:target.unionOperands}:{})}:{bodyId:target.bodyId})}) as PreviewTokenV2;
    activePreview={lease:pending,wire,rendered:false,stillCurrent};
    notifyState();
    const changed=output.change;
    const joint="bodyId" in target && "type" in command && command.type==="move_pencil_joint" && Array.isArray(changed?.upserted)
      ? changed.upserted.map((id:string)=>({id,kind:"body" as const})) : undefined;
    const scope="outputs" in target?target.booleanScope:undefined;
    const replacement=scope?readExactBooleanPreviewReceiptV2(scope,changed,EXACT_PREVIEW_OUTPUT_LIMIT_V2):undefined;
    if(scope){
      if(!replacement||!("outputs" in pending))return rejectPreview("invalidPreviewTarget");
      pending=Object.freeze({...pending,outputs:replacement.outputs,maskedIds:replacement.maskedIds,
        ...((scope.command.type==="fillet_edges"||scope.command.type==="chamfer_edges"||isSolidBatchCommandV2(scope.command))?{edgeFeature:true as const}:{})});
      activePreview.lease=pending;activePreview.booleanReceipt=replacement;
    }
    const bound="outputs" in target?target.boundSource:undefined;
    const boundIds=bound&&"outputs" in target?boundOffsetObjectIdsV2(target.outputs,changed):undefined;
    const m2="bodyId" in target?target.m2:undefined;
    const requested=m2?m2PreviewIds(m2,changed):undefined;
    if(isLayerCreationCommandV2(command)){
      if(m2?.kind==="curve"){
        const identities=layerCreationIdentitiesV2(command);
        if(!identities||!identities.every(id=>layerCreationDisplayKindV2(id.kind)==="curve")||
          !matchesLayerCreationChangeV2(identities,{kind:"edited",change:changed}))return rejectPreview("invalidPreviewTarget");
      }else{
        const identity=layerCreationIdentityV2(command);
        if(!identity||!("bodyId" in target)||target.bodyId!==identity.entityId||target.layerPeekKind!==layerCreationDisplayKindV2(identity.kind)||
          !matchesLayerCreationChangeV2(identity,{kind:"edited",change:changed}))return rejectPreview("invalidPreviewTarget");
      }
    }
    if(m2){
      if(!requested)return rejectPreview("invalidPreviewTarget");
    }else if("outputs" in target){
      const matchesChange=replacement|| (bound?!!boundIds:target.extrude?matchesExactExtrudeBatchChangeV2(target.extrude,changed):
        "unionOperands" in pending?unionReplacementChangeV2(pending,changed):onlyOutputUpsertsV2(target.outputs,changed));
      if(!matchesChange)return rejectPreview("invalidPreviewTarget");
    }else if(!Array.isArray(changed?.upserted)||!changed.upserted.includes(target.bodyId)||
       new Set(changed.upserted).size!==changed.upserted.length||
       (!joint&&changed.upserted.some(id=>id!==target.bodyId&&!target.curveSources?.includes(id)))||
       !Array.isArray(changed.removed)||changed.removed.length)return rejectPreview("invalidPreviewTarget");
    if(signal?.aborted||!bindingMatches())return rejectPreview(signal?.aborted?"cancelled":"staleRevision");
    if(!previewAuthorityMatches(stillCurrent))return rejectPreview("stalePreviewAuthority");
    const ids="outputs" in target ? replacement?.outputs??target.outputs : joint ?? [{id:target.bodyId,kind:target.layerPeekKind??(target.curveSources?"curve":"body")}];
    let data:unknown;
    if(m2?.setPt&&requested&&requested.length>EXACT_PREVIEW_OUTPUT_LIMIT_V2){
      // This is one prepared edit and one lease, paged for display only.
      // Never publish or paint an incomplete collection of changed objects.
      const views:unknown[]=[];
      let undoDepth:number|undefined,redoDepth:number|undefined;
      for(let i=0;i<requested.length;i+=EXACT_PREVIEW_OUTPUT_LIMIT_V2){
        const entityIds=requested.slice(i,i+EXACT_PREVIEW_OUTPUT_LIMIT_V2);
        const page=await request("read",undefined,{previewLease:wire,entityIds});
        if(!page.ok)return lost(page)?quarantine("none"):rejectPreview(page.code,page.message);
        if(signal?.aborted||!bindingMatches())return rejectPreview(signal?.aborted?"cancelled":"staleRevision");
        const {result}=page.data as {result:{views:unknown;undoDepth:number;redoDepth:number;documentGraph?:unknown;offsetPairBinding?:unknown}};
        if(hasKernelReadDeltaFieldsV2(page.data)||result.documentGraph!==undefined||result.offsetPairBinding!==undefined||
          !Number.isSafeInteger(result.undoDepth)||result.undoDepth<0||!Number.isSafeInteger(result.redoDepth)||result.redoDepth<0||
          (undoDepth!==undefined&&(undoDepth!==result.undoDepth||redoDepth!==result.redoDepth))||
          !Array.isArray(result.views)||!m2PreviewRows(m2,entityIds,result.views))return rejectPreview("invalidPreviewDisplay");
        undoDepth=result.undoDepth;redoDepth=result.redoDepth;
        views.push(...result.views);
      }
      data={protocolVersion:2,ok:true,documentId,revision,result:{op:"read",undoDepth,redoDepth,views}};
    }else{
      const view=await request("read",undefined,{previewLease:wire,
        ...(replacement&&!ids.length ? {entityId:replacement.maskedIds[0]} :
          requested ? (requested.length>1 ? {entityIds:requested} : {entityId:requested[0]}) :
          "outputs" in target||joint||target.layerPeekKind ? {entityIds:ids.map(o=>o.id)} : {entityId:target.bodyId})});
      if(!view.ok)return lost(view)?quarantine("none"):rejectPreview(view.code);
      if(signal?.aborted||!bindingMatches())return rejectPreview(signal?.aborted?"cancelled":"staleRevision");
      if(!previewAuthorityMatches(stillCurrent))return rejectPreview("stalePreviewAuthority");
      data=view.data;
    }
    const result=(data as {result:{views?:unknown;offsetPairBinding?:unknown;documentGraph?:unknown}}).result;
    if(bound&&boundIds&&"outputs" in pending){
      const binding=decodeBoundOffsetV2(bound,wire,pending.outputs,boundIds,result.offsetPairBinding);
      if(!binding||result.documentGraph!==undefined)return rejectPreview("invalidOffsetBinding");
      pending=Object.freeze({...pending,boundOffset:binding});activePreview.lease=pending;
    }else if(result.offsetPairBinding!==undefined)return rejectPreview("unexpectedOffsetBinding");
    const rows=result.views;
    const expectedKinds=new Map(ids.map(o=>[o.id,o.kind]));
    if(m2?!m2PreviewRows(m2,requested!,rows):(!Array.isArray(rows)||rows.length!==ids.length||new Set(rows.map(row=>row?.entityId)).size!==ids.length||
       rows.some(row=>!expectedKinds.has(row?.entityId)||row?.display?.kind!==expectedKinds.get(row.entityId)||
         row.display.status!=="ready")))return rejectPreview("invalidPreviewDisplay");
    let projection:T|undefined;
    try{projection=project(data,lease());}
    catch{return rejectPreview("invalidPreviewDisplay");}
    if(projection===undefined)return rejectPreview("invalidPreviewDisplay");
    activePreview.projection=projection;
    phase="ready"; // Keep the Store hold until a confirmed commit or cancellation.
    return {kind:"preview",revision,lease:pending,projection};
  }
  const previewEdit=(expected:ExactAuthoringLeaseV2,owner:string,bodyId:string,command:unknown,signal?:AbortSignal)=>
    previewTarget(expected,owner,{bodyId},command,signal);
  /** Detached native batch draft. The expected output identities are pinned
   * before RPC; deletions and document graph/instance edits need a separate
   * presentation contract and must not be certified by geometry alone.
   * The host must pin selection, construction plane, and object authority
   * in stillCurrent; those can change without advancing the Rust revision. */
  function previewOutputs(expected:ExactAuthoringLeaseV2,owner:string,outputs:readonly ExactPreviewOutputV2[],command:unknown,
      stillCurrent:()=>boolean,signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactPreviewOutputsLeaseV2>> {
    if(typeof stillCurrent!=="function"||!Array.isArray(outputs)||!outputs.length||outputs.length>EXACT_PREVIEW_OUTPUT_LIMIT_V2||
       outputs.some(o=>!o||typeof o.id!=="string"||!o.id.trim()||(o.kind!=="curve"&&o.kind!=="body"&&o.kind!=="point"))||
       new Set(outputs.map(o=>o.id)).size!==outputs.length)return Promise.resolve(rejected("invalidPreviewTarget"));
    return previewTarget(expected,owner,{outputs:Object.freeze(outputs.map(({id,kind})=>Object.freeze({id,kind}))),stillCurrent},command,signal);
  }
  /** Disposable whole-batch extrusion read. Verify every native body and
   * authored UUID under the same lease, then retire before showing the ghost. */
  async function peekExtrudeOutputs(expected:ExactAuthoringLeaseV2,owner:string,outputs:readonly ExactPreviewOutputV2[],command:unknown,stillCurrent:()=>boolean,signal?:AbortSignal){
    const extrude=exactExtrudeBatchExpectedV2(command);
    if(!extrude||typeof stillCurrent!=="function"||outputs.length>EXACT_PREVIEW_OUTPUT_LIMIT_V2||
       outputs.some(o=>o.kind!=="body")||new Set(outputs.map(o=>o.id)).size!==outputs.length||!exactOutputIdsV2(outputs,extrude.outputs.map(o=>o.id)))return rejected("invalidPreviewTarget");
    const result=await previewTarget(expected,owner,{outputs:Object.freeze(outputs.map(o=>Object.freeze({...o}))),stillCurrent,extrude},command,signal);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreviewOutputs(expected,result.lease);
    return retired.kind==="unchanged"?{kind:"projection",projection:result.projection} as const:retired;
  }
  /** Only the bounded ordered native union can use a replacement lease.
   * No application caller until a live renderer can mask all originals. */
  function previewUnionReplacement(expected:ExactAuthoringLeaseV2,owner:string,operands:readonly string[],
      stillCurrent:()=>boolean,signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactUnionPreviewLeaseV2>> {
    if(typeof stillCurrent!=="function"||!Array.isArray(operands)||operands.length<3||operands.length>16||
      [...operands].some(id=>typeof id!=="string"||!id.trim()||id.trim()!==id||/[\x00-\x1f\x7f-\x9f]/.test(id))||
      new Set(operands).size!==operands.length)return Promise.resolve(rejected("invalidPreviewTarget"));
    const unionOperands=Object.freeze([...operands]),outputs=Object.freeze([Object.freeze({id:unionOperands[0],kind:"body" as const})]);
    return previewTarget(expected,owner,{outputs,unionOperands,stillCurrent},
      {type:"boolean_many",operation:"union",operands:unionOperands},signal);
  }
  /** A staged Boolean reads the actual native outputs, including no outputs.
   * The old narrow union helper above remains for compatibility. */
  function previewBooleanReplacement(expected:ExactAuthoringLeaseV2,owner:string,command:ExactBooleanReplacementCommandV2,
      source:KernelReadProjectionV2,stillCurrent:()=>boolean,signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactUnionPreviewLeaseV2>> {
    const scope=source===(committed?.projection as unknown)?exactBooleanPreviewScopeV2(command,source):undefined;
    if(typeof stillCurrent!=="function"||!scope)return Promise.resolve(rejected("invalidPreviewTarget"));
    return previewTarget(expected,owner,{outputs:[],unionOperands:scope.operands,booleanScope:scope,stillCurrent},scope.command,signal);
  }
  function previewEdgeReplacement(expected:ExactAuthoringLeaseV2,owner:string,command:ExactEdgeFeatureBatchV2,
      source:KernelReadProjectionV2,stillCurrent:()=>boolean,signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactUnionPreviewLeaseV2>> {
    const scope=source===(committed?.projection as unknown)?exactEdgePreviewScopeV2(command,source):undefined;
    if(typeof stillCurrent!=="function"||!scope||scope.operands.length>EXACT_PREVIEW_OUTPUT_LIMIT_V2)return Promise.resolve(rejected("invalidPreviewTarget"));
    return previewTarget(expected,owner,{outputs:[],unionOperands:scope.operands,booleanScope:scope,stillCurrent},scope.command,signal);
  }
  function previewSolidBatchReplacement(expected:ExactAuthoringLeaseV2,owner:string,command:ExactSolidBatchFeatureCommandV2,
      source:KernelReadProjectionV2,stillCurrent:()=>boolean,signal?:AbortSignal):Promise<ExactPreviewOutcomeV2<T,ExactUnionPreviewLeaseV2>> {
    const scope=source===(committed?.projection as unknown)?exactSolidBatchPreviewScopeV2(command,source):undefined;
    if(typeof stillCurrent!=="function"||!scope)return Promise.resolve(rejected("invalidPreviewTarget"));
    return previewTarget(expected,owner,{outputs:[],unionOperands:scope.operands,booleanScope:scope,stillCurrent},scope.command,signal);
  }
  /** A hover is only a targeted connector read; close the native lease before
   * exposing it, so save/undo do not depend on the lifetime of a pointermove. */
  async function peekCornerConnector(expected:ExactAuthoringLeaseV2,connector:string,command:ExactCornerCommandV2){
    const edit=command.edits[0];
    if(edit.connector!==connector||edit.incoming===connector||edit.outgoing===connector)
      return rejected("invalidPreviewTarget");
    const result=await previewTarget(expected,connector,{bodyId:connector,curveSources:[edit.incoming,edit.outgoing]},command);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged" ? {kind:"projection",projection:result.projection} as const : retired;
  }
  /** Real two-output lease, retained through the actual paint/commit or cancellation. */
  async function prepareOffsetPair(expected:ExactAuthoringLeaseV2,command:import("./orderedExactEditV2").OffsetEdit,stillCurrent:()=>boolean){
    const e=command.edits[0];
    if(e.both_sides!==true||e.distance===null||!Number.isFinite(e.distance)||e.distance<=0)return rejected("invalidPreviewTarget");
    const outputs=[1,2].map(i=>({kind:"curve" as const,id:e.output_prefix+":"+i}));
    const bound=boundOffsetSourceV2(committed?.projection,e.curve);
    const r=bound?await previewTarget(expected,e.output_prefix,{outputs:Object.freeze(outputs.map(o=>Object.freeze(o))),stillCurrent,boundSource:bound},command):
      await previewOutputs(expected,e.output_prefix,outputs,command,stillCurrent);
    if(r.kind!=="preview")return r;
    const {lease:token,projection}=r;
    const source=e.curve;
    async function side(point:readonly [number,number]):Promise<import("./orderedExactEditV2").OffsetSideVerdictV2>{
      const draft=activePreview;
      const current=()=>!readyError(expected,true)&&!!draft&&activePreview===draft&&draft.lease===token&&
        draft.projection===projection&&previewAuthorityMatches(draft.stillCurrent);
      if(!draft||!current()||point.length!==2||!point.every(Number.isFinite))return "unknown";
      const pick=[point[0],point[1]] as const,w=draft.wire;
      const r=await request("query_offset_preview_side",undefined,{source,pick,previewLease:w});
      if(!current()||!r.ok)return "unknown";
      const q=(r.data as {result?:{source?:unknown;pick?:unknown;side?:unknown;previewLease?:Partial<WirePreviewLeaseV2>}}).result;
      const l=q?.previewLease;
      return q?.source===source&&Array.isArray(q.pick)&&q.pick.length===2&&q.pick[0]===pick[0]&&q.pick[1]===pick[1]&&
        l?.session===w.session&&l.owner===w.owner&&l.generation===w.generation&&l.base_revision===w.base_revision&&
        (q.side==="same"||q.side==="opposite"||q.side==="zero")?q.side:"unknown";
    }
    return {kind:"pair",lease:token,projection,side,
      mark:(ids:readonly string[])=>markPreviewOutputsRendered(expected,token,ids,projection),
      commit:()=>commitPreviewOutputs(expected,token),cancel:()=>cancelPreviewOutputs(expected,token)} as const;
  }
  async function peekOffsetCurve(expected:ExactAuthoringLeaseV2,command:import("./orderedExactEditV2").OffsetEdit){
    if(command.edits[0].both_sides)return rejected("pairPreviewRequired");
    const id=command.edits[0].output_prefix+":1";
    const result=await previewTarget(expected,id,{bodyId:id,curveSources:[]},command);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged"?{kind:"projection",projection:result.projection} as const:retired;
  }
  async function peekLayerGeometry(expected:ExactAuthoringLeaseV2,command:unknown){
    const id=layerCreationIdentityV2(command);if(!id)return rejected("invalidPreviewTarget");
    const result=await previewTarget(expected,id.entityId,{bodyId:id.entityId,layerPeekKind:layerCreationDisplayKindV2(id.kind)},command);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged"?{kind:"projection",projection:result.projection} as const:retired;
  }
  async function peekLayerBody(expected:ExactAuthoringLeaseV2,command:unknown){
    const id=layerCreationIdentityV2(command);
    return id&&layerCreationDisplayKindV2(id.kind)==="body"?peekLayerGeometry(expected,command):rejected("invalidPreviewTarget");
  }
  async function peekLayerBox(expected:ExactAuthoringLeaseV2,command:unknown){
    return layerCreationIdentityV2(command)?.kind==="box"?peekLayerBody(expected,command):rejected("invalidPreviewTarget");
  }
  // A pencil hover is a read of one revision. Never hold the authoring
  // lease or queue the user's next click behind a preview/cancel roundtrip.
  async function peekPencil(expected:ExactAuthoringLeaseV2,pencil:unknown){
    if(readyError(expected))return;
    const result=await request("read",undefined,{pencil});
    if(!result.ok||readyError(expected))return;
    return project(result.data,expected);
  }
  /** A native Box appearance is a passive read, not a transient write.
   * The authoring slot remains free for the user's actual final click. */
  function peekBoxDraft(expected:ExactAuthoringLeaseV2,command:unknown,signal?:AbortSignal){
    return peekDetachedCreationDraft(expected,command,"boxDraft",kind=>kind==="box"||kind==="box_mm",signal);
  }
  function peekCreationDraft(expected:ExactAuthoringLeaseV2,command:unknown,signal?:AbortSignal){
    return peekDetachedCreationDraft(expected,command,"creationDraft",kind=>kind==="cylinder"||kind==="cone"||kind==="planar_srf"||kind==="loft_sections",signal);
  }
  async function peekDetachedCreationDraft(expected:ExactAuthoringLeaseV2,command:unknown,scope:"boxDraft"|"creationDraft",allowed:(kind:unknown)=>boolean,signal?:AbortSignal){
    const identity=layerCreationIdentityV2(command),raw=command as {type?:string;id?:string}|undefined;
    const id=identity?(allowed(identity.kind)?identity.entityId:undefined):allowed(raw?.type)?raw?.id:undefined;
    if(typeof id!=="string"||!id)return rejected("invalidPreviewTarget");
    const before=readyError(expected);if(before)return rejected(before);
    const r=await request("read",signal,scope==="boxDraft"?{boxDraft:command}:{creationDraft:command});
    const after=readyError(expected);if(after)return rejected(after);
    if(!r.ok||signal?.aborted)return rejected(r.ok?"cancelled":r.code);
    const rows=(r.data as {result?:{views?:{entityId?:unknown;display?:{kind?:unknown;status?:unknown}}[]}}).result?.views;
    if(!Array.isArray(rows)||rows.length!==1||rows[0]?.entityId!==id||rows[0].display?.kind!=="body"||rows[0].display?.status!=="ready")
      return rejected("invalidPreviewDisplay");
    try{
      const projection=project(r.data,expected);
      return projection===undefined?rejected("invalidPreviewDisplay"):{kind:"projection",projection} as const;
    }catch{return rejected("invalidPreviewDisplay");}
  }
  async function peekM2(expected:ExactAuthoringLeaseV2,command:M2Command,splitKinds?:readonly ("curve"|"body")[],signal?:AbortSignal){
    const plan=m2PreviewPlan(command,splitKinds);if(!plan)return rejected("invalidPreviewTarget");
    const result=await previewTarget(expected,plan.owner,{bodyId:plan.owner,m2:plan},command,signal);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged"?{kind:"projection",projection:result.projection} as const:retired;
  }
  function markPreviewRendered(expected:ExactAuthoringLeaseV2,token:ExactPreviewLeaseV2):boolean {
    if(readyError(expected,true)||!activePreview||activePreview.lease!==token||"outputs" in token)return false;
    activePreview.rendered=true;
    return true;
  }
  function markPreviewOutputsRendered(expected:ExactAuthoringLeaseV2,token:ExactPreviewOutputsLeaseV2,
      paintedIds:readonly string[],projection:T):boolean {
    if(readyError(expected,true)||!activePreview||activePreview.lease!==token||!("outputs" in token)||"unionOperands" in token||
       activePreview.projection!==projection||
       !previewAuthorityMatches(activePreview.stillCurrent)||!exactOutputIdsV2(token.outputs,paintedIds))return false;
    activePreview.rendered=true;
    return true;
  }
  /** Both the survivor draw and the complete mask must still belong to this
   * live projection. The renderer supplies a revocable mask proof callback. */
  function markPreviewUnionReplacementRendered(expected:ExactAuthoringLeaseV2,token:ExactUnionPreviewLeaseV2,
      paintedIds:readonly string[],maskedIds:readonly string[],projection:T,maskCurrent:()=>boolean):boolean {
    if(readyError(expected,true)||!activePreview||activePreview.lease!==token||!("unionOperands" in token)||
      activePreview.projection!==projection||typeof maskCurrent!=="function"||
      !previewAuthorityMatches(activePreview.stillCurrent)||!previewAuthorityMatches(maskCurrent)||
      !exactOutputIdsV2(token.outputs,paintedIds)||
      !exactOutputIdsV2((token.maskedIds??token.unionOperands).map(id=>({id,kind:"body"})),maskedIds))return false;
    activePreview.maskCurrent=maskCurrent;
    activePreview.rendered=true;
    return true;
  }
  async function cancelPreviewTarget(expected:ExactAuthoringLeaseV2,token:PreviewTokenV2):Promise<Outcome> {
    if(phase!=="ready")return rejected(phase==="pending"?"busy":phase);
    // Cleanup is safe even when the Store has already detached this incarnation.
    if(!matches(expected)||!activePreview||activePreview.lease!==token)return rejected("stalePreview");
    begin();
    return discardPreview();
  }
  async function commitPreviewTarget(expected:ExactAuthoringLeaseV2,token:PreviewTokenV2,signal?:AbortSignal):Promise<Outcome> {
    const error=readyError(expected,true);
    if(error)return rejected(error);
    const draft=activePreview;
    if(!draft||draft.lease!==token)return rejected("stalePreview");
    if(!previewAuthorityMatches(draft.stillCurrent)||
      ("unionOperands" in token&&draft.rendered&&(typeof draft.maskCurrent!=="function"||!previewAuthorityMatches(draft.maskCurrent)))){
      begin();
      return rejectPreview("stalePreviewAuthority");
    }
    if(!draft.rendered)return rejected("previewNotRendered");
    begin();
    if(signal?.aborted)return rejectPreview("cancelled");
    const r=await request("execute",signal,{command:{type:"commit_preview",lease:draft.wire}});
    if(!r.ok)return lost(r)?quarantine("unknown"):rejectPreview(r.code,r.message);
    if(r.revision===revision)return quarantine("none");
    revision=r.revision;
    const output=executeOutput(r),replacement=draft.booleanReceipt;
    if(output?.kind!=="edited")return quarantine("committed");
    const bound="outputs" in token?token.boundOffset:undefined;
    if("outputs" in token){
      const matchesChange=replacement?replacement.matchesCommit(output.change):
        "unionOperands" in token?unionReplacementChangeV2(token,output.change):
        bound?!!boundOffsetObjectIdsV2(token.outputs,output.change,bound.objects):onlyOutputUpsertsV2(token.outputs,output.change);
      if(!matchesChange)return quarantine("committed");
    }
    activePreview=undefined;
    notifyState();
    return readAndPublish("committed",signal,replacement?view=>replacement.matchesProjection(draft.projection,view):
      bound?view=>boundOffsetPublishedV2(view,bound):undefined,output.change);
  }
  const cancelPreview=(expected:ExactAuthoringLeaseV2,token:ExactPreviewLeaseV2)=>cancelPreviewTarget(expected,token);
  const cancelPreviewOutputs=(expected:ExactAuthoringLeaseV2,token:ExactPreviewOutputsLeaseV2)=>cancelPreviewTarget(expected,token);
  const commitPreview=(expected:ExactAuthoringLeaseV2,token:ExactPreviewLeaseV2,signal?:AbortSignal)=>
    "unionOperands" in token?Promise.resolve(rejected("invalidPreviewTarget")):commitPreviewTarget(expected,token,signal);
  const commitPreviewOutputs=(expected:ExactAuthoringLeaseV2,token:ExactPreviewOutputsLeaseV2,signal?:AbortSignal)=>
    "unionOperands" in token?Promise.resolve(rejected("invalidPreviewTarget")):commitPreviewTarget(expected,token,signal);
  const commitPreviewUnionReplacement=(expected:ExactAuthoringLeaseV2,token:ExactUnionPreviewLeaseV2,signal?:AbortSignal)=>
    "unionOperands" in token?commitPreviewTarget(expected,token,signal):Promise.resolve(rejected("invalidPreviewTarget"));
  async function queryStep(
    expected: ExactAuthoringLeaseV2, entity: string, schema: ExactStepSchemaV2 = "ap242", signal?: AbortSignal,
  ): Promise<Outcome | {kind:"step";revision:number;text:string}> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (!entity.trim() || (schema !== "ap214" && schema !== "ap242")) return rejected("invalidRequest");
    if (signal?.aborted) return rejected("cancelled");
    begin();
    const r = await request("execute",signal,{command:{type:"export_step",entity,schema}});
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    if (r.revision !== revision) {
      revision = r.revision;
      return quarantine("committed");
    }
    if (!bindingMatches()) return quarantine("none");
    const output = (r.data as {result:{reply:{output?:{kind?:unknown;text?:unknown}}}}).result.reply.output;
    settle("ready");
    if (output?.kind !== "step" || typeof output.text !== "string" ||
        !output.text.startsWith("ISO-10303-21;") || !output.text.trimEnd().endsWith("END-ISO-10303-21;"))
      return rejected("invalidStepReply");
    return {kind:"step",revision,text:output.text};
  }
  /** An exact numerical query shares the document lease and pending phase,
   * but never acquires an edit lease, refreshes the view, or records history. */
  async function queryMeasurement(
    expected:ExactAuthoringLeaseV2, intent:Parameters<typeof prepareExactMeasurementV2>[1], signal?:AbortSignal,
  ) {
    const error=readyError(expected);
    if(error)return rejected(error);
    const plan=prepareExactMeasurementV2(expected,intent);
    if(!plan)return rejected("invalidRequest");
    if(signal?.aborted)return rejected("cancelled");
    begin();
    const r=await request(plan.op,signal,undefined,plan.request);
    if(!r.ok){
      if(lost(r))return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    if(r.revision!==revision){
      revision=r.revision;
      return quarantine("committed");
    }
    if(!bindingMatches())return quarantine("none");
    const measurement=decodeExactMeasurementV2(plan,r.data,lease());
    settle("ready");
    return measurement?{kind:"measurement" as const,revision,measurement}:rejected("invalidMeasurementReply");
  }
  async function close(signal?: AbortSignal): Promise<Outcome> {
    const error = readyError(lease());
    if (error) return rejected(error);
    begin();
    const r = await request("close",signal);
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    committed=undefined;
    settle("closed");
    return {kind:"closed",revision};
  }
  return {open,stageOpen,refresh,applyTomoAi,acceptDxf,prepareSurfaceFeature,execute,extrudeProfile,loftSections,planarSrf,bakeBlueprint,copyBodiesTranslated,librarySave,checkpoint,queryStep,queryMeasurement,previewEdit,previewOutputs,previewUnionReplacement,previewBooleanReplacement,previewEdgeReplacement,previewSolidBatchReplacement,markPreviewUnionReplacementRendered,commitPreviewUnionReplacement,peekCornerConnector,peekOffsetCurve,prepareOffsetPair,peekLayerBox,peekLayerBody,peekLayerGeometry,peekPencil,peekBoxDraft,peekCreationDraft,peekM2,peekExtrudeOutputs,markPreviewRendered,markPreviewOutputsRendered,cancelPreview,cancelPreviewOutputs,commitPreview,commitPreviewOutputs,close,canSave,canOpenAnother,lockReason,subscribeState:(fn:()=>void)=>{stateListeners.add(fn);return()=>{stateListeners.delete(fn);};},state:()=>({phase,revision})};
}

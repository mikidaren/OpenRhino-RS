import {m2PreviewPlan,m2PreviewIds,m2PreviewRows} from "./m2PreviewV2";
import type {M2Command} from "./m2ToolPortsV2";
import type {ExactCornerCommandV2} from "./exactCurveEditV2";
import type { KernelSessionV2TransportReceipt } from "../api/kernelSessionV2";
import {matchesSurfacePreparationV2} from "../api/kernelPreparedSurfaceV2";
import type {ExactSurfaceFeatureV2,PreparedSurfaceV2} from "./exactSurfacePickToolV2";
import {decodeExactPlanarProfileV2} from "./exactProfileV2";
import {decodeExactMeasurementV2,prepareExactMeasurementV2} from "./exactMeasurementV2";

export type ExactTranslatedCopyV2 = Readonly<{sourceId:string;newBodyId:string;displacement:Readonly<{x:number;y:number;z:number}>}>;
export type ExactAuthoringLeaseV2 = Readonly<{ documentId: string; revision: number }>;
export type ExactPreviewLeaseV2 = Readonly<ExactAuthoringLeaseV2 & {bodyId:string;owner:string;generation:number}>;
type WirePreviewLeaseV2 = Readonly<{session:string;owner:string;generation:number;base_revision:number}>;
type ActivePreviewV2 = {lease:ExactPreviewLeaseV2;wire:WirePreviewLeaseV2;rendered:boolean};
export type ExactPreviewOutcomeV2<T> = Outcome |
  {kind:"preview";revision:number;lease:ExactPreviewLeaseV2;projection:T};
type Phase = "new" | "ready" | "closed" | "pending" | "quarantined";
const writePayload = {execute:"command",extrude_profile:"profile",loft_sections:"loft",planar_srf:"profile",bake_blueprint_exact:"blueprint",copy_bodies_translated:"transfers"} as const;
type WriteOperation = keyof typeof writePayload;
type Operation = "open" | "read" | "prepare_surface_feature" | "measure_angle" | "measure_curve_length" | WriteOperation | "close";
type WritePayload = Partial<Record<typeof writePayload[WriteOperation],unknown>>;
type Write = "none" | "unknown" | "committed";
export type ExactStepSchemaV2 = "ap214" | "ap242";
type Outcome =
  | { kind: "published" | "unchanged" | "closed"; revision: number }
  | { kind: "rejected"; code: string; message?: string }
  | { kind: "quarantined"; write: Write; revision: number };
type Reply =
  | { ok: true; revision: number; data: unknown }
  | { ok: false; code: string; uncertain: boolean; message?: string };

export type StagedExactAuthoringCandidateV2<T> = ExactAuthoringLeaseV2 & Readonly<{
  projection: T;
  current(): boolean;
  retire(): Promise<void>;
}>;
type PrepareCheckpointV2<W> = (
  lease: ExactAuthoringLeaseV2, current: () => boolean, send: (request: string) => Promise<string>,
) => Promise<W>;

export interface ExactAuthoringPortsV2<T> {
  documentId: string;
  chordTolerance: number;
  client: { send(input: string, signal?: AbortSignal): Promise<KernelSessionV2TransportReceipt> };
  project(fullCommittedRead: unknown, current: ExactAuthoringLeaseV2): T | undefined;
  publish(projection: T, current: ExactAuthoringLeaseV2): boolean;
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

export function createExactAuthoringV2<T>({ documentId, chordTolerance, client, project, publish, leaseOwner }: ExactAuthoringPortsV2<T>) {
  let phase: Phase = "new";
  let revision = 0;
  let held = false;
  let operation = 0;
  let activePreview:ActivePreviewV2|undefined;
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
  }
  function quarantine(write: Write): Outcome {
    hold();
    phase = "quarantined";
    return {kind:"quarantined",write,revision};
  }
  async function request(
    op: Operation, signal?: AbortSignal, payload?: WritePayload | {entityId:string;previewLease:WirePreviewLeaseV2} | {entityIds:readonly string[];previewLease:WirePreviewLeaseV2} | {feature:ExactSurfaceFeatureV2},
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
      const data = JSON.parse(r.output);
      if (data.protocolVersion !== 2 || (data.documentId !== undefined && data.documentId !== documentId))
        return invalid;
      if (data.ok === false && typeof data.error?.code === "string") {
        const uncertain = data.revision !== undefined && data.revision !== revision;
        const type=op==="execute"&&payload&&"command" in payload?(payload.command as {type?:unknown})?.type:undefined;
        const detail=typeof type==="string"&&["transform_batch","copy_batch","array_batch","remove_batch","document_edit"].includes(type)&&
          typeof data.error.message==="string"?data.error.message.replace(/[\u0000-\u001f\u007f]/g," ").trim().slice(0,400):"";
        return {ok:false,code:data.error.code,uncertain,...(detail?{message:detail}:{})};
      }
      const rev = data.revision;
      if (data.ok !== true || data.result?.op !== op || data.documentId !== documentId ||
          !Number.isSafeInteger(rev) || !(rev === revision || (mutates(op) && rev === revision + 1)) ||
          ((op === "planar_srf" || op === "bake_blueprint_exact" || op === "copy_bodies_translated") && rev !== revision + 1) ||
          (mutates(op) && (data.result.reply?.revision !== rev || data.result.reply?.base_revision !== revision)))
        return invalid;
      return {ok:true,revision:rev,data};
    } catch { return invalid; }
  }
  async function readAndPublish(write:Write,signal?:AbortSignal):Promise<Outcome> {
    const r=await request("read",signal);
    if(!r.ok)return quarantine(write);
    try {
      const current=lease(), projection=project(r.data,current);
      if(projection===undefined||!publish(projection,current))return quarantine(write);
    }catch{return quarantine(write);}
    settle("ready");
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
    const r = await request("read",signal);
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    try {
      if (project(r.data,lease()) === undefined || !bindingMatches()) return quarantine("none");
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
    if (signal?.aborted) return rejected("cancelled");
    if (!hold()) return rejected("busy");
    begin();
    const r = await request(op,signal,{[writePayload[op]]:value});
    if (!r.ok) {
      if (lost(r)) return quarantine("unknown");
      settle("ready");
      return r.message?{kind:"rejected",code:r.code,message:r.message}:rejected(r.code);
    }
    if (r.revision === revision) {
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
    // No projection means we cannot publish or pretend Rust rolled back.
    return readAndPublish("committed",signal);
  }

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
    settle("ready");
    return {kind:"published",revision};
  }

  /** The IO owner captures/validates metadata and returns a deferred download.
   * The supplied port can send exactly one checkpoint at this owned revision. */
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
        const data = JSON.parse(r.output);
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
        return r.output;
      } catch (e) { uncertain = true; throw e; }
    };
    try {
      const prepared = await prepare(pinned,current,port);
      if (uncertain || !bindingMatches()) return quarantine("none");
      if (!acknowledged || !current()) { settle("ready"); return rejected("checkpointRejected"); }
      settle("ready");
      return {kind:"checkpoint",revision,prepared};
    } catch {
      if (uncertain || !bindingMatches()) return quarantine("none");
      settle("ready");
      return rejected("checkpointRejected");
    }
  }
  function executeOutput(r:Extract<Reply,{ok:true}>) {
    return (r.data as {result:{reply:{output?:{kind?:string;lease?:WirePreviewLeaseV2;
      change?:{upserted?:unknown;removed?:unknown}}}}}).result.reply.output;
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
    }
    settle("ready");
    return {kind:"unchanged",revision};
  }
  async function rejectPreview(code:string):Promise<Outcome> {
    const cleaned=await discardPreview();
    return cleaned.kind==="quarantined"?cleaned:rejected(code);
  }
  async function previewTarget(
    expected:ExactAuthoringLeaseV2,owner:string,bodyId:string,command:unknown,signal?:AbortSignal,
    curveSources?:readonly string[],m2?:NonNullable<ReturnType<typeof m2PreviewPlan>>,
  ):Promise<ExactPreviewOutcomeV2<T>> {
    const error=readyError(expected,true);
    if(error)return rejected(error);
    if(!owner.trim()||!bodyId.trim()||!command||typeof command!=="object"||Array.isArray(command))
      return rejected("invalidRequest");
    if(signal?.aborted)return rejected("cancelled");
    const previous=activePreview;
    if(previous&&(previous.lease.owner!==owner||previous.lease.bodyId!==bodyId))return rejected("previewOwned");
    if(!hold())return rejected("busy");
    begin();
    if(previous)previous.rendered=false;
    const r=await request("execute",undefined,{command:{type:"preview",owner,base_revision:revision,edit:command}});
    if(!r.ok)return lost(r)?quarantine("none"):rejectPreview(r.code);
    if(r.revision!==revision)return unexpectedAdvance(r.revision);
    const output=executeOutput(r),native=output?.lease;
    if(output?.kind!=="preview"||!native||typeof native.session!=="string"||!native.session||
      native.owner!==owner||native.base_revision!==revision||!Number.isSafeInteger(native.generation)||native.generation<1||
      (previous&&(previous.wire.session!==native.session||previous.wire.generation>=native.generation)))return quarantine("none");
    const wire=Object.freeze({session:native.session,owner,generation:native.generation,base_revision:revision});
    const pending=Object.freeze({...lease(),owner,bodyId,generation:wire.generation});
    activePreview={lease:pending,wire,rendered:false};
    const changed=output.change;
    const requested=m2?m2PreviewIds(m2,changed):undefined;
    if(m2?!requested:(!Array.isArray(changed?.upserted)||!changed.upserted.includes(bodyId)||
       new Set(changed.upserted).size!==changed.upserted.length||
       changed.upserted.some(id=>id!==bodyId&&!curveSources?.includes(id))||
       !Array.isArray(changed.removed)||changed.removed.length))return rejectPreview("invalidPreviewTarget");
    if(signal?.aborted||!bindingMatches())return rejectPreview(signal?.aborted?"cancelled":"staleRevision");
    const view=await request("read",undefined,requested&&requested.length>1?{entityIds:requested,previewLease:wire}:{entityId:requested?.[0]??bodyId,previewLease:wire});
    if(!view.ok)return lost(view)?quarantine("none"):rejectPreview(view.code);
    if(signal?.aborted||!bindingMatches())return rejectPreview(signal?.aborted?"cancelled":"staleRevision");
    const rows=(view.data as {result:{views?:unknown}}).result.views;
    if(m2?!m2PreviewRows(m2,requested!,rows):(!Array.isArray(rows)||rows.length!==1||rows[0]?.entityId!==bodyId||
       rows[0]?.display?.kind!==(curveSources?"curve":"body")||rows[0]?.display?.status!=="ready"))
      return rejectPreview("invalidPreviewDisplay");
    let projection:T|undefined;
    try{projection=project(view.data,lease());}
    catch{return rejectPreview("invalidPreviewDisplay");}
    if(projection===undefined)return rejectPreview("invalidPreviewDisplay");
    phase="ready"; // Keep the Store hold until a confirmed commit or cancellation.
    return {kind:"preview",revision,lease:pending,projection};
  }
  const previewEdit=(expected:ExactAuthoringLeaseV2,owner:string,bodyId:string,command:unknown,signal?:AbortSignal)=>
    previewTarget(expected,owner,bodyId,command,signal);
  /** A hover is only a targeted connector read; close the native lease before
   * exposing it, so save/undo do not depend on the lifetime of a pointermove. */
  async function peekCornerConnector(expected:ExactAuthoringLeaseV2,connector:string,command:ExactCornerCommandV2){
    const edit=command.edits[0];
    if(edit.connector!==connector||edit.incoming===connector||edit.outgoing===connector)
      return rejected("invalidPreviewTarget");
    const result=await previewTarget(expected,connector,connector,command,undefined,[edit.incoming,edit.outgoing]);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged" ? {kind:"projection",projection:result.projection} as const : retired;
  }
  async function peekOffsetCurve(expected:ExactAuthoringLeaseV2,command:import("./orderedExactEditV2").OffsetEdit){
    const id=command.edits[0].output_prefix+":1";
    const result=await previewTarget(expected,id,id,command,undefined,[]);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged"?{kind:"projection",projection:result.projection} as const:retired;
  }
  async function peekM2(expected:ExactAuthoringLeaseV2,command:M2Command,splitKinds?:readonly ("curve"|"body")[]){
    const plan=m2PreviewPlan(command,splitKinds);if(!plan)return rejected("invalidPreviewTarget");
    const result=await previewTarget(expected,plan.owner,plan.owner,command,undefined,undefined,plan);
    if(result.kind!=="preview")return result;
    const retired=await cancelPreview(expected,result.lease);
    return retired.kind==="unchanged"?{kind:"projection",projection:result.projection} as const:retired;
  }
  function markPreviewRendered(expected:ExactAuthoringLeaseV2,token:ExactPreviewLeaseV2):boolean {
    if(readyError(expected,true)||!activePreview||activePreview.lease!==token)return false;
    activePreview.rendered=true;
    return true;
  }
  async function cancelPreview(expected:ExactAuthoringLeaseV2,token:ExactPreviewLeaseV2):Promise<Outcome> {
    if(phase!=="ready")return rejected(phase==="pending"?"busy":phase);
    // Cleanup is safe even when the Store has already detached this incarnation.
    if(!matches(expected)||!activePreview||activePreview.lease!==token)return rejected("stalePreview");
    begin();
    return discardPreview();
  }
  async function commitPreview(expected:ExactAuthoringLeaseV2,token:ExactPreviewLeaseV2,signal?:AbortSignal):Promise<Outcome> {
    const error=readyError(expected,true);
    if(error)return rejected(error);
    const draft=activePreview;
    if(!draft||draft.lease!==token)return rejected("stalePreview");
    if(!draft.rendered)return rejected("previewNotRendered");
    begin();
    if(signal?.aborted)return rejectPreview("cancelled");
    const r=await request("execute",signal,{command:{type:"commit_preview",lease:draft.wire}});
    if(!r.ok)return lost(r)?quarantine("unknown"):rejectPreview(r.code);
    if(r.revision===revision)return quarantine("none");
    revision=r.revision;
    if(executeOutput(r)?.kind!=="edited")return quarantine("committed");
    activePreview=undefined;
    return readAndPublish("committed",signal);
  }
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
    settle("closed");
    return {kind:"closed",revision};
  }
  return {open,stageOpen,refresh,prepareSurfaceFeature,execute,extrudeProfile,loftSections,planarSrf,bakeBlueprint,copyBodiesTranslated,checkpoint,queryStep,queryMeasurement,previewEdit,peekCornerConnector,peekOffsetCurve,peekM2,markPreviewRendered,cancelPreview,commitPreview,close,canSave,canOpenAnother,state:()=>({phase,revision})};
}

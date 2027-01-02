import type {KernelSessionProjectSourceV2} from "./kernelSessionProjectHostV2";
import {slowExactCreationNotice} from "./slowExactCreationNotice";
import {installIfcProjectSources,projectIfcSources} from "../bim/projectSources";
import {viewportInteractionProfile} from "../rhino/interactionPreference";
import {registerNativeSubdQualityV2} from "./nativeSubdQualityV2";
import {registerNativeControlLatticeReadV2} from "./kernelControlLatticeV2";
import {registerNativeCurvatureReadV2} from "./kernelSurfaceCurvatureV2";
import {parseExactPushPullOptionsV2,type ExactPushPullOptionsV2} from "./exactPushPullOptionsV2";
import {authoredSurfaceGeometryV2} from "./authoredSurfaceGeometryV2";
import type {ExactLayerCreationV2} from "./exactLayerCreationV2";
import {exactAngleInputV2} from "./exactMeasurementV2";
import type {ExactCurvePickV2} from "../viewport/kernelReadDisplay";
import {isExactCurveEditV2} from "./exactCurveEditV2";
import {isExactCurveV2,exactCurveV2Prompt,prepareExactCurveV2,type ExactCurveNameV2} from "./exactCurveV2";
import {exactStepSchemaV2} from "./exactStepSchemaV2";
import {exactBodyDownloadGuardV2,exactCurveReadGuardV2} from "./exactSelectionReadGuardV2";
import {prepareExactBooleanV2} from "./exactBooleanV2";
import {isOrderedBooleanNameV2} from "./orderedBooleanV2";
import type { SketchPullV2Lease,SketchPullV2Receipt } from "../viewport/sketchPullInput";
import { exactPrimitiveV2Command,parseExactPrimitiveV2,type ExactPrimitiveFrameV2,type ExactPrimitiveIntentV2,type ExactPrimitiveNameV2 } from "./exactPrimitiveV2";
import { exactEditV2Command,type ExactEditIntentV2,type ExactEditTargetV2 } from "./exactEditV2";
import { exactTypedEditV2 } from "./exactTypedEditV2";
import {isExplicitExactLineV2,prepareExactLineV2} from "./exactLineV2";
import {prepareExactSplitV2} from "./exactSplitV2";
import type { bindKernelViewportV2 } from "./kernelViewportV2";
import {nativeSubobjectTargetV2,type bindExactSubobjectEditV2} from "./exactSubobjectEditV2";
import type { KernelDisplayPickV2 } from "./kernelReadProjectionV2";
import { explicitMoveTranslation } from "../rhino/namedTranslation";
import { exactDistanceInputV2 } from "../rhino/distanceExplicit";
import { decodeExactJsonLiteral } from "../core/exactProjectKeys";
import { decodeExactPlanarProfileV2,type ExactPlanarProfileV2 } from "./exactProfileV2";
import { explicitScaleRotate } from "../rhino/explicitScaleRotate";
import { formatMeasurement,type MeasurementUnit } from "../core/measurement";
import {reportExactBodyMetricV2} from "./exactBodyMetricReportV2";
import type { CPlaneState } from "../viewport/cplane";
import { createKernelSessionV2Client } from "../api/kernelSessionV2";
import {takeEarlyKernelWarmupV2} from "../api/earlyKernelWarmupV2";
import { createExactAuthoringV2, type ExactAuthoringLeaseV2, type ExactPreviewLeaseV2,type CommittedExactEditV2 } from "./exactAuthoringV2";
import {
  kernelReadProjectionSupportsDeltaV2, projectKernelReadDeltaV2, projectKernelReadReplyV2, type KernelReadProjectionV2,
} from "./kernelReadProjectionV2";
import type { ColdKernelOpenV2 } from "./kernelSessionProjectHostV2";
import type { Tomo3DProjectState } from "../core/projectIO";
import type { EngineeringStageSource } from "../engineering/stageBridge";

const CHORD_TOLERANCE = 0.001;
type KernelClient = ReturnType<typeof createKernelSessionV2Client>;
type Client = Pick<KernelClient,"send"|"dispose"> & Partial<Pick<KernelClient,"warmup"|"readCheckpoint"|"saveManaged"|"stageManaged">>;
type Binding = {
  current(): ExactAuthoringLeaseV2 | undefined | null;
  holdAuthoring(): boolean;
  releaseAuthoring(): void;
  accept(view: KernelReadProjectionV2, lease: ExactAuthoringLeaseV2): boolean;
  dispose(): void;
};
type RawBinding = Omit<Binding,"current"> & {current():boolean};
type Store = {
  readonly session: object;
  getKernelReadProjectionV2(): KernelReadProjectionV2 | undefined;
  bindKernelReadProjectionV2(id: string, adoption?: object): RawBinding | undefined;
  canRedoNativeHistoryV2?():boolean;
  expectNativeHistoryTravelV2?(direction:"undo"|"redo",lease:ExactAuthoringLeaseV2):(()=>void)|undefined;
};
type Owner = {
  documentId: string;
  session: object;
  controller: ReturnType<typeof createExactAuthoringV2<KernelReadProjectionV2>>;
  binding: Binding;
  client: Client;
  engineering?: EngineeringStageSource;
};

export function createExactAppSessionV2(
  store: Store, native: boolean,
  makeClient:()=>Client = () => (native?undefined:takeEarlyKernelWarmupV2())??createKernelSessionV2Client({native}),
  makeId:()=>string = () => crypto.randomUUID(),
  openingPreview?:import("./nativeDisplayOpenV2").NativeOpeningPreviewV2,
) {
  let owner: Owner | undefined;
  let lastEdit:{binding:Binding;revision:number;ids:readonly string[]}|undefined;
  const observers=new Set<(edit:CommittedExactEditV2<KernelReadProjectionV2>)=>void>();
  // An empty slot has an incarnation too: another open (including a failed
  // one) must permanently expire earlier blank-project plan receipts.
  let vacancy:object={};
  const blankEpoch=()=>!owner&&!store.getKernelReadProjectionV2()?vacancy:undefined;
  let warmClient: Client | undefined;
  let warmPromise: Promise<void> | undefined;
  const active = () => owner?.session === store.session ? owner : undefined;
  const current = () => active()?.binding.current() ?? undefined;
  const locked = () => {
    const scope = active();
    return !!scope && (!scope.controller.canSave() || (scope.binding.current()?.revision ?? 0) > 0);
  };
  function forgetWarm(client:Client) {
    if (warmClient === client) {warmClient=undefined; warmPromise=undefined;}
  }
  function retire(previous: Owner) {
    forgetWarm(previous.client);
    const {phase,revision}=previous.controller.state();
    previous.binding.dispose();
    if (phase !== "ready") {previous.client.dispose();return;}
    void previous.client.send(JSON.stringify({protocolVersion:2,op:"close",documentId:previous.documentId,
      expectedRevision:revision})).finally(previous.client.dispose);
  }
  function dropStale() {
    if (owner && owner.session !== store.session) {const stale=owner;owner=undefined;retire(stale);}
  }
  function bind(id:string, adoption?:object): Binding | undefined {
    const raw=store.bindKernelReadProjectionV2(id,adoption);
    return raw && {...raw,current:()=>{const view=store.getKernelReadProjectionV2();
      return raw.current()&&view?.documentId===id ? {documentId:id,revision:view.revision} : undefined;
    }};
  }
  function bindCurvature(view:KernelReadProjectionV2,client:Client) {
    const current=()=>active()?.client===client&&store.getKernelReadProjectionV2()===view;
    registerNativeCurvatureReadV2(view,(input,signal)=>client.send(input,signal),current,CHORD_TOLERANCE);
    registerNativeControlLatticeReadV2(view,(input,signal)=>client.send(input,signal),current);
    registerNativeSubdQualityV2(view,(input,signal)=>client.send(input,signal),current);
  }
  function prepare(id:string, client:Client, getBinding:()=>Binding|undefined) {
    let previousCommittedProjection:KernelReadProjectionV2|undefined;
    return createExactAuthoringV2({documentId:id,chordTolerance:CHORD_TOLERANCE,client,project:projectKernelReadReplyV2,
      onCommitted:edit=>{
        const binding=getBinding(), graph=edit.projection.documentGraph;
        if(binding && binding===active()?.binding){
          const {upserted,document_upserted}=edit.change;
          const ids=new Set<string>(Array.isArray(upserted)?upserted.filter((id):id is string=>typeof id==="string"):[]);
          if(graph?.status==="ready"&&Array.isArray(document_upserted)){
            const rows=new Set(document_upserted);
            for(const obj of graph.objects)if(obj.owner.kind==="model"&&rows.has(obj.id))ids.add(obj.entityId);
            for(const inst of graph.instances)if(inst.owner.kind==="model"&&rows.has(inst.id))ids.add(inst.id);
          }
          // Legacy native Block/Insert receipts can commit graph topology
          // without listing document row IDs. Identify only newly published
          // model root occurrences from the actual adjacent committed frames.
          // Never infer IDs from an opened archive or a detached preview.
          const prior=previousCommittedProjection;
          if(graph?.status==="ready"&&edit.declaredNewOccurrenceId&&edit.change.document_changed===true&&
            (!Array.isArray(document_upserted)||!document_upserted.length)&&
            prior?.documentId===edit.lease.documentId&&prior.revision+1===edit.lease.revision&&prior.documentGraph?.status==="ready"){
            const previousRoots=new Set(prior.documentGraph.instances.filter(i=>i.owner.kind==="model").map(i=>i.id));
            if(!previousRoots.has(edit.declaredNewOccurrenceId)&&graph.instances.some(inst=>inst.id===edit.declaredNewOccurrenceId&&inst.owner.kind==="model"))
              ids.add(edit.declaredNewOccurrenceId);
          }
          lastEdit={binding,revision:edit.lease.revision,ids:[...ids]};
        }
        for(const notify of observers)try{notify(edit);}catch{/* presentation only */}},
      deltaRead:{canUseBase:kernelReadProjectionSupportsDeltaV2,project:projectKernelReadDeltaV2},
      publish:(projection,lease)=>{
        bindCurvature(projection,client);
        const prior=store.getKernelReadProjectionV2();
        const accepted=getBinding()?.accept(projection,lease) ?? false;
        previousCommittedProjection=accepted&&prior?.documentId===projection.documentId&&prior.revision+1===projection.revision?prior:undefined;
        return accepted;
      },
      leaseOwner:{
        current:()=>getBinding()?.current(),
        holdAuthoring:()=>getBinding()?.holdAuthoring() ?? false,
        releaseAuthoring:()=>getBinding()?.releaseAuthoring(),
      }});
  }
  function warmup() {
    if (native || active()) return Promise.resolve();
    if (warmPromise) return warmPromise;
    const client=warmClient=makeClient();
    const pending=warmPromise=client.warmup?.() ?? Promise.resolve();
    // Speculative startup is fire-and-forget in the UI. A failed idle worker
    // must not poison the next open; a consumed one belongs to its document.
    void pending.catch(()=>{
      if (warmClient===client) {forgetWarm(client); client.dispose();}
    });
    return pending;
  }
  async function ensure(eligible:()=>boolean,fresh?:{epoch:object;claim(owner:Owner):boolean}) {
    dropStale();
    let previous=active();
    if (fresh&&blankEpoch()!==fresh.epoch)return;
    if (previous) return !fresh&&eligible() && previous.controller.canSave() ? previous : undefined;
    if (!eligible()) return;
    const session=store.session;
    // WASM initialization can fail without touching a document. Finish it
    // before reserving a binding or sending open so a failed warm worker can
    // be retried without weakening quarantine after any dispatched request.
    if(!native){
      try {await warmup();} catch {return undefined;}
      if(store.session!==session||!eligible())return;
      previous=active();
      if(fresh&&blankEpoch()!==fresh.epoch)return;
      if(previous)return !fresh&&previous.controller.canSave()?previous:undefined;
    }
    const documentId=makeId(),binding=bind(documentId);
    if(!binding)return;
    if(!binding.holdAuthoring()){binding.dispose();return;}
    const client=warmClient ?? makeClient();
    forgetWarm(client);
    const controller=prepare(documentId,client,()=>binding), next={documentId,session,client,binding,controller};
    // With the exclusive Store binding held, only the allocating intent may
    // claim its as-yet unpublished owner. Never adopt someone else's r0.
    if(fresh&&!fresh.claim(next)){binding.releaseAuthoring();binding.dispose();client.dispose();vacancy={};return;}
    vacancy={};owner=next;
    const opened=await controller.open();
    if(opened.kind!=="quarantined")binding.releaseAuthoring();
    if (opened.kind==="published" && active()===next && eligible()) return next;
    if (opened.kind==="rejected" && active()===next) {owner=undefined;retire(next);}
  }
  async function adopt(
    source:KernelSessionProjectSourceV2|{managedProject:string}|EngineeringStageSource, stillCurrent:()=>boolean, install:(candidate:ColdKernelOpenV2, lease:ExactAuthoringLeaseV2)=>boolean,
    approve?:()=>Promise<boolean>,
  ) {
    const engineering=typeof source!=="string"&&"kind" in source&&source.kind==="engineeringStage"?source:undefined;
    if(engineering&&!native)throw Error("Engineering requires native desktop.");
    const id=makeId(),client=engineering?createKernelSessionV2Client({native,invokeLibrary:engineering.invokeLibrary}):makeClient(),previous=active();
    let binding:Binding|undefined;
    const controller=prepare(id,client,()=>binding);
    const port=async (input:string) => {
      const result=await client.send(input);
      if (result.kind!=="reply") throw Error(result.code);
      return result;
    };
    const result=await controller.stageOpen(
      async ()=>{
        const {stageColdKernelV2,stageManagedKernelV2}=await import("./kernelSessionProjectHostV2");
        const options={documentId:id,chordTolerance:CHORD_TOLERANCE,current:stillCurrent,openingPreview:engineering?undefined:openingPreview};
        let candidate:ColdKernelOpenV2;
        if(typeof source==="string"||"kind" in source&&source.kind==="session")candidate=await stageColdKernelV2(source,port,options);
        else{
          if(!native||!client.stageManaged)throw Error("Requires the desktop native kernel.");
          candidate=await stageManagedKernelV2(source.managedProject,port,options,client.stageManaged);
        }
        // Keep the staged incarnation detached while a real save or discard
        // decision is pending. If it expires or is declined, retire only it.
        if(approve){
          try{if(!candidate.current()||!await approve()||!candidate.current())throw Error("Open cancelled or superseded.");}
          catch(e){await candidate.retire().catch(()=>{});throw e;}
        }
        return candidate;
      },
      (candidate,lease)=>{
        if(!stillCurrent())return false;
        bindCurvature(candidate.projection,client);
        if(!install(candidate,lease))return false;
        binding=bind(id,candidate.token);
        if(!binding)throw Error("Could not adopt installed exact document");
        vacancy={};owner={documentId:id,session:store.session,client,binding,controller,engineering};
        if(candidate.ifcSources)installIfcProjectSources(owner,candidate.ifcSources);
        if(previous)retire(previous);
        return true;
      },
    );
    if(result.kind!=="published")client.dispose();
    return result.kind==="published";
  }
  async function saveManaged(readMetadata:()=>Tomo3DProjectState) {
    const owner=active(),lease=current();
    if(!native||!owner||!lease||!owner.client.saveManaged||!owner.controller.canSave())
      throw Error("SaveToLibrary requires a ready desktop exact document.");
    const {captureMetadata,nativeLayerMetadataV2}=await import("./kernelSessionProjectHostV2");
    if(active()!==owner||current()?.revision!==lease.revision||!owner.controller.canSave())
      throw Error("The source document changed before SaveToLibrary.");
    const metadataJson=JSON.stringify({...captureMetadata(nativeLayerMetadataV2(readMetadata(),store.getKernelReadProjectionV2(),lease)),savedAt:new Date().toISOString()});
    const sources=projectIfcSources(owner);
    return owner.controller.librarySave(lease,()=>owner.client.saveManaged!(lease.documentId,lease.revision,metadataJson,
      sources.length?JSON.stringify(sources.map(row=>row.attachment)):undefined));
  }
  async function checkpoint(readMetadata:()=>Tomo3DProjectState) {
    const owner=active(),lease=current();
    if(!owner||!lease)throw Error("Exact project is unavailable or pending.");
    const view=store.getKernelReadProjectionV2();
    const result=await owner.controller.checkpoint(lease,async(pinned,stillCurrent,port)=>{
      const {prepareKernelSessionDownloadV2,nativeLayerMetadataV2}=await import("./kernelSessionProjectHostV2");
      return prepareKernelSessionDownloadV2(port,pinned,()=>nativeLayerMetadataV2(readMetadata(),store.getKernelReadProjectionV2(),pinned),
        ()=>stillCurrent()&&active()===owner&&store.getKernelReadProjectionV2()===view,()=>store.getKernelReadProjectionV2(),()=>projectIfcSources(owner));
    });
    if(result.kind!=="checkpoint"||!result.prepared.current())throw Error(result.kind==="rejected"&&result.message?result.message:"The exact document changed. Try Save again.");
    return result.prepared.text;
  }
  /** Background saves use the existing validated archive format, without
   * reserving the live controller or turning failed reads into edit faults. */
  async function autosaveCheckpoint(readMetadata:()=>Tomo3DProjectState,sameDraft:()=>boolean,signal:AbortSignal) {
    const saved=active(),lease=current(),read=saved?.client.readCheckpoint;
    if(!saved||!lease||!read)return;
    const stillCurrent=()=>!signal.aborted&&sameDraft()&&active()===saved&&current()?.revision===lease.revision;
    const defer=()=>{
      const {phase}=saved.controller.state();
      return phase==="ready"||phase==="pending" ? false : undefined;
    };
    if(!stillCurrent())return;
    if(!saved.controller.canSave())return defer();
    const {prepareKernelSessionDownloadV2,nativeLayerMetadataV2}=await import("./kernelSessionProjectHostV2");
    if(!stillCurrent())return;
    if(!saved.controller.canSave())return defer();
    const result=await prepareKernelSessionDownloadV2(async input=>{
      if(!stillCurrent())throw Error("Local exact snapshot expired.");
      const reply=await read(input,signal);
      if(reply.kind!=="reply")throw Error(reply.code);
      return reply;
    },lease,()=>nativeLayerMetadataV2(readMetadata(),store.getKernelReadProjectionV2(),lease),stillCurrent,()=>store.getKernelReadProjectionV2(),()=>projectIfcSources(saved));
    if(!result.current())return;
    return saved.controller.canSave() ? result.text : defer();
  }
  type HistoryFlight={owner:Owner;pending:(()=>void)[]};
  let historyFlight:HistoryFlight|undefined;
  const activeHistory=()=>historyFlight;
  function deferHistory(resume:()=>void){
    const flight=historyFlight;
    if(!flight||flight.owner!==active())return false;
    flight.pending.push(resume);return true;
  }
  function cancelDeferredHistory(){if(historyFlight)historyFlight.pending.length=0;}
  function history(type:"undo"|"redo"){
    if(!locked())return false;
    const owner=active(),lease=current();
    if(type==="redo"&&store.canRedoNativeHistoryV2?.()===false)return true;
    if(owner&&lease&&historyFlight?.owner!==owner){
      const flight:HistoryFlight=historyFlight={owner,pending:[]};
      const clear=store.expectNativeHistoryTravelV2?.(type,lease);
      void owner.controller.execute(lease,{type}).then(result=>{
        clear?.();
        if(historyFlight!==flight)return;
        historyFlight=undefined;
        const revision=result.kind==="published"||result.kind==="unchanged"?result.revision:
          result.kind==="rejected"&&result.code===(type==="undo"?"noUndo":"noRedo")?lease.revision:undefined;
        // Resume the host gesture, not a native retry: a host annotation or
        // Blueprint frame can become the next history owner at this cursor.
        while(revision!==undefined&&flight.pending.length&&active()===owner&&current()?.revision===revision&&owner.controller.canSave()){
          flight.pending.shift()?.();
          const next=activeHistory();
          if(next?.owner===owner){next.pending.unshift(...flight.pending);break;}
        }
      },()=>{clear?.();if(historyFlight===flight)historyFlight=undefined;});
    }
    return true;
  }
  // A cold read alone is not a creation/edit receipt. Even the same public
  // document ID can belong to a new controller following a cold reopen.
  const lastPublishedIds=():readonly string[]=>lastEdit&&active()?.binding===lastEdit.binding&&
    current()?.revision===lastEdit.revision?lastEdit.ids:[];
  return {readProjection:()=>store.getKernelReadProjectionV2(),lastPublishedIds,subscribeCommitted:(notify:(edit:CommittedExactEditV2<KernelReadProjectionV2>)=>void)=>{observers.add(notify);return ()=>{observers.delete(notify);};},active,current,blankEpoch,locked,warmup,ensure,adopt,saveManaged,dropStale,checkpoint,autosaveCheckpoint,history,deferHistory,cancelDeferredHistory};
}

export function exactSaveBlockedByOwnerV2(session: Pick<ReturnType<typeof createExactAppSessionV2>, "locked"|"active">, legacyLocked:boolean, legacyReady:boolean, interactive:boolean): boolean {
  // A ready revision-zero owner retains native save authority even without history.
  const owner=session.active();
  if (owner) return interactive || !owner.controller.canSave();
  return legacyLocked && (interactive || !legacyReady);
}

export type PinnedPrimitiveOwnerV2=Readonly<{owner:Owner;lease:ExactAuthoringLeaseV2}>;
type PrimitivePick = {intent:ExactPrimitiveIntentV2;frame:ExactPrimitiveFrameV2};
export async function runExactAppPrimitiveV2(ports: {
  name:ExactPrimitiveNameV2; raw:string; units:MeasurementUnit; plane:CPlaneState; argsOnly:boolean;
  creation?:import("./exactLayerCreationV2").ExactLayerCreationV2;
  pickAllowed:boolean; canStart():boolean; valid():boolean; eligible():boolean;
  operation:ReturnType<typeof createExactAppSessionV2>; pinned?:PinnedPrimitiveOwnerV2; id():string;
  arm(submit:(pick:PrimitivePick)=>Promise<void>,valid:()=>boolean):void; report(result:string):void; progress?():void;
}) {
  const {name,raw,units,plane,operation}=ports, input=parseExactPrimitiveV2(name,raw,units);
  const refuse=()=>ports.report("invalid exact placement or unavailable isolated project");
  if(!ports.canStart()||!ports.valid()||input.kind==="unsupported"||(input.kind==="pick"&&(ports.argsOnly||!ports.pickAllowed)))return refuse();
  type Ready = {owner:Owner;lease:ExactAuthoringLeaseV2};
  const current=(r:Ready)=>r.owner===operation.active()&&operation.current()?.revision===r.lease.revision&&r.owner.controller.canSave()&&ports.valid();
  const prepare=async ():Promise<Ready|undefined>=>{
    if(ports.pinned)return current(ports.pinned)?ports.pinned:undefined;
    const owner=await operation.ensure(()=>ports.eligible()&&ports.valid()),lease=operation.current();
    if(owner&&lease&&current({owner,lease})) return {owner,lease};
  };
  const submit=async (ready:Ready|undefined,{intent,frame}:PrimitivePick)=>{
    if(!ready||!current(ready))return refuse();
    const command=exactPrimitiveV2Command(intent,ports.id(),frame);
    if(!command)return refuse();
    const wrapped=ports.creation?.wrap(command,ready.lease);
    if(wrapped?.kind==="rejected")return ports.report(wrapped.reason);
    const result=await ready.owner.controller.execute(ready.lease,wrapped?.command??command);
    ports.report(result.kind);
    return result.kind;
  };
  if(input.kind==="pick"){
    if(!ports.eligible())return refuse();
    const original=operation.active(),lease=operation.current();
    if(original&&(!lease||!original.controller.canSave()))return refuse();
    const pinned=original&&lease?{owner:original,lease}:undefined;
    let settled=false,ready:Ready|undefined;
    const valid=()=>ports.valid()&&(!pinned||current(pinned))&&(!settled||(ready?current(ready):!pinned&&!operation.active()));
    // Arm before constructing/opening a worker. Until the final point only
    // the viewport and document guards are needed, not a Rust lease.
    const opening=Promise.resolve().then(()=>valid()?prepare():undefined)
      .then(r=>{ready=r; settled=true;},()=>{settled=true;});
    ports.arm(async pick=>{
      const clearNotice=ports.progress&&slowExactCreationNotice(valid,ports.progress);
      try{
        await opening;
        if(!ready&&!pinned&&!operation.active()&&ports.valid()&&ports.eligible())ready=await prepare();
        if(!ready||!current(ready))return refuse();
        await submit(ready,pick);
      }finally{clearNotice?.();}
    },valid);
    return;
  }
  const clearNotice=ports.progress&&slowExactCreationNotice(ports.valid,ports.progress);
  try{return await submit(await prepare(),{intent:input.intent,frame:exactFrameFromCPlaneV2(plane)});}
  finally{clearNotice?.();}
}

export function exactFrameFromCPlaneV2(plane:CPlaneState):ExactPrimitiveFrameV2 {
  const vec=([x,y,z]:readonly[number,number,number])=>({x,y,z}),[a,b]=[plane.xAxis,plane.yAxis];
  return {origin:vec(plane.origin),x_axis:vec(a),y_axis:vec(b),
    normal:{x:a[1]*b[2]-a[2]*b[1],y:a[2]*b[0]-a[0]*b[2],z:a[0]*b[1]-a[1]*b[0]}};
}
export async function executeExactAppCurveV2(operation:ReturnType<typeof createExactAppSessionV2>,name:ExactCurveNameV2,
  raw:string,units:MeasurementUnit,plane:CPlaneState,id:string,eligible:()=>boolean,current:()=>boolean,report:Report,creation?:ExactLayerCreationV2){
  const command=prepareExactCurveV2(name,raw,units,id,exactFrameFromCPlaneV2(plane));
  if(!command){report("info","Exact "+name+": "+exactCurveV2Prompt(name)+". No geometry changed.");return;}
  if(!current()){report("info","Exact "+name+": a current supported writable layer is required. No geometry changed.");return;}
  const owner=operation.active()??await operation.ensure(eligible),lease=operation.current();
  if(!owner||!lease||owner!==operation.active()||!current()){
    report("error","Exact "+name+": the current document cannot accept a curve. No geometry changed.");return;
  }
  const wrapped=creation?.wrap(command,lease);
  if(wrapped?.kind==="rejected"){report("info",name+": "+wrapped.reason);return;}
  reportExactEditResultV2(name,await owner.controller.execute(lease,wrapped?.command??command),report);
}

export type ExactV2PickSelection = Readonly<{pick:KernelDisplayPickV2;intent:"body"|"subObject";previous?:KernelDisplayPickV2}>;
export function resolveExactAppTargetV2(view:ReturnType<typeof bindKernelViewportV2>|undefined, selection:ExactV2PickSelection|undefined) {
  if(!selection)return;
  const targetSelection=selection.intent==="body"?view?.bodyEditSelection(selection.pick):view?.faceEditSelection([selection.pick]);
  const authority=view?.editAuthority(),target=targetSelection?.targets[0];
  if(!authority||!targetSelection||!target)return;
  return {authority,target,targetSelection};
}
const typedTransforms=new Set(["Rotate","Rotate3D","Scale1D","Scale2D","Scale","ScaleNU","Scale3D","Mirror","Copy"]);
export const isExactAppTypedTransformV2=(name:string)=>typedTransforms.has(name);
export const isExactToolbarArgumentCommandV2=(name:string)=>typedTransforms.has(name)||
  (isExactCurveV2(name)||(isExactCurveEditV2(name)&&name!=="JoinCurves")||["Line","PushPull","OffsetFace","MoveEdge","CutOpening"].includes(name));

export function prepareExactAppEditV2(
  name:string,raw:string,units:MeasurementUnit,view:ReturnType<typeof bindKernelViewportV2>|undefined,
  selection:ExactV2PickSelection|undefined, newBodyId?:string,
) {
  const picked=resolveExactAppTargetV2(view,selection);
  if(!picked)return;
  if(isExactAppTypedTransformV2(name)){
    const bodyId=picked.target.bodyId,cache=view?.view.caches.find(c=>c.bodyId===bodyId);
    const frame=cache ? {documentId:picked.authority.documentId,revision:picked.authority.revision,bodyId,placement:cache.placement} : undefined;
    const typed=exactTypedEditV2(name,raw,units,picked.targetSelection,picked.authority,{frame,newBodyId});
    // Preserve the existing exact Rotate shorthand. It also goes to Rust and
    // cannot supply any extra keywords or override a valid typed intent.
    if(name!=="Rotate"||typed.kind==="ready")return typed.kind==="unhandled"?undefined:typed;
    const shorthand=explicitScaleRotate("Rotate",raw);
    if(!shorthand?.rotateDeg)return typed.kind==="unhandled"?undefined:typed;
  }
  let intent:ExactEditIntentV2|undefined;
  const vec=([x,y,z]:readonly[number,number,number])=>({x,y,z});
  if(name==="Move"){
    const delta=explicitMoveTranslation(raw);
    if(delta)intent={kind:"move",worldDisplacement:vec(delta)};
  } else if(name==="Rotate"){
    const args=explicitScaleRotate("Rotate",raw);
    if(args?.rotateDeg){
      const [x,y,z]=args.rotateDeg;
      intent={kind:"rotate",worldPivot:vec(args.pivot),
        worldAxis:args.value===0?{x:0,y:0,z:1}:{x:x/args.value,y:y/args.value,z:z/args.value},radians:args.value*Math.PI/180};
    }
  } else if(name==="PushPull"){
    const options=parseExactPushPullOptionsV2(raw,units);
    if(options?.distance!==undefined){
      const ready=exactEditV2Command({kind:"pushPull",signedDistance:options.distance},picked.targetSelection,picked.authority);
      if(options.mode&&ready.kind==="ready"&&ready.command.type==="push_pull")
        return {...ready,command:{...ready.command,type:"push_pull_with_mode" as const,mode:options.mode}};
      return ready;
    }
  }
  if(intent)return exactEditV2Command(intent,picked.targetSelection,picked.authority);
}

export function downloadExactAppStepV2(text:string,name:string) {
  const url=URL.createObjectURL(new Blob([text],{type:"application/step"}));
  try {const anchor=document.createElement("a");anchor.href=url;anchor.download=name+".step";anchor.click();}
  finally {setTimeout(()=>URL.revokeObjectURL(url),0);}
}

type ExactAppSession = ReturnType<typeof createExactAppSessionV2>;
type Report = (level:"result"|"info"|"error",message:string)=>void;
function reportExactEditResultV2(name:string,result:{kind:string;code?:string},report:Report){
  if(result.kind==="published")report("result","Exact "+name+": published.");
  else if(result.kind==="rejected")report("error","Exact "+name+": Rust refused the command ("+result.code+"). No geometry changed.");
  else if(result.kind==="quarantined"||result.kind==="unconfirmed")report("error","Exact "+name+": could not verify the commit. No mesh fallback was used.");
  else report("info","Exact "+name+": no edit published.");
}
type ViewBinding = ReturnType<typeof bindKernelViewportV2> & Partial<ReturnType<typeof bindExactSubobjectEditV2>>;
export async function executeExactAppCommandV2(
  operation:ExactAppSession,eligible:()=>boolean,name:string,raw:string,units:MeasurementUnit,view:ViewBinding|undefined,
  selection:ExactV2PickSelection|undefined,projectName:string,report:Report,authorized?:()=>boolean,newBodyId?:()=>string,readSelection?:()=>ExactV2PickSelection|undefined,
  readCurveSelection?:()=>ExactCurvePickV2|undefined,creation?:ExactLayerCreationV2,
) {
  const locked=operation.locked(),bodyMeasure=name==="Area"||name==="Volume"||name==="MassProperties",distanceMeasure=name==="Distance",angleMeasure=name==="Angle",lengthMeasure=name==="Length";
  const cap=name==="Cap",planar=name==="PlanarSrf",analytic=(name==="ExtrudeCrv"||name==="Loft"||planar)&&/^\s*\{/.test(raw);
  // The interactive ordered driver owns native Boolean replacement authority.
  // A direct/lower-level call must never execute a binary edit or return to legacy.
  if(isOrderedBooleanNameV2(name)&&(locked||operation.active())){
    report("info",name+": select exact solids in the viewport and confirm the native preview. No geometry changed.");
    return true;
  }
  if(locked&&(name==="CutOpening"||
      (name==="Split"&&!raw.trim()&&selection?.intent==="body"&&selection.previous))){
    const owner=operation.active(), lease=operation.current(), authority=view?.editAuthority();
    const targets=selection?.previous&&view?[selection.previous,selection.pick].flatMap<ExactEditTargetV2>(p=>
      (selection.intent==="body"?view.bodyEditSelection(p):view.faceEditSelection([p]))?.targets??[]):[];
    const ordered=authority&&targets.length===2?{...authority,targets}:undefined;
    const prepared=prepareExactBooleanV2(name,raw,ordered,authority,newBodyId??(()=>crypto.randomUUID()));
    if(prepared.kind!=="ready"||!owner||!lease||prepared.documentId!==lease.documentId||
      prepared.expectedRevision!==lease.revision||authorized?.()===false||(readSelection&&readSelection()!==selection)){
      report("info",name==="CutOpening"?
        "Exact CutOpening: Ctrl+Shift pick outer then inner face; enter Angle=min,max Sweep=min,max (radians / normalized height).":
        "Exact "+name+": click the first solid, then Shift-click the second. No geometry changed.");
      return true;
    }
    reportExactEditResultV2(name,await owner.controller.execute(lease,prepared.command),report);
    return true;
  }
  const line=name==="Line"&&(locked||isExplicitExactLineV2(name,raw)),split=locked&&name==="Split";
  if(!(locked&&(cap||bodyMeasure||distanceMeasure||angleMeasure||lengthMeasure||planar||["Move","PushPull","ExportSTEP","Loft","OffsetFace","MoveEdge"].includes(name)||isExactAppTypedTransformV2(name)))&&!analytic&&!line&&!split)return false;
  if(line){
    if(authorized?.()===false)return true;
    const command=prepareExactLineV2(raw,units,newBodyId?.()??crypto.randomUUID());
    if(!command){report("info","Exact Line: enter From=x,y,z To=x,y,z in world coordinates. No geometry changed.");return true;}
    const owner=operation.active()??await operation.ensure(eligible),lease=operation.current();
    if(!owner||!lease||owner!==operation.active()||authorized?.()===false){
      report("error","Exact Line: the document cannot accept an exact curve. No geometry changed.");return true;
    }
    const wrapped=creation?.wrap(command,lease);
    if(wrapped?.kind==="rejected"){report("info","Line: "+wrapped.reason);return true;}
    const result=await owner.controller.execute(lease,wrapped?.command??command);
    reportExactEditResultV2("Line",result,report);
    return true;
  }
  if(name==="Loft"&&!analytic){report("error","Exact Loft: enter Loft {bodyId, sections} with explicit analytic sections in metres.");return true;}
  let sheet:ExactPlanarProfileV2|undefined;
  if(planar){
    if(!analytic){report("error","Exact PlanarSrf: enter an explicit analytic profile {bodyId, frame, outer, holes} in metres and signed radians. Exact curve picking is not available.");return true;}
    if(authorized?.()===false)return true;
    const literal=decodeExactJsonLiteral(raw);
    if(literal.kind==="rejected"){report("error","Exact PlanarSrf: invalid analytic JSON ("+literal.code+").");return true;}
    const decoded=decodeExactPlanarProfileV2(literal.value);
    if(decoded.kind==="rejected"){report("error","Exact PlanarSrf: invalid analytic profile ("+decoded.code+").");return true;}
    sheet=decoded.profile;
  }
  const owner=operation.active()??(analytic?await operation.ensure(eligible):undefined),lease=operation.current();
  if(!owner||!lease||authorized?.()===false||(sheet&&owner!==operation.active())){report("error",name+": exact document unavailable.");return true;}
  if(split){
    const target=resolveExactAppTargetV2(view,selection);
    const cache=view?.view.caches.find(c=>c.bodyId===target?.target.bodyId);
    const frame=target&&cache?{...target.authority,bodyId:cache.bodyId,placement:cache.placement}:undefined;
    const prepared=target&&prepareExactSplitV2(raw,units,target.targetSelection,target.authority,frame,
      newBodyId??(()=>crypto.randomUUID()));
    if(prepared?.kind!=="ready"||prepared.documentId!==lease.documentId||prepared.expectedRevision!==lease.revision||
       (readSelection&&readSelection()!==selection)){
      report("info","Exact Split: select one whole exact body, then enter Point=x,y,z Normal=x,y,z. No geometry changed.");
      return true;
    }
    const result=await owner.controller.execute(lease,prepared.command);
    reportExactEditResultV2("Split",result,report);
    return true;
  }
  if(cap){
    const rejectSelection=()=>report("error","Exact Cap: select one current exact edge and run Cap without arguments. No geometry changed.");
    if(raw.trim()||!selection||selection.intent!=="subObject"||selection.pick.kind!=="edge"||
        (readSelection&&readSelection()!==selection)){
      rejectSelection();return true;
    }
    const prepared=view?.prepare?.("Cap",raw,units,{intent:selection.intent,picks:[selection.pick]},
      ()=>`cap-face:${crypto.randomUUID()}`);
    if(prepared?.kind!=="ready"||prepared.command.type!=="cap"||
        prepared.documentId!==lease.documentId||prepared.expectedRevision!==lease.revision||
        operation.active()!==owner||(readSelection&&readSelection()!==selection)){
      rejectSelection();return true;
    }
    const result=await owner.controller.execute(lease,prepared.command);
    if(result.kind==="published")report("result","Exact Cap: published.");
    else if(result.kind==="rejected")report("error","Exact Cap: Rust refused the selected edge ("+result.code+"). No geometry changed.");
    else if(result.kind==="quarantined")report("error","Exact Cap: Rust document state is unavailable. No mesh fallback was used.");
    else report("info","Exact Cap: no edit was published.");
    return true;
  }
  if(sheet){
    const wrapped=creation?.authored?creation.wrap(authoredSurfaceGeometryV2({type:"planar_srf_profile",profile:sheet}),lease):undefined;
    if(wrapped?.kind==="rejected"){report("info",name+": "+wrapped.reason);return true;}
    const result=wrapped?await owner.controller.execute(lease,wrapped.command):await owner.controller.planarSrf(lease,sheet);
    report(result.kind==="published"?"result":"error","Exact PlanarSrf: "+result.kind+(result.kind==="rejected"?" ("+result.code+")":"")+".");
    return true;
  }
  if(distanceMeasure){
    const query=exactDistanceInputV2(raw);
    if(!query){
      report("error","Exact Distance: enter From=x,y,z To=x,y,z in world coordinates (bare values are metres). Exact point picking is not available.");
      return true;
    }
    const result=await owner.controller.queryMeasurement(lease,query);
    const current=operation.current();
    if(authorized?.()===false||owner!==operation.active()||current?.documentId!==lease.documentId||
       current.revision!==lease.revision){
      report("info","Distance: document changed; measure again.");return true;
    }
    if(result.kind!=="measurement"||result.measurement.kind!=="distance"){
      report("error","Distance: Rust could not measure the supplied points.");return true;
    }
    report("result","Exact Distance: "+formatMeasurement(result.measurement.metres,1,units)+".");
    return true;
  }
  if(angleMeasure||lengthMeasure){
    const pick=lengthMeasure?readCurveSelection?.():undefined;
    const curveCurrent=exactCurveReadGuardV2({operation,owner,lease,view,authorized},pick,readCurveSelection);
    const query=angleMeasure?exactAngleInputV2(raw,units):
      !raw.trim()&&pick&&curveCurrent()?{kind:"length" as const,entityId:pick.entityId}:undefined;
    if(!query){
      report("info",angleMeasure?"Exact Angle: enter From1=x,y,z To1=x,y,z From2=x,y,z To2=x,y,z (world points in document units; each leg must have different endpoints).":
        "Exact Length: select one current standalone exact curve.");
      return true;
    }
    const result=await owner.controller.queryMeasurement(lease,query),current=operation.current();
    if(authorized?.()===false||owner!==operation.active()||current?.documentId!==lease.documentId||current.revision!==lease.revision||
        (lengthMeasure&&!curveCurrent())){
      report("info",name+": selection or document changed; measure again.");return true;
    }
    if(result.kind==="measurement"&&result.measurement.kind==="angle"&&angleMeasure){
      report("result","Exact Angle: "+result.measurement.degrees.toPrecision(12)+"°.");return true;
    }
    if(result.kind==="measurement"&&result.measurement.kind==="length"&&lengthMeasure){
      report("result","Exact Length: "+formatMeasurement(result.measurement.metres,1,units)+".");return true;
    }
    report("error",name+": Rust could not certify this measurement. No display approximation was used.");
    return true;
  }
  if(bodyMeasure){
    await reportExactBodyMetricV2({name,raw,units,operation,view,selection,report,authorized,readSelection});
    return true;
  }
  if(name==="ExportSTEP"){
    const schema=exactStepSchemaV2(raw);
    if(!schema){report("error","ExportSTEP: choose Schema=AP214 or Schema=AP242.");return true;}
    const current=exactBodyDownloadGuardV2({operation,owner,lease,view,authorized},selection,readSelection);
    if(!selection||!current()){
      report("error","ExportSTEP: select one current supported exact body. No file was downloaded.");return true;
    }
    const result=await owner.controller.queryStep(lease,selection.pick.bodyId,schema);
    if(!current()){
      report("info","ExportSTEP: selection or document changed; no file was downloaded.");return true;
    }
    if(result.kind==="step"&&result.revision===lease.revision)downloadExactAppStepV2(result.text,projectName);
    else report("error","ExportSTEP: Rust could not export the selected body. No file was downloaded.");
    return true;
  }
  if(analytic){
    try{
      const request:unknown=JSON.parse(raw);
      const wrapped=creation?.authored?creation.wrap(authoredSurfaceGeometryV2(name==="Loft"?{type:"loft_sections_payload",loft:request}:{type:"extrude_profile",profile:request}),lease):undefined;
      if(wrapped?.kind==="rejected"){report("info",name+": "+wrapped.reason);return true;}
      const result=wrapped?await owner.controller.execute(lease,wrapped.command):name==="Loft"
        ? await owner.controller.loftSections(lease,request) : await owner.controller.extrudeProfile(lease,request);
      report(result.kind==="published"?"result":"error","Exact "+name+": "+result.kind+".");
    }catch{report("error",name+": invalid analytic JSON.");}
    return true;
  }
  const edgeOrFace=name==="MoveEdge"||name==="OffsetFace";
  const edit=edgeOrFace ? selection&&view?.prepare?.(name,raw,units,{intent:selection.intent,picks:[selection.pick]})
    : prepareExactAppEditV2(name,raw,units,view,selection,name==="Copy"?newBodyId?.():undefined);
  if(edit?.kind!=="ready"||edit.documentId!==lease.documentId||edit.expectedRevision!==lease.revision){
    const reason=edit?.kind==="rejected"?edit.reason:undefined;
    const hint=reason==="translatedCopyUnsupported"?"only Delta=0,0,0 is supported by exact Copy"
      :reason==="unsupportedWorldTransform"?"this world-axis transform cannot be represented on the current exact body"
      :name==="MoveEdge"?"select one exact edge and enter Delta=x,y,z"
      :name==="OffsetFace"?"select one exact face and enter Distance="
      :"select the required exact target and enter valid explicit arguments";
    report("error",name+": "+hint+". No geometry changed.");return true;
  }
  const result=await owner.controller.execute(lease,edit.command);
  report(result.kind==="published"?"result":"info","Exact "+name+": "+result.kind+".");
  return true;
}
export async function importExactAppStepV2(operation:ExactAppSession,eligible:()=>boolean,file:File,report:Report) {
  if(file.size>32*1024*1024){report("error","STEP: file exceeds 32 MiB.");return;}
  const owner=await operation.ensure(eligible),lease=operation.current();
  if(!owner||!lease){report("error","STEP: import into a writable exact project.");return;}
  try{
    const text=await file.text();
    if(operation.active()!==owner||operation.current()?.revision!==lease.revision)return;
    const result=await owner.controller.execute(lease,{type:"import_step",text});
    report(result.kind==="published"?"result":"error","Exact STEP import: "+result.kind+".");
  }catch{report("error","STEP: couldn't read the file.");}
}
export function confirmExactSkpConversionV2(count:number,canFallback:boolean,zh:boolean) {
  return window.confirm(zh
    ? `转换为 ${count} 个精确实体？此方式不保留可复用组件、分组或材质。`+
      (canFallback?"选择「取消」可改用常规 SKP 网格导入。":"选择「取消」不会导入。")
    : `Convert to ${count} exact solids? Reusable components, groups, and materials are not carried into this exact project. `+
      (canFallback?"Cancel uses the regular SKP mesh importer.":"Cancel leaves the project unchanged."));
}

export async function importExactAppSkpV2(operation:ExactAppSession,file:File,id:string,signal:AbortSignal,report:Report,
  eligible:()=>boolean,current:()=>boolean,chooseExact:(count:number,canFallback:boolean)=>boolean) {
  const before=operation.active(),expected=operation.current();
  if(!before&&!eligible())return false;
  const locked=operation.locked();
  if(file.size<1||file.size>32*1024*1024){
    if(!locked)return false;
    report("error","Exact SKP: file must be 1 byte to 32 MiB.");return true;
  }
  const live=()=>!signal.aborted&&current()&&operation.active()===before&&operation.current()?.revision===expected?.revision;
  let command:unknown;
  try{
    const {prepareNativeSkpV2}=await import("../api/nativeSkpV2");
    const bytes=Array.from(new Uint8Array(await file.arrayBuffer()));
    if(!live())return true;
    command=await prepareNativeSkpV2(bytes,id);
  }catch(e){
    if(!live())return true;
    // The mesh format remains available in an ordinary document but cannot
    // silently acquire ownership of an existing or opening Rust document.
    if(!locked&&(e instanceof Error?e.message:String(e)).startsWith("Exact SKP import refused:"))return false;
    report("error","Exact SKP: "+String(e));return true;
  }
  if(!live())return true;
  const batch=command as {type?:unknown;archives?:unknown}|undefined;
  if(batch?.type!=="import_brep_batch"||!Array.isArray(batch.archives)||!batch.archives.length||
      batch.archives.length>4096||batch.archives.some(x=>typeof x!=="string"||!x)){
    report("error","Exact SKP: invalid certified import batch.");return true;
  }
  const approved=chooseExact(batch.archives.length,!locked);
  if(!live())return true;
  if(!approved)return locked;
  const owner=before??await operation.ensure(()=>!signal.aborted&&current()&&eligible()),lease=operation.current();
  if(!owner||!lease||signal.aborted||!current()||owner!==operation.active()||expected&&lease.revision!==expected.revision)return true;
  const result=await owner.controller.execute(lease,{type:"import_brep_batch",archives:batch.archives},signal);
  report(result.kind==="published"?"result":"error","Exact SKP "+batch.archives.length+" bodies: "+result.kind+".");
  return true;
}

/** The viewport owns canvas/pointer validity. This host serializes Rust lease
 * ownership and permits confirmation only of the exact receipt it painted. */
export function armExactSketchPullV2(
  operation:ExactAppSession,view:ViewBinding|undefined,pick:KernelDisplayPickV2,viewCurrent:()=>boolean,
  gesture:string,report:Report,
  grip?:{mode:"offset"|"pull"|"edge"|"sub_move";axis:readonly [number,number,number]},
  options?:ExactPushPullOptionsV2,onConfirm?:()=>void|(()=>void),
):SketchPullV2Lease|undefined {
  const owner=operation.active(),expected=operation.current();
  const edge=grip?.mode==="edge";
  const validPick=()=>grip?.mode==="sub_move"
    ? (pick.kind==="edge"||pick.kind==="face"||pick.kind==="vertex")&&view?.owns?.(pick)===true
    : edge ? pick.kind==="edge"&&view?.owns?.(pick)===true
    : resolveExactAppTargetV2(view,{pick,intent:"subObject"})?.target.kind==="face";
  if(!owner||!expected||!owner.controller.canSave()||!validPick()||!viewCurrent()||
     pick.documentId!==expected.documentId||pick.revision!==expected.revision)return;
  const {bodyId,id:faceId}=pick,controller=owner.controller;
  if(grip&&(!grip.axis.every(Number.isFinite)||Math.abs(Math.hypot(...grip.axis)-1)>1e-8))return;
  const joint=grip?.mode==="sub_move"&&pick.kind!=="face"&&viewportInteractionProfile()==="sketchup";
  const command=(distance:number)=>{
    if(grip?.mode==="sub_move"){
      if(joint)return {type:"move_pencil_joint",target:nativeSubobjectTargetV2(pick),world_displacement:{x:grip.axis[0]*distance,y:grip.axis[1]*distance,z:grip.axis[2]*distance}};
      return {
        type:"transform_subobject",
        target:nativeSubobjectTargetV2(pick),
        transform:{
          kind:"move",
          world_displacement:{
            x:grip.axis[0]*distance,
            y:grip.axis[1]*distance,
            z:grip.axis[2]*distance,
          },
        },
      };
    }
    if(grip?.mode==="edge"){
      const values=grip.axis.map(n=>n*distance);
      const prepared=view?.prepare?.("MoveEdge","Delta="+values.join(","),"m",{intent:"subObject",picks:[pick]});
      return prepared?.kind==="ready"?prepared.command:undefined;
    }
    const target={body:bodyId,face:faceId};
    return grip?.mode==="offset"?{type:"offset_face",target,signed_distance:distance}:
      options?.mode?{type:"push_pull_with_mode",target,signed_distance:distance,mode:options.mode}:
        {type:"push_pull",target,signed_distance:distance};
  };
  let closed=false,committing=false,version=0,queue:Promise<void>=Promise.resolve(),pending:AbortController|undefined;
  let draft:{lease:ExactPreviewLeaseV2;receipt:SketchPullV2Receipt;version:number;painted:boolean}|undefined;
  let failure:string|undefined;
  const valid=()=>!closed&&viewCurrent()&&operation.active()===owner&&operation.current()?.documentId===expected.documentId&&
    operation.current()?.revision===expected.revision;

  function serial<T>(task:()=>Promise<T>):Promise<T> {
    const next=queue.then(task);
    queue=next.then(()=>{},()=>{});
    return next;
  }
  async function retire(){
    const previous=draft;draft=undefined;
    if(previous)await controller.cancelPreview(expected!,previous.lease);
  }
  function close(){
    if(closed)return;
    closed=true;version++;pending?.abort();
    void serial(retire).catch(()=>{});
  }
  return {
    get closed(){return closed;},
    get failure(){return failure;},
    preview(distance){
      if(closed||committing)return Promise.resolve(undefined);
      const requested=++version;
      pending?.abort();
      return serial(async()=>{
        if(requested!==version)return undefined;
        if(!valid()){close();await retire();return undefined;}
        if(distance===null||!Number.isFinite(distance)||distance===0){
          failure=undefined;await retire();return undefined;
        }
        const signal=new AbortController();pending=signal;
        const next=command(distance);
        if(!next){pending=undefined;await retire();return undefined;}
        const result=await controller.previewEdit(expected,gesture,bodyId,next,signal.signal);
        if(pending===signal)pending=undefined;
        if(result.kind!=="preview"){
          if(requested===version&&valid()){
            const reason=result.kind==="rejected"?(result.message??result.code):
              result.kind==="quarantined"?"Native result could not be verified. Reopen the project before retrying.":result.kind;
            if(reason!==failure)report("info","PushPull: "+reason+" Choose another distance or face.");
            failure=reason;
          }
          await retire();return undefined;
        }
        const cache=result.projection.caches.find(c=>c.bodyId===bodyId);
        if(requested!==version||!valid()||!cache){
          // The new native generation superseded the previous local draft.
          draft=undefined;await controller.cancelPreview(expected,result.lease);return undefined;
        }
        failure=undefined;
        const receipt=Object.freeze({cache,...(joint?{linked:result.projection.caches.filter(c=>c.bodyId!==bodyId)}:{}),distance,mode:(grip?.mode==="sub_move"?"edge":grip?.mode??"pull")} as const);
        draft={lease:result.lease,receipt,version:requested,painted:false};

        return receipt;
      });
    },
    markRendered(receipt){
      if(!valid()){close();return false;}
      if(committing||!draft||draft.receipt!==receipt||draft.version!==version||
         !controller.markPreviewRendered(expected,draft.lease))return false;
      draft.painted=true;return true;
    },
    confirm(receipt){
      if(!valid()){close();return Promise.resolve(false);}
      if(committing||!draft?.painted||draft.receipt!==receipt||draft.version!==version)return Promise.resolve(false);
      const ready=draft;committing=true;
      return serial(async()=>{
        if(!valid()||draft!==ready){close();await retire();return false;}
        let cancelRetention:void|(()=>void)=undefined;
        try{cancelRetention=onConfirm?.();}catch{/* Selection retention is optional, not authorization. */}
        let result:Awaited<ReturnType<typeof controller.commitPreview>>;
        try{result=await controller.commitPreview(expected,ready.lease);}
        catch{
          if(typeof cancelRetention==="function")cancelRetention();
          failure="Commit not verified. Check the document before retrying.";
          report("error","PushPull: "+failure);close();return false;
        }
        if(result.kind!=="published"){
          if(typeof cancelRetention==="function")cancelRetention();
          failure=result.kind==="rejected"?(result.message??result.code):"Commit not verified. Check the document before retrying.";
          report("error","PushPull: "+failure);
          await retire();committing=false;return false;
        }
        draft=undefined;closed=true;
        report("result",grip?"Exact subobject edit committed.":"Exact Push/Pull complete.");
        return true;
      });
    },
    cancel:close,
  };
}

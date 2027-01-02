import {retainKernelSessionReplyV2,type KernelSessionReplyV2} from "./kernelSessionReplyV2";
import {createManagedProjectPort,type LibraryInvoke} from "./projectLibraryPort";
import { invoke } from "@tauri-apps/api/core";
import {isProjectPullFeatureV2} from "./kernelProjectPullV2";
import {matchesSurfacePreparationV2,type SurfacePreparationTargetV2} from "./kernelPreparedSurfaceV2";
import {isKernelMutationReceiptKindV2,kernelMutationReceiptKindV2,type KernelMutationReceiptKindV2} from "./kernelMutationReceiptV2";

type NativeInvoke = (command: string, args: { request: string }) => Promise<unknown>;
const operations = ["review_dxf", "discard_dxf", "accept_dxf", "open", "stage_open", "read", "read_display_index", "read_display_page", "read_copy_receipt", "read_mutation_receipt", "execute", "extrude_profile", "loft_sections", "planar_srf", "prepare_surface_feature", "query_offset_preview_side", "query_surface_curvature", "query_control_lattice", "query_subd_conversion_quality", "inspect_definition_wall_thickness", "measure_angle", "measure_curve_length", "inspect_mass_properties", "export_exact", "bake_blueprint_exact", "copy_bodies_translated", "checkpoint", "close"] as const;
type Operation = typeof operations[number];
const opensDocument = (op: Operation) => op === "open" || op === "stage_open";
const passiveRead = (op: Operation) => op === "read_display_index" || op === "read_display_page" || op === "read_copy_receipt" || op === "read_mutation_receipt" || op==="discard_dxf" || op==="review_dxf" || op === "inspect_mass_properties" || op === "export_exact" || op === "query_offset_preview_side" || op === "query_surface_curvature" || op === "query_control_lattice" || op === "query_subd_conversion_quality" || op === "inspect_definition_wall_thickness";
const executesCommand = (op: Operation) => op==="accept_dxf" || op === "execute" || op === "extrude_profile" || op === "loft_sections" || op === "planar_srf" || op === "bake_blueprint_exact" || op === "copy_bodies_translated";
type Header = { mutationReceipt?:{id:string;kind:KernelMutationReceiptKindV2;topology:"on_demand"|"included"}; copyReceipt?:{id:string;topology:"on_demand"|"included"}; largeIfc?:boolean; pencilRead?:boolean; boxDraftRead?:boolean; creationDraftRead?:boolean; documentId: string; op: Operation; expectedRevision?: number; surface?:SurfacePreparationTargetV2 };
type Fault = "invalidRequest" | "invalidReply" | "staleRevision" | "busy" | "cancelled" |
  "timedOut" | "kernelUnavailable" | "documentQuarantined" | "documentNotOpen" | "documentAlreadyOpen";
export type KernelSessionV2TransportReceipt =
  | KernelSessionReplyV2
  | { kind: "transportError"; code: Fault; uncertain: boolean };

export type TomoAiApplySource = {documentId:string;revision:number;selectionIds:string[];selectionVersion?:number;planeVersion?:number};
type TomoAiApplyInvoke = (command:"tomoai_desktop_apply",args:{id:string;source:TomoAiApplySource})=>Promise<unknown>;
type ClientOptions = { invokeTomoAiApply?:TomoAiApplyInvoke; invokeLibrary?:LibraryInvoke; native?: boolean; invokeNative?: NativeInvoke; makeWorker?: () => Worker; timeoutMs?: number };
type Delivery = { finish: (output: unknown) => void; unavailable: () => void };
const fault = (code: Fault, uncertain = false): KernelSessionV2TransportReceipt =>
  ({ kind: "transportError", code, uncertain });
const isRevision = (value: unknown): value is number =>
  typeof value === "number" && Number.isSafeInteger(value) && value >= 0;

function parseHeader(input: string): Header | undefined {
  try {
    const { protocolVersion, documentId, op, expectedRevision, archive, feature, pencil, boxDraft, creationDraft, command, copyReceiptId, mutationReceiptId, mutationKind, includeTopology, export:exchange } = JSON.parse(input);
    if (protocolVersion !== 2 || typeof documentId !== "string" || !documentId.trim() ||
        !operations.includes(op) ||
        (opensDocument(op) ? expectedRevision !== undefined : !isRevision(expectedRevision)) ||
        (op === "stage_open" && (typeof archive !== "string" || archive.length === 0))) return;
    if(mutationReceiptId!==undefined||mutationKind!==undefined||op==="read_mutation_receipt"){
      const kind=op==="read_mutation_receipt"?mutationKind:kernelMutationReceiptKindV2(command);
      if(copyReceiptId!==undefined||typeof mutationReceiptId!=="string"||
         !/^[a-zA-Z0-9_-]{1,64}$/.test(mutationReceiptId)||!isKernelMutationReceiptKindV2(kind)||
         (op!=="read_mutation_receipt"&&(op!=="execute"||mutationKind!==undefined||includeTopology!==undefined)))return;
      return {documentId,op,expectedRevision,mutationReceipt:{id:mutationReceiptId,kind,
        topology:includeTopology===true?"included":"on_demand"}};
    }
    if(copyReceiptId!==undefined||op==="read_copy_receipt"){
      const copy=command?.type==="copy_batch"||
        (command?.type==="array_batch"&&command?.pattern?.kind==="translations");
      if(typeof copyReceiptId!=="string"||!/^[a-zA-Z0-9_-]{1,64}$/.test(copyReceiptId)||
          (op!=="read_copy_receipt"&&(op!=="execute"||!copy)))return;
      return {documentId,op,expectedRevision,copyReceipt:{id:copyReceiptId,topology:includeTopology===true?"included":"on_demand"}};
    }
    if(op==="prepare_surface_feature"){
      if(typeof feature?.type!=="string" || typeof feature.bodyId!=="string" || !feature.bodyId.trim())return;
      const {type,bodyId}=feature;
      let surface:SurfacePreparationTargetV2={type,bodyId,...(feature.authored===true?{authored:true}:{})};
      if(isProjectPullFeatureV2(type)){
        if(type==="project_curve"){
          const direction=(feature as {direction?:unknown}).direction;
          if(!direction||typeof direction!=="object"||Array.isArray(direction)||
              !Number.isFinite((direction as {x?:unknown}).x)||!Number.isFinite((direction as {y?:unknown}).y)||
              !Number.isFinite((direction as {z?:unknown}).z))return;
        }
        if(feature.batch!==undefined){
          const {layer,objectIds}=feature.batch??{};
          if(typeof layer!=="string"||!Array.isArray(objectIds)||!objectIds.every(id=>typeof id==="string"))return;
          surface={type,bodyId,batch:{layer,objectIds}};
        }
      }
      if(type==="curve_points"){
        const {mode,degree,closed,points}=feature;
        if((mode!=="controls"&&mode!=="interpolate")||typeof closed!=="boolean"||
            (degree!==undefined&&(!Number.isSafeInteger(degree)||degree<1||degree>11))||
            !Array.isArray(points)||points.length<2||points.length>64||!points.every(p=>
              p&&Number.isFinite(p.x)&&Number.isFinite(p.y)&&Number.isFinite(p.z)))return;
        // Bind the trusted receipt to the exact submitted points, not just its ID.
        surface={type,bodyId,mode,degree,closed,points};
      }
      return {documentId,op,expectedRevision,surface};
    }
    // Large IFC preparation validates a detached native document before publication.
    // Keep the regular deadline on all mutations, reads and other exchange requests.
    const largeIfc=op==="export_exact" && exchange?.format==="prepare_import" &&
      exchange.sourceFormat==="ifc" && typeof exchange.bytesBase64==="string" && exchange.bytesBase64.length>=1024*1024;
    return { documentId, op, expectedRevision, largeIfc, pencilRead:op==="read" && pencil?.type==="super_line", boxDraftRead:op==="read" && boxDraft!==undefined, creationDraftRead:op==="read" && creationDraft!==undefined };
  } catch { return; }
}

export function createKernelSessionV2Client(options: ClientOptions = {}) {
  const native = options.native ?? (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window);
  const invokeNative = options.invokeNative ?? invoke<unknown>;
  const makeWorker = options.makeWorker ?? (() =>
    new Worker(new URL("./kernelSessionV2.worker.ts", import.meta.url), { type: "module" }));
  const live = new Map<string, number>();
  const quarantined = new Set<string>();
  const busy = new Set<string>();
  const deliveries = new Map<number, Delivery>();
  let worker: Worker | undefined;
  let id = 0;
  let stopped = false;
  let warmupPromise: Promise<void> | undefined;
  let warming: {resolve():void; reject(error:Error):void; timer:ReturnType<typeof setTimeout>} | undefined;

  function loseTransport() {
    if (stopped) return;
    stopped = true;
    if (warming) {
      clearTimeout(warming.timer);
      warming.reject(Error("kernelUnavailable"));
      warming = undefined;
    }
    warmupPromise = undefined;
    for (const p of deliveries.values()) p.unavailable();
    worker?.terminate();
    worker = undefined;
  }
  function webWorker() {
    if (!worker) {
      worker = makeWorker();
      worker.onmessage = ({ data }) => {
        if (data?.kind === "warmup") {
          if (data.transportError !== undefined) loseTransport();
          else if (warming) {
            clearTimeout(warming.timer);
            warming.resolve();
            warming = undefined;
          }
          return;
        }
        const pending = deliveries.get(data?.id);
        if (!pending) return;
        if (data.transportError !== undefined) pending.unavailable();
        else pending.finish(data.output);
      };
      worker.onerror = loseTransport;
      worker.onmessageerror = loseTransport;
    }
    return worker;
  }

  function accept(output: unknown, h: Header, passive: boolean) {
    if (typeof output !== "string") return undefined;
    try {
      const r = JSON.parse(output);
      if (r.protocolVersion !== 2 || (r.documentId !== undefined && r.documentId !== h.documentId)) return undefined;
      if (r.ok === false) return typeof r.error?.code === "string"?r:undefined;
      if (r.ok !== true || r.documentId !== h.documentId || r.result?.op !== h.op || !isRevision(r.revision)) return undefined;
      const expected = h.expectedRevision ?? 0;
      if (h.op === "open" && r.revision !== 0) return undefined;
      // The staged incarnation restores the revision from Rust, not from the caller.
      if (!opensDocument(h.op) && r.revision !== expected &&
          (!executesCommand(h.op) || r.revision !== expected + 1)) return undefined;
      if ((h.op==="accept_dxf" || h.op === "planar_srf" || h.op === "bake_blueprint_exact" || h.op === "copy_bodies_translated") && r.revision !== expected + 1) return undefined;
      if (executesCommand(h.op) && (r.result.reply?.base_revision !== expected ||
          r.result.reply?.revision !== r.revision)) return undefined;
      if(h.copyReceipt){
        const copy=r.result.copyReceipt, reply=r.result.reply;
        const change=reply?.output?.change;
        if(copy?.id!==h.copyReceipt.id||copy.revision!==r.revision||copy.topology!==h.copyReceipt.topology||
           reply?.base_revision!==r.revision-1||reply.revision!==r.revision||reply.output?.kind!=="edited"||
           !Array.isArray(change?.upserted)||!Array.isArray(change?.removed)||change.removed.length!==0||
           change.upserted.some((id:unknown)=>typeof id!=="string")||
           (copy.topology==="included"?change.topology===undefined:change.topology!==undefined))return undefined;
      }

      if(h.mutationReceipt){
        const {mutationReceipt,reply}=r.result;
        const change=reply?.output?.change;
        const unchanged=h.op==="execute"&&r.revision===expected&&reply?.output?.kind==="unchanged"&&mutationReceipt===undefined;
        if(!unchanged&&(
          mutationReceipt?.id!==h.mutationReceipt.id||mutationReceipt.kind!==h.mutationReceipt.kind||
          mutationReceipt.revision!==r.revision||mutationReceipt.topology!==h.mutationReceipt.topology||
          reply?.base_revision!==r.revision-1||reply.revision!==r.revision||reply.output?.kind!=="edited"||
          !Array.isArray(change?.upserted)||!Array.isArray(change?.removed)||
          [...change.upserted,...change.removed].some(id=>typeof id!=="string")||
          (mutationReceipt.topology==="included"?change.topology===undefined:change.topology!==undefined)))return undefined;
      }
      if(h.surface&&!matchesSurfacePreparationV2(h.surface,r.result.command))return undefined;
      if (h.op === "checkpoint" && (typeof r.result.archive !== "string" || r.result.archive.length === 0))
        return undefined;
      if (h.op === "close") {
        live.delete(h.documentId);
        // The underlying incarnation cannot be reused after closing.
        quarantined.add(h.documentId);
      } else if (!passive) live.set(h.documentId, r.revision);
      return r;
    } catch { return undefined; }
  }

  function warmup(): Promise<void> {
    if (stopped) return Promise.reject(Error("kernelUnavailable"));
    if (native) return Promise.resolve();
    if (warmupPromise) return warmupPromise;
    const pending = warmupPromise = new Promise<void>((resolve, reject) => {
      warming = {resolve, reject, timer:setTimeout(loseTransport, options.timeoutMs ?? 30_000)};
    });
    try { webWorker().postMessage({ kind: "warmup" }); } catch { loseTransport(); }
    return pending;
  }

  function send(input: string, signal?: AbortSignal, checkpointRead = false): Promise<KernelSessionV2TransportReceipt> {
    const h = parseHeader(input);
    if (!h || (checkpointRead && h.op !== "checkpoint")) return Promise.resolve(fault("invalidRequest"));
    if (signal?.aborted) return Promise.resolve(fault("cancelled"));
    if (stopped) return Promise.resolve(fault("kernelUnavailable"));
    if (quarantined.has(h.documentId)) return Promise.resolve(fault("documentQuarantined"));
    if (busy.has(h.documentId)) return Promise.resolve(fault("busy"));
    const revision = live.get(h.documentId);
    if (opensDocument(h.op)) {
      if (revision !== undefined) return Promise.resolve(fault("documentAlreadyOpen"));
    } else {
      if (revision === undefined) return Promise.resolve(fault("documentNotOpen"));
      if (h.expectedRevision !== revision) return Promise.resolve(fault("staleRevision"));
    }

    // These Rust operations do not mutate. Leave the slot open for authoring
    // and retirement (New must be able to close the previous registry entry),
    // even while the old host is still preparing an export.
    const passive = checkpointRead || h.pencilRead===true || h.boxDraftRead===true || h.creationDraftRead===true || passiveRead(h.op);
    const uncertain = !passive;
    if (!passive) busy.add(h.documentId);
    const requestId = ++id;
    return new Promise(resolve => {
      let settled = false;
      let recoveryId: number|undefined;
      let recoveryTimer: ReturnType<typeof setTimeout>|undefined;
      function settle(result: KernelSessionV2TransportReceipt) {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        clearTimeout(recoveryTimer);
        if(recoveryId!==undefined)deliveries.delete(recoveryId);
        signal?.removeEventListener("abort", abort);
        deliveries.delete(requestId);
        if (!passive) busy.delete(h!.documentId);
        if (result.kind === "transportError" && result.uncertain) quarantined.add(h!.documentId);
        resolve(result);
      }
      const abort = () => settle(fault("cancelled", uncertain));
      const timeout = options.timeoutMs ?? (h.largeIfc ? 180_000 : 30_000);
      const timer = setTimeout(() => {
        if((!h.copyReceipt&&!h.mutationReceipt)||h.op!=="execute"){settle(fault("timedOut",uncertain));return;}
        // Keep the original socket/worker reply eligible. Ask the exact
        // native incarnation for this operation; never resend a write.
        const expectedRevision=h.expectedRevision!+1;
        const recovery:Header={...h,op:h.mutationReceipt?"read_mutation_receipt":"read_copy_receipt",expectedRevision};
        const packet=JSON.stringify({protocolVersion:2,documentId:h.documentId,op:recovery.op,expectedRevision,
          ...(h.mutationReceipt?{mutationReceiptId:h.mutationReceipt.id,mutationKind:h.mutationReceipt.kind}:
            {copyReceiptId:h.copyReceipt!.id})});
        recoveryId=++id;
        recoveryTimer=setTimeout(()=>settle(fault("timedOut",true)),timeout);
        const probe:Delivery={
          finish:output=>{
            if(settled)return;
            const parsed=accept(output,recovery,true);
            if(parsed?.ok!==true)return; // An early probe is not proof of non-commit.
            const confirmed={...parsed,result:{...parsed.result,op:"execute"}};
            live.set(h.documentId,expectedRevision);
            settle(retainKernelSessionReplyV2(JSON.stringify(confirmed),confirmed));
          },
          unavailable:()=>{/* Original delivery may still confirm the mutation. */},
        };
        deliveries.set(recoveryId,probe);
        try{
          if(native)void invokeNative("kernel_session_command_v2",{request:packet}).then(probe.finish,probe.unavailable);
          else webWorker().postMessage({id:recoveryId,input:packet});
        }catch{probe.unavailable();}
      },timeout);
      signal?.addEventListener("abort", abort, { once: true });
      const delivery: Delivery = {
        finish: output => {
          if (settled) return;
          // A passive result has no authority to publish after an edit or
          // close, including while that regular operation has not answered.
          if (passive && (busy.has(h.documentId) || quarantined.has(h.documentId) ||
              live.get(h.documentId) !== h.expectedRevision)) {
            settle(fault("staleRevision"));
            return;
          }
          const parsed=accept(output,h,passive);
          if (parsed!==undefined) settle(retainKernelSessionReplyV2(output as string,parsed));
          else settle(fault("invalidReply", uncertain));
        },
        unavailable: () => settle(fault("kernelUnavailable", uncertain)),
      };
      deliveries.set(requestId, delivery);
      try {
        if (native) void invokeNative("kernel_session_command_v2", { request: input })
          .then(delivery.finish, delivery.unavailable);
        else webWorker().postMessage({ id: requestId, input });
      } catch { delivery.unavailable(); }
    });
  }
  async function applyTomoAi(id:string,source:TomoAiApplySource):Promise<KernelSessionV2TransportReceipt>{
    const {documentId,revision}=source;
    if(!native||stopped)return fault("kernelUnavailable");
    if(quarantined.has(documentId))return fault("documentQuarantined");
    if(busy.has(documentId))return fault("busy");
    if(live.get(documentId)!==revision)return fault("staleRevision");
    busy.add(documentId);
    try{
      const result=await (options.invokeTomoAiApply??invoke<unknown>)("tomoai_desktop_apply",{id,source}) as {state?:string;id?:string;documentId?:string;nativeRevision?:number;kernelReply?:unknown};
      const raw=JSON.stringify(result.kernelReply);
      if(result.id!==id||result.state!=="completed"||result.documentId!==documentId||result.nativeRevision!==revision+1||
        (result.kernelReply as {revision?:number})?.revision!==revision+1){quarantined.add(documentId);return fault("invalidReply",true);}
      const parsed=accept(raw,{documentId,op:"execute",expectedRevision:revision},false);
      if(parsed===undefined){quarantined.add(documentId);return fault("invalidReply",true);}
      return {kind:"reply",output:raw};
    }catch{quarantined.add(documentId);return fault("kernelUnavailable",true);}
    finally{busy.delete(documentId);}
  }
  return { ...createManagedProjectPort({native,invoke:options.invokeLibrary??invoke<unknown>,stopped:()=>stopped,live,busy,quarantined}),
    send, applyTomoAi, warmup, dispose: loseTransport,
    readCheckpoint: (input:string,signal?:AbortSignal)=>send(input,signal,true) };
}

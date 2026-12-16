import type { CadDrawingBatch } from "../app/aiDrawingEvidence";
import type { DrawingSheetReader, DrawingSheetReadout } from "./drawingSheetReadout";

/** Scope supplied by the current App, not a hash reconstructed from saved geometry. */
export type DrawingDocumentStamp=Readonly<{session:object; revision:number; marker:number; graph:object}>;
export type DrawingSheetFile=Pick<File,"name"|"size"|"arrayBuffer">;
type Pending={file:DrawingSheetFile; stamp:DrawingDocumentStamp; controller:AbortController};
type Adopted=Pending & {scope:object};
const SAME_FILE_LIMIT=16*1024*1024;
const same=(left:DrawingDocumentStamp, right:DrawingDocumentStamp)=>
  left.session===right.session && left.revision===right.revision && left.marker===right.marker && left.graph===right.graph;

/** Own one immutable File chosen through the real CAD ingress. Pending analysis is not CAD authority.
 * Capturing a File at import does not read bytes, run the worker or mutate the scene. */
export function createImportedDrawingSheetSession(
  documentStamp:()=>DrawingDocumentStamp,
  analyze:(bytes:ArrayBuffer,signal:AbortSignal)=>Promise<DrawingSheetReadout|null>,
) {
  let pending:Pending|null=null;
  let active:Adopted|null=null;
  // Volatile association only; copying or serializing a batch cannot copy authority.
  const cadBatchScopes=new WeakMap<CadDrawingBatch,object>();
  const cancelPending=()=>{
    pending?.controller.abort();
    pending=null;
  };
  const releaseActive=()=>{
    active?.controller.abort();
    active=null;
  };
  const invalidate=()=>{
    cancelPending();
    releaseActive();
  };
  const readActive=()=>{
    if(active && !same(active.stamp,documentStamp())) releaseActive();
    return active;
  };
  const reader:DrawingSheetReader={
    currentScope:()=>readActive()?.scope??null,
    async read(scope) {
      const claim=readActive();
      if(!claim || claim.scope!==scope) return null;
      const bytes=await claim.file.arrayBuffer();
      if(readActive()!==claim || claim.controller.signal.aborted ||
        bytes.byteLength!==claim.file.size || bytes.byteLength>SAME_FILE_LIMIT) return null;
      const readout=await analyze(bytes,claim.controller.signal);
      return readActive()===claim && !claim.controller.signal.aborted ? readout : null;
    },
  };
  return {
    reader,
    /** Called once immediately after the existing successful ordinary CAD commit.
     * Without successful sheet adoption, the prior standalone CAD readout still works. */
    captureAdoptedCadBatch(activate:null|(()=>boolean),capture:()=>CadDrawingBatch|null):CadDrawingBatch|null {
      const prior=readActive();
      const adopted=activate?.()===true ? readActive() : null;
      const batch=capture();
      if(adopted && adopted!==prior && readActive()===adopted && batch?.session===adopted.stamp.session &&
          batch.units==="declared" && batch.profiles.size)
        cadBatchScopes.set(batch,adopted.scope);
      return batch;
    },
    scopeForCadBatch(batch:CadDrawingBatch|null):object|null {
      const scope=batch && cadBatchScopes.get(batch);
      return scope && scope===readActive()?.scope ? scope : null;
    },
    invalidate,
    cancelPending,
    /** Call on replacement selection before awaiting any read. Failure must not revive old evidence. */
    begin(file:DrawingSheetFile):object|null {
      invalidate();
      if(!/\.dxf$/i.test(file.name) || !Number.isSafeInteger(file.size) || file.size<=0 || file.size>SAME_FILE_LIMIT)
        return null;
      pending={file,stamp:documentStamp(),controller:new AbortController()};
      return pending;
    },
    /** Arm immediately before the successful synchronous CAD commit; accepts only that one revision. */
    prepareAdoption(ticket:object|null|undefined):null|(()=>boolean) {
      const claim=pending;
      if(!ticket || claim!==ticket || claim.controller.signal.aborted || !same(claim.stamp,documentStamp()))
        return null;
      return ()=>{
        if(pending!==claim || claim.controller.signal.aborted) return false;
        const stamp=documentStamp();
        if(stamp.session!==claim.stamp.session || stamp.graph!==claim.stamp.graph ||
          stamp.revision!==claim.stamp.revision+1 || stamp.marker!==claim.stamp.marker+1) {
          cancelPending();
          return false;
        }
        active={...claim,stamp,scope:{}};
        pending=null;
        return true;
      };
    },
    expireOnDocumentChange() { readActive(); },
  };
}

import type { createExactAuthoringV2, ExactAuthoringLeaseV2 } from "./exactAuthoringV2.ts";
import { buildExactProfileV2, type ExactProfileFrameV2, type ExactProfileSegmentV2 } from "./exactProfileV2.ts";

type Port = Pick<ReturnType<typeof createExactAuthoringV2<unknown>>,"extrudeProfile"> & {
  current(): ExactAuthoringLeaseV2 | null | undefined;
};
type Phase = "collecting" | "sealed" | "pending" | "completed" | "cancelled";
type DraftCode = "stale" | "busy" | "finished" | "cancelled" | "unfinished" | "invalid-profile" | "superseded" | "uncertain";
const refused = (code:DraftCode) => ({kind:"draft-rejected",code} as const);

/** One-shot v2 profile command, not a scene-curve authoring API. Everything
 * before Finish is disposable picker data and is deliberately not saved.
 * Outer/hole order and one captured chart are authored; Rust checks geometry. */
export function createExactContourDraftV2(port:Port,{bodyId,frame}: {bodyId:string; frame:ExactProfileFrameV2}) {
  const current=()=>{
    try { return port.current(); }
    catch { return undefined; }
  };
  const start=current();
  if (!start || !start.documentId.trim() || !Number.isSafeInteger(start.revision) || start.revision<0) return;
  const pinned=Object.freeze({documentId:start.documentId,revision:start.revision});
  const chart=structuredClone(frame);
  const rings:ExactProfileSegmentV2[][]=[[]];
  let phase:Phase="collecting";
  let segments=0;
  const lastRing=()=>rings[rings.length-1]!;
  const stillPinned=()=>{
    const active=current();
    return active?.documentId===pinned.documentId && active.revision===pinned.revision;
  };

  function add(segment:ExactProfileSegmentV2):boolean {
    if (phase!=="collecting" || !stillPinned() || segments>=256) return false;
    // Copy now, not at Finish: cursor, chart and caller edits may outlive this click.
    try { lastRing().push(structuredClone(segment)); } catch { return false; }
    segments++;
    return true;
  }
  function sealRing():boolean {
    if (phase!=="collecting" || !stillPinned() || !lastRing().length) return false;
    phase="sealed"; // Does not add a segment or guess closure.
    return true;
  }
  function startHole():boolean {
    if (phase!=="sealed" || !stillPinned() || rings.length>=33) return false;
    rings.push([]);
    phase="collecting";
    return true;
  }
  function back():boolean {
    if (!stillPinned()) return false;
    if (phase==="sealed") { phase="collecting"; return true; }
    if (phase!=="collecting") return false;
    if (lastRing().length) { lastRing().pop(); segments--; return true; }
    if (rings.length>1) { rings.pop(); phase="sealed"; return true; }
    return false;
  }
  function cancel():boolean {
    // After dispatch only the real controller can settle an uncertain write.
    if (phase!=="collecting" && phase!=="sealed") return false;
    phase="cancelled";
    return true;
  }
  async function finish(displacement:ExactProfileInput["displacement"]) {
    if (phase==="pending") return refused("busy");
    if (phase==="cancelled") return refused("cancelled");
    if (phase==="completed") return refused("finished");
    if (!stillPinned()) return refused("stale");
    if (phase!=="sealed") return refused("unfinished");
    const inputs=rings.map(input=>({frame:chart,segments:input.map(value=>({source:"analytic-picker",value}))}));
    const [outer,...holes]=inputs;
    const built=buildExactProfileV2({bodyId,outer,holes,displacement});
    if (built.kind!=="ready") return refused("invalid-profile");
    phase="pending";
    try {
      const result=await port.extrudeProfile(pinned,built.profile);
      const owner=current();
      if ((owner && owner.documentId!==pinned.documentId) ||
          (result.kind==="published" && owner?.revision!==result.revision)) {
        phase="completed";
        return refused("superseded");
      }
      // Only a proven refusal at the same revision is editable/retryable.
      phase=result.kind==="rejected" && stillPinned() ? "sealed" : "completed";
      return result;
    } catch {
      phase="completed";
      return refused("uncertain");
    }
  }
  return {add,sealRing,startHole,back,cancel,finish};
}

type ExactProfileInput = import("./exactProfileV2.ts").ExactProfileInputV2;

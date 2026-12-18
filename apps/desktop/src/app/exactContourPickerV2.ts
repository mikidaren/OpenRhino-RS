import type { createExactAuthoringV2, ExactAuthoringLeaseV2 } from "./exactAuthoringV2.ts";
import { createExactContourDraftV2 } from "./exactContourDraftV2.ts";
import type { ExactProfileFrameV2, ExactProfileInputV2, ExactProfileSegmentV2 } from "./exactProfileV2.ts";

type UV=readonly [number,number];
type Tool="line"|"arc-center";
type Direction="CW"|"CCW";
interface Ring { sealed:boolean; segments:ExactProfileSegmentV2[] }
interface Pick { lease:ExactAuthoringLeaseV2; frame:ExactProfileFrameV2; uv:UV }
export interface ExactContourDraftPreviewV2 {
  lease:ExactAuthoringLeaseV2;
  frame:ExactProfileFrameV2;
  rings:readonly Ring[];
  pending:readonly UV[];
}
export interface ExactContourPickerPortsV2 {
  currentLease():ExactAuthoringLeaseV2|null|undefined;
  currentFrame():ExactProfileFrameV2|null|undefined;
  observeAuthority(reconcile:()=>void):()=>void;
  extrudeProfile:ReturnType<typeof createExactAuthoringV2<unknown>>["extrudeProfile"];
  // Both hooks must address only this tool's transient overlay, not SceneDoc.
  showDraft(preview:ExactContourDraftPreviewV2):void;
  clearDraft():void;
}

const axes=["origin","xAxis","yAxis","normal"] as const;
const sameFrame=(a:ExactProfileFrameV2,b:ExactProfileFrameV2|null|undefined)=>
  !!b && axes.every(key=>a[key].every((value,i)=>value===b[key][i]));
const sameLease=(a:ExactAuthoringLeaseV2,b:ExactAuthoringLeaseV2|null|undefined)=>
  b?.documentId===a.documentId && b.revision===a.revision;
const makeRefusal=(code:"revoked"|"busy"|"unfinished")=>({kind:"picker-rejected",code} as const);
const EPS=1e-9;

function author(tool:Tool,direction:Direction, points:readonly UV[]):ExactProfileSegmentV2|undefined {
  const [a,b,c]=points;
  if (!a||!b) return;
  const sx=b[0]-a[0], sy=b[1]-a[1], radius=Math.hypot(sx,sy);
  if (!(radius>EPS && Number.isFinite(radius))) return;
  if (tool==="line") return {type:"line",start:a,end:b};
  if (!c) return;
  const ex=c[0]-a[0], ey=c[1]-a[1], rEnd=Math.hypot(ex,ey);
  if (!(rEnd>EPS && Number.isFinite(rEnd))) return;
  // The third authored UV direction chooses angle, never a second radius.
  // These are direct picker inputs, not reconstructed scene/display samples.
  const ux=sx/radius, uy=sy/radius, vx=ex/rEnd, vy=ey/rEnd;
  let sweep=Math.atan2(ux*vy-uy*vx,ux*vx+uy*vy);
  if (Math.abs(sweep)<=1e-10) return;
  if (direction==="CW" && sweep>0) sweep-=2*Math.PI;
  if (direction==="CCW" && sweep<0) sweep+=2*Math.PI;
  return {type:"arc",center:a,radius,startAngle:Math.atan2(sy,sx),sweepAngle:sweep};
}

/**
 * UI seam for a one-shot exact contour. The host supplies already-authorized
 * snapped coordinates in one captured CPlane, not world or display points.
 * Nothing here persists pending strokes or mints independent scene curves.
 */
export function createExactContourPickerV2(port:ExactContourPickerPortsV2,{bodyId}:{bodyId:string}) {
  const first=port.currentLease(), currentFrame=port.currentFrame();
  if (!first || !currentFrame || !axes.every(key=>currentFrame[key].every(Number.isFinite))) return;
  const lease={...first}, frame=structuredClone(currentFrame);
  const owns=()=>sameLease(lease,port.currentLease())&&sameFrame(frame,port.currentFrame());
  const started=createExactContourDraftV2({
    current:()=>port.currentLease(),extrudeProfile:(...args)=>port.extrudeProfile(...args),
  },{bodyId,frame});
  if (!started) return;
  const draft=started;
  const rings:Ring[]=[{sealed:false,segments:[]}];
  let points:UV[]=[];
  let activeTool:Tool="line", direction:Direction="CCW";
  let revoked=false, hidden=false, inFlight=false;
  let stop:(()=>void)|undefined;
  const last=()=>rings[rings.length-1]!;
  const paint=()=>{ if (!hidden&&!revoked) port.showDraft(structuredClone({lease,frame,rings,pending:points})); };

  function hide() {
    if (hidden) return;
    hidden=true;
    port.clearDraft();
  }
  function dispose() {
    if (revoked) return;
    revoked=true;
    hide();
    points=[];
    rings.length=0;
    stop?.();
    stop=undefined;
  }
  function reconcile() {
    if (revoked || owns()) return;
    if (inFlight) { hide(); return; }
    draft.cancel();
    dispose();
  }
  const detach=port.observeAuthority(reconcile);
  if (revoked) detach(); else stop=detach;
  paint();

  function editable() {
    reconcile();
    return !revoked&&!hidden&&!inFlight;
  }
  function tool(next:Tool,way:Direction="CCW"):boolean {
    if (!editable()||last().sealed) return false;
    activeTool=next; direction=way; points=[];
    paint();
    return true;
  }
  function pick(input:Pick):boolean {
    if (!editable()||last().sealed||!sameLease(lease,input.lease)||!sameFrame(frame,input.frame) ||
        input.uv.length!==2||!Number.isFinite(input.uv[0])||!Number.isFinite(input.uv[1])) return false;
    const next:UV=[input.uv[0],input.uv[1]];
    const required=activeTool==="line"?2:3;
    if (points.length+1<required) { points.push(next); paint(); return true; }
    const segment=author(activeTool,direction,[...points,next]);
    if (!segment||!draft.add(segment)) return false;
    last().segments.push(segment);
    points=[];
    paint();
    return true;
  }
  function sealRing():boolean {
    if (!editable()||points.length||!draft.sealRing()) return false;
    last().sealed=true; paint(); return true;
  }
  function startHole():boolean {
    if (!editable()||!draft.startHole()) return false;
    rings.push({sealed:false,segments:[]}); paint(); return true;
  }
  function back():boolean {
    if (!editable()) return false;
    if (points.length) { points.pop(); paint(); return true; }
    if (!draft.back()) return false;
    if (last().sealed) last().sealed=false;
    else if (last().segments.length) last().segments.pop();
    else rings.pop();
    paint(); return true;
  }
  function escape() {
    if (revoked) return "revoked" as const;
    if (inFlight) { hide(); return "pending-write" as const; }
    draft.cancel();
    dispose();
    return "cancelled" as const;
  }
  async function finish(displacement:ExactProfileInputV2["displacement"]) {
    if (inFlight) return makeRefusal("busy");
    if (!editable()) return makeRefusal("revoked");
    if (points.length||!last().sealed) return makeRefusal("unfinished");
    inFlight=true;
    try {
      const result=await draft.finish(displacement);
      const canCorrect=result.kind==="rejected"||(result.kind==="draft-rejected"&&result.code==="invalid-profile");
      if (!canCorrect||hidden||!owns()) dispose();
      return result;
    } finally { inFlight=false; }
  }
  return {tool,pick,sealRing,startHole,back,escape,reconcile,finish};
}

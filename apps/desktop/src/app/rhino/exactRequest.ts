import {startInteractiveSession} from "../../rhino/interactive";
import type { InteractiveSessionState } from "../../types/blueprint";
import type { Pt } from "../types";
import type { CPlaneState } from "../../viewport/cplane";
import { exportExactStep } from "./exactStep";
import { latestDrag } from "./latestDrag";
declare const __EXACT_STEP__:boolean;
declare const __EXACT_LIVE_DRAG__:boolean;
import { isTauriRuntime } from "../../api/bridge";
import { translatable, moveUsage } from "./canonicalArchive";
import type { CurveData, RhinoOptionsState, SubObjectSelection, TriMeshData } from "../../types/blueprint";
import type { DocSnapshot, LayerState } from "../types";
import { uid } from "../sceneHelpers";
import type { ExactDocumentRegistry } from "./exactDocument";
import { prepareWallCut } from "./wallCut";
import { previewWallHole, type WallHost } from "./wallHole";
import { openingUsage, prepareOpening } from "./exactOpening";
import { exactResizeTarget, exactTargets } from "./exactTargets";
import type { CreatedBoxReceipt } from "./nativeBox/stage";

declare const __NATIVE_3DM_BOX_DEV__:boolean;

type Stage = ReturnType<ReturnType<typeof exactTargets>["stage"]> & {
  selectedMeshIds:string[]; selectedCurveIds:string[]; sceneCurves?:CurveData[];
};
type Candidate = {message:string; origins?:ExactDocumentRegistry["origins"]; createdBox?:CreatedBoxReceipt} & (
  {patch:Stage; confirm?:never} | {patch:Pick<Stage,"sceneMeshes">; confirm:()=>void | Promise<void>}
);
type Ticket = { release?:()=>void; label:string; current: () => boolean; publish: (value: Candidate) => void };
type Drawing={session:InteractiveSessionState;pick:(p:Pt)=>void;cancel:()=>void};
export type Display = {drawing?:Drawing;dragMeshes?:TriMeshData[];ticket: Ticket; candidate?: Candidate; confirming?: boolean} | null;

// The ticket owns both the pending worker request and the single use of
// its result. Never look up today's candidate in a stale button callback.
export function previewSlot(show:(display:Display)=>void) {
  let active:Display=null;
  // Rendering/dismissing a panel is not a document commit acknowledgement.
  const submitting=new Set<Ticket>();
  function cancel(ticket=active?.ticket, onlyLabel?:string) {
    if(!active || ticket!==active.ticket || (onlyLabel !== undefined && ticket.label !== onlyLabel)) return false;
    active.drawing?.cancel();
    active=null;
    ticket?.release?.();
    show(null);
    return true;
  }
  function invalidate() {
    if(active && !active.confirming && !active.ticket.current()) cancel();
  }
  // Direct commands and previews compete for the same exact document.
  // Reserve before importing the kernel, even if there is no panel to show.
  function start(current:Ticket["current"],publish:Ticket["publish"],delivery:"direct"|"preview"|"drag"="preview",label="ExactResize",release?:()=>void) {
    active?.drawing?.cancel();
    active?.ticket.release?.();
    const ticket={current,publish,label,release};
    active={ticket};
    show(delivery==="preview" ? active : null);
    return {
      live:()=>active?.ticket===ticket && current(),
      dismiss:()=>cancel(ticket),
      // The active preview owns the point. A delayed click from the first
      // corner can never satisfy the next corner or a replacement command.
      point(session:InteractiveSessionState):Promise<Pt|undefined> {
        return new Promise(resolve=>{
          if(active?.ticket!==ticket || !current()) return resolve(undefined);
          const drawing:Drawing={session,cancel:()=>resolve(undefined),pick(p){
            if(active?.drawing!==drawing) return;
            if(!current()){cancel(ticket);return;}
            active={ticket};show(active);
            resolve([...p]);
          }};
          active={ticket,drawing};show(active);
        });
      },
      drag(meshes?:TriMeshData[],released=false){
        if(active?.ticket!==ticket || active.candidate || !current()) return;
        show(released ? active : meshes ? {ticket,dragMeshes:meshes} : null);
      },
      ready(value:Candidate) {
        if(active?.ticket!==ticket || active.candidate) return;
        if(!current()) {cancel(ticket);return;}
        if(delivery==="direct") {
          // Consume before publishing, but keep ownership through the call
          // so a thrown commit is still reported by the request's catch.
          active={ticket,candidate:value};
          publish(value);
          cancel(ticket);
          return;
        }
        active={ticket,candidate:value};
        show(active);
      },
    };
  }
  function confirm(ticket:Ticket) {
    if(active?.ticket!==ticket || !active.candidate || active.confirming) return;
    const result=active.candidate;
    if(result.confirm && ticket.current()) {
      active={...active,confirming:true};
      submitting.add(ticket);
      show(active);
      const settle=()=>{submitting.delete(ticket);};
      try {
        const pending=result.confirm();
        if(pending) void pending.then(settle,settle);
        else settle();
      }
      catch (error) { settle(); throw error; }
      return;
    }
    cancel(ticket);
    if(ticket.current()) ticket.publish(result);
  }
  return {start,cancel,confirm,invalidate,occupied:()=>active!==null,isSubmitting:()=>submitting.size>0};
}

export type ExactScope = {
  topSingle?:boolean;
  cplane?:CPlaneState;
  archPropsMap?:DocSnapshot["archPropsMap"];
  session:object; revision:number; registry:ExactDocumentRegistry|null;
  meshes:TriMeshData[]; curves:CurveData[]; layers:LayerState[]; activeLayer:string;
  selection:string[]; curveSelection:string[]; face:SubObjectSelection|null;
  pick?:{current:()=>boolean}; mode:RhinoOptionsState["modelingAids"]["pushPullMode"];
  hidden:string[]; locked:string[]; deleted:string[]; hiddenCurves:string[]; lockedCurves:string[];
  busy:boolean; mixed:boolean; extras:boolean;
};
export type Host = {
  wall?: WallHost;
  read:()=>ExactScope;
  commit:(patch:Stage)=>void;
  onCommittedBox?:(receipt:CreatedBoxReceipt,registry:ExactDocumentRegistry)=>void;
  log:(kind:"error"|"result",message:string)=>void;
};

function prepare(text:string, op:string, host:Host, allowMixedOwnerMove=false) {
  const start=host.read();
  const {registry,meshes,selection,curveSelection,face,pick,session,revision,mode,layers,archPropsMap}=start;
  const move=op==="exactmove", resize=op==="exactresize", extrude=op==="exactextrude";
  const rect=extrude && /\srect(?:\s|$)/i.test(text);
  const drawRect=rect && /^exactextrude\s+\S+\s+rect\s+preview$/i.test(text);
  const frame=start.cplane;
  const preview=(move || resize || rect) && /\s+preview$/i.test(text);
  const pair=extrude && /\s+pair$/i.test(text);
  const count=/\s+holes$/i.test(text) ? 3 : pair || /\s+hole$/i.test(text) ? 2 : 1;
  const usePlane=extrude && /\scplane(?:\s|$)/i.test(text);
  const cplane=usePlane ? start.cplane : undefined;
  const profiles=extrude && !rect ? start.curves.slice(0,count) : [];
  // The default dispatcher remains unchanged. A mixed Move is an explicitly
  // opted-in whole-owner preview using the same verified owner/cache binding.
  const mixedMove=move && preview && registry?.scope==="mixed" && allowMixedOwnerMove;
  const targets=resize || mixedMove ? exactResizeTarget(registry,meshes,resize?face?.meshId:selection[0])
    : exactTargets(registry,meshes,move ? selection[0] : undefined,rect ? start.activeLayer : undefined);
  const locked=rect ? start.locked.slice() : [];
  const owner=targets.owner ?? null;
  const layer=targets.source?.layer ?? profiles[0]?.layer ?? start.activeLayer;
  // Freeze the complete set of neighbours from this document revision.
  // Mesh order need not agree with the registry; never skip an unknown owner.
  const neighbours=rect && registry && registry.size<=2 ? meshes.flatMap(m=>{
    const archive=registry.get(m.id)?.archive;
    return archive?.version==="canonical" ? [archive.body] : [];
  }) : undefined;
  if (registry && !move && !resize && !rect && (registry.size!==1 || extrude || !/\sOrigin=/i.test(text)))
    throw Error(registry.size<=2 && meshes[0] && registry.get(meshes[0].id)?.archive.version==="canonical"
      ? (registry.size===1 ? "Add a placed ExactBox or use " : "Use ")+"ExactExtrude 3 Rect 6,0 10,0.25 Preview (world XY, m)."
      : "Only a second placed box is supported: ExactBox 4 3 2 Origin=15,0,0 Yaw=0");

  // Validate once before rendering anything. Later invalidation is silent:
  // it belongs to an older request, not to the command now in the input.
  function eligible(s:ExactScope) {
    if (!targets.eligible || s.busy || s.session!==session || s.revision!==revision ||
        s.mode!==mode || s.registry!==registry || s.meshes!==meshes ||
        !s.layers.some(l=>l.name===layer && !l.layerLocked && !l.layerHidden)) return false;
    if (owner && (s.locked.includes(owner.shellId) || s.hidden.includes(owner.shellId) ||
        s.deleted.includes(owner.shellId))) return false;
    if(drawRect && (!s.topSingle || !frame || s.cplane!==frame)) return false;
    if(rect) return !!neighbours?.length && neighbours.length===meshes.length && preview && !s.face && !s.mixed && !s.extras &&
      !s.curves.length && !selection.length && s.selection===selection &&
      !curveSelection.length && s.curveSelection===curveSelection &&
      s.layers===layers && s.activeLayer===layer && s.archPropsMap===archPropsMap &&
      !s.hidden.length && !s.deleted.length &&
      // Other visible layers are read-only obstacles, never edit targets.
      // A locked body on the destination layer still blocks the operation.
      meshes.every(m=>s.layers.some(l=>l.name===m.layer && !l.layerHidden)) &&
      s.locked.length===locked.length && s.locked.every((id,i)=>id===locked[i] &&
        meshes.some(m=>m.id===id && m.layer!==layer));
    if (usePlane && (!cplane || s.cplane!==cplane)) return false;
    if ((usePlane || pair) && (s.face || s.mixed ||
        new Set(profiles.map(c=>c.id)).size!==count)) return false;
    if (extrude) return !s.extras && !s.selection.length && profiles.length===count &&
      s.curves.length===count && s.curveSelection===curveSelection && profiles.every((curve,i)=>!!curve.id &&
        curve===s.curves[i] && (curve.layer ?? s.activeLayer)===layer &&
        curveSelection.includes(curve.id) && !s.hiddenCurves.includes(curve.id) && !s.lockedCurves.includes(curve.id)) &&
      curveSelection.length===count;
    // Unselected loose curves are not targets of a verified mixed edit.
    // Any curve selection, even with a whole exact owner, stays incompatible.
    const mixedResize=resize && registry?.scope==="mixed";
    if (s.curveSelection.length || (s.curves.length && !mixedResize && !mixedMove)) return false;
    if (mixedResize && (s.selection.length || s.mixed)) return false;
    if (move) return !!owner && translatable(owner.archive) && selection.length===1 && selection===s.selection &&
      selection[0]===owner.shellId && !s.face && !s.mixed;
    if (resize) return !!owner && !!face && s.face===face && s.pick===pick && !!pick?.current();
    return s.activeLayer===layer && !s.selection.length;
  }
  if (!eligible(start)) {
    if (owner && (start.locked.includes(owner.shellId) || start.hidden.includes(owner.shellId)))
      throw Error("Unlock and show the solid before editing.");
    if (move) throw Error(moveUsage);
    if (resize) throw Error("Ctrl+Shift+click a visible unlocked exact face → ExactResize 1 Preview (m)");
    if(drawRect) throw Error("ExactExtrude 3 Rect Preview: single Top view, World XY, Planar off; one or two visible canonical solids, unlocked active layer and its objects, no selection.");
    if(rect) throw Error("ExactExtrude 3 Rect 6,0 10,0.25 Preview (m): one or two visible canonical solids, unlocked active layer and its objects, no selection.");
    if(pair) throw Error("ExactExtrude 3 Pair (m): select only two closed XY polylines on one visible unlocked layer.");
    if(usePlane) throw Error("ExactExtrude 0.2 CPlane [Hole|Holes] (m): select only closed polylines on one unlocked, visible layer.");
    if(extrude && /\sfront\s+hole$/i.test(text)) throw Error("Select two closed Front polylines on one unlocked layer → ExactExtrude 0.2 Front Hole (m)");
    if (extrude) throw Error(count===3 ? "Select three closed XY polylines on one unlocked layer → ExactExtrude 0.2 Holes (m)" :
      count===2 ? "Select two closed XY polylines on one unlocked layer → ExactExtrude 0.2 Hole (m)" :
      "Select one closed XY polyline on an unlocked layer → ExactExtrude 3 (m)");
    throw Error("Use an empty scene and an unlocked layer without a selection.");
  }
  return {targets,owner,face,profiles,cplane,layer,move,preview,extrude,pair,neighbours,drawRect,frame,current:()=>eligible(host.read())};
}

// The arrow samples only a distance. On release use the same lease and
// confirmation as the typed command; never infer geometry from triangles.
function beginExactNormal(host:Host,dispatch:(text:string,host:Host)=>unknown,
  startLive:(host:Host,current:()=>boolean)=>{sample:(d:number,final?:boolean)=>void;live:()=>boolean;dismiss:()=>void},
  face:SubObjectSelection,source:TriMeshData,extrude:boolean) {
  if(!__CANONICAL_HANDLES__ || !__CANONICAL_KERNEL__ || isTauriRuntime()) throw Error("Use ExactResize distance (m).");
  const plan=prepare("ExactResize Preview","exactresize",host);
  const owner=plan.owner;
  if(!owner || owner.archive.version!=="canonical" || plan.face!==face || plan.targets.source!==source ||
     face.kind!=="face" || face.controlComponent || !face.triangleIndices.length || host.read().mixed ||
     host.read().registry?.scope==="mixed")
    throw Error("Pick one unlocked slab top face.");
  const graph=owner.archive.body;
  const top=graph.shell.topFace;
  const n=graph.placement.normal;
  if(!face.triangleIndices.every(i=>owner.triangleFaceIds[i]===top) ||
     !graph.faces.some(f=>f.id===top && f.loops.length>1) ||
     !(Math.hypot(face.normal[0]-n.x,face.normal[1]-n.y,face.normal[2]-n.z)<1e-6))
    throw Error("Normal drag requires a slab top face with an opening.");
  let closed=false;
  const current=()=>plan.current() && !host.read().mixed;
  const live=__EXACT_LIVE_DRAG__ ? startLive(host,current) : undefined;
  const isCurrent=()=>!closed && (live?.live() ?? current());
  const normalized=(d:number)=>Number.isFinite(d) && Math.abs(d)>=1e-9 && Math.abs(d)<1e21 ? Number(d.toFixed(12)) : 0;
  return {face,source,extrude,isCurrent,cancel(){closed=true;live?.dismiss();},
    sample(distance:number){if(isCurrent()) live?.sample(normalized(distance));},
    release(distance:number){
      const d=normalized(distance);
      if(!isCurrent() || !d){live?.dismiss();return;}
      closed=true;
      if(live) live.sample(d,true);
      else dispatch("ExactResize "+d.toFixed(12)+" Preview",host);
    }};
}
export type ExactNormalDrag=ReturnType<typeof beginExactNormal>;

type Solver = typeof import("./prismPilot").exactCommand;
const loadSolver = async () => (await import("./prismPilot")).exactCommand;

export function createExactRequests(show:(display:Display)=>void, load:()=>Promise<Solver>=loadSolver,
    {allowMixedOwnerMove=false}:Readonly<{allowMixedOwnerMove?:boolean}>={}) {
  const slot=previewSlot(show);
  let runtime:import("./resizeLease").ResizeRuntime|undefined;

  function startLive(host:Host,current:()=>boolean){
    let lease:ReturnType<import("./resizeLease").ResizeRuntime["start"]>|undefined;
    const request=slot.start(current,()=>{throw Error("Drag requires a receipt.");},"drag","ExactResize",
      ()=>{queue.stop();lease?.close();});
    const fail=(e:unknown)=>{if(request.dismiss()) host.log("error","ExactResize: "+String(e));};
    const queue=latestDrag(async distance=>{
      if(!lease){
        const {ResizeRuntime}=await import("./resizeLease");
        if(!request.live()) throw Error("staleDocument");
        runtime ??= new ResizeRuntime();
        lease=runtime.start("ExactResize "+distance.toFixed(12),host,request.live);
      }
      return lease.preview(distance);
    },(display,final)=>{
      if(!request.live()){request.dismiss();return;}
      if(!final || !display){request.drag(display?.patch.sceneMeshes,final);return;}
      const session=lease!;
      request.ready({...display,confirm:()=>{
        return session.confirm().then(()=>{
          request.dismiss();host.log("result",display.message);
        },fail);
      }});
    },fail);
    return {sample:queue.sample,live:request.live,dismiss:request.dismiss};
  }

  function beginNormal(host:Host,face:SubObjectSelection,source:TriMeshData,extrude:boolean){
    return beginExactNormal(host,dispatch,startLive,face,source,extrude);
  }

  async function run(text:string, token:string, host:Host, drawnMove=false) {
    const report=(error:unknown)=>host.log("error",token+": "+(error instanceof Error ? error.message : String(error)));
    let plan:ReturnType<typeof prepare>;
    try { plan=prepare(text,token.toLowerCase(),host,allowMixedOwnerMove || drawnMove); }
    catch(error) { report(error); return; }
    const {current,move,preview,extrude,layer,owner,face,profiles,cplane,targets}=plan;
    let lease:ReturnType<import("./resizeLease").ResizeRuntime["start"]>|undefined;
    const request=slot.start(current, candidate=>{
      if (candidate.confirm) throw Error("A resize lease requires confirmation.");
      host.commit(candidate.patch);
      if(__NATIVE_3DM_BOX_DEV__ && candidate.createdBox)
        host.onCommittedBox?.(candidate.createdBox,candidate.patch.exactRegistry);
      host.log("result",candidate.message);
    },preview ? "preview" : "direct",plan.neighbours ? "ExactExtrude Rect" : move ? "ExactMove" : "ExactResize",()=>lease?.close());
    try {
      const command=preview ? text.replace(/\s+preview$/i,"") : text;
      if (__CANONICAL_HANDLES__ && preview && !move && owner?.archive.version==="canonical" && !isTauriRuntime()) {
        const {ResizeRuntime}=await import("./resizeLease");
        if(!request.live()) {request.dismiss();return;}
        runtime ??= new ResizeRuntime();
        const session=lease=runtime.start(command,host,request.live);
        const display=await session.preview();
        request.ready({...display,confirm:()=>{
          return session.confirm().then(()=>{
            request.dismiss();
            host.log("result",display.message);
          },error=>{if(request.dismiss()) report(error);});
        }});
        return;
      }
      const solve=await load();
      if (!request.live()) {request.dismiss(); return;}
      if(plan.neighbours) {
        const {solveRectangle}=await import("./exactRect");
        if(!request.live()){request.dismiss();return;}
        const id=uid("body");
        if(Object.prototype.hasOwnProperty.call(host.read().archPropsMap ?? {},id)) throw Error("Duplicate Rect ID.");
        const result=await solveRectangle(text,plan.neighbours,layer,id,request.live,solve,
          plan.drawRect ? {frame:plan.frame!,point:request.point} : undefined);
        if(!request.live()){request.dismiss();return;}
        if(!result){request.dismiss();return;}
        const staged=targets.stage(result);
        request.ready({message:result.message,origins:staged.exactRegistry.origins,
          patch:{...staged,selectedMeshIds:[],selectedCurveIds:[]}});
        return;
      }
      if(plan.pair) {
        const {solveExactPair}=await import("./exactPair");
        const pair=await solveExactPair(command,profiles,layer,request.live,solve);
        if(!pair || !request.live()){request.dismiss();return;}
        request.ready({message:"Rust B-Rep · Pair: 2 independent solids",
          patch:{...pair,sceneCurves:[],selectedMeshIds:[],selectedCurveIds:[]}});
        return;
      }
      const result=await solve(command,layer,uid("body"),owner,face,request.live,profiles,cplane);
      if (!request.live()) {request.dismiss(); return;}
      const staged=targets.stage(result);
      // The panel projects the very same patch handed to the host on Confirm.
      request.ready({
        message:result.message, origins:move ? staged.exactRegistry.origins : undefined,
        ...(__NATIVE_3DM_BOX_DEV__ && result.createdBox ? {createdBox:result.createdBox} : {}),
        patch:{...staged,selectedMeshIds:drawnMove && owner?[owner.shellId]:[],selectedCurveIds:[],...(extrude ? {sceneCurves:[]} : {})},
      });
    } catch(error) {
      if (request.dismiss()) report(error);
    }
  }

  async function openRect(text:string,host:Host) {
    const plan=prepareOpening(text,host.read);
    if (!plan) return host.log("error",openingUsage);
    const request=slot.start(plan.current,candidate=>{
      if (candidate.confirm) throw Error("Invalid opening receipt.");
      host.commit(candidate.patch);
      host.log("result",candidate.message);
    },"preview","ExactOpenRect");
    try {
      const {solveOpening}=await import("./prismPilot");
      if (!request.live()) {request.dismiss();return;}
      const result=await solveOpening(plan.input,plan.layer);
      if (!request.live()) {request.dismiss();return;}
      if (!(result.owner.volume<plan.volume)) throw Error("No material removed.");
      const staged=plan.targets.stage(result);
      request.ready({patch:{...staged,selectedMeshIds:[],selectedCurveIds:[]},origins:staged.exactRegistry.origins,
        message:"ExactOpenRect · through · local XY (m) · "+Number(result.owner.volume.toPrecision(12))+" m³"});
    } catch(error) {
      if(request.dismiss()) host.log("error","ExactOpenRect: "+(error instanceof Error?error.message:String(error)));
    }
  }

  async function split(text:string,host:Host) {
    const usage="ExactSplitThickness 0.08 Preview (m from the local base): select one visible unlocked whole canonical solid.";
    const match=/^ExactSplitThickness\s+([+]?(?:\d+(?:\.\d*)?|\.\d+))\s+Preview$/i.exec(text);
    const z=Number(match?.[1]);
    const {registry,session,revision,selection,meshes,archPropsMap}=host.read();
    const id=selection[0];
    if(!registry || !archPropsMap || !id || selection.length!==1 ||
        registry.get(id)?.archive.version!=="canonical" || !Number.isFinite(z) || z<=0)
      return host.log("error",usage);
    // readExact.busy covers all groups, instances, histories, cages and
    // evaluation meshes. Do not silently strip mixed/blocked targets.
    const scope=()=>{
      const s=host.read();
      if(s.session!==session || s.revision!==revision || registry!==s.registry || s.meshes!==meshes ||
          s.archPropsMap!==archPropsMap || s.selection!==selection || s.selection[0]!==id ||
          s.busy || s.mixed || s.face || s.curveSelection.length || s.curves.length) return null;
      return {session,revision,selectedMeshIds:selection,sceneMeshes:meshes,archPropsMap,layers:s.layers,
        blocked:new Set([...s.hidden,...s.locked,...s.deleted]),mixed:false,
        groups:[],instances:[],history:new Map<string,string>(),previews:[]};
    };
    const start=scope();
    if(!start || start.blocked.has(id)) return host.log("error",usage);
    let plan:ReturnType<typeof import("./exactSplit").prepareExactSplit>|undefined;
    const current=()=>{
      const s=scope();
      return !!s && !s.blocked.has(id) && (!plan || plan.current(registry,s));
    };
    const request=slot.start(current,candidate=>{
      if(candidate.confirm) throw Error("Invalid split receipt.");
      host.commit(candidate.patch);
      host.log("result",candidate.message);
    },"preview","ExactSplitThickness");
    try {
      const {prepareExactSplit,stageExactSplit}=await import("./exactSplit");
      if(!request.live()){request.dismiss();return;}
      const ids={lowerShellId:uid("body"),upperShellId:uid("body")};
      plan=prepareExactSplit(registry,start,ids,z);
      if(!plan) throw Error(usage+" Cut strictly inside the local thickness.");
      const {splitThickness}=await import("./prismPilot");
      if(!request.live()){request.dismiss();return;}
      const parts=await splitThickness(plan.body,z,ids,plan.source.layer);
      const live=scope();
      if(!live || !request.live()){request.dismiss();return;}
      const patch=stageExactSplit(plan,registry,live,parts);
      if(!patch) throw Error("Inconsistent split pair. Nothing changed.");
      const volume=(v:number)=>Number(v.toPrecision(12));
      request.ready({patch,origins:patch.exactRegistry.origins,
        message:`ExactSplitThickness · ${z} m from local base · ${volume(parts.lower.owner.volume)} + ${volume(parts.upper.owner.volume)} m³`});
    } catch(error) {
      if(request.dismiss()) host.log("error","ExactSplitThickness: "+(error instanceof Error?error.message:String(error)));
    }
  }

  async function beginMove(host:Host) {
    if (slot.isSubmitting()) return;
    const start=host.read();
    if (start.registry?.scope!=="mixed") return;
    const wrapped:Host={...host,read:()=>{
      const next=host.read();
      return next.cplane===start.cplane ? next : {...next,busy:true};
    }};
    let plan:ReturnType<typeof prepare>;
    // This string declares only preview intent for preflight. It is never solved.
    try { plan=prepare("ExactMove 1 0 0 Preview","exactmove",wrapped,true); }
    catch { return host.log("error","Move: select one visible, unlocked whole exact solid."); }
    if (!plan.owner) return;
    const request=slot.start(plan.current,()=>{},"preview","Move");
    const first=startInteractiveSession("Move",{},[plan.owner.shellId]);
    const base=await request.point(first);
    if (!base || !request.live()) {request.dismiss();return;}
    const target=await request.point({...first,pickedPoints:[base]});
    if (!target || !request.live()) {request.dismiss();return;}
    const delta=target.map((n,i)=>n-base[i]!);
    if (!delta.every(n=>Number.isFinite(n)&&Math.abs(n)<1e21)) {request.dismiss();return;}
    const finite=delta.map(n=>n.toFixed(12));
    if (finite.every(n=>Number(n)===0)) {request.dismiss();return;}
    request.dismiss();
    if (!plan.current()) return;
    await run("ExactMove "+finite.join(" ")+" Preview","ExactMove",wrapped,true);
  }

  function dispatch(text:string, host:Host) {
    const token=text.split(/\s+/,1)[0]!;
    // A read must never discard a preview just to obtain its selection.
    if (__EXACT_STEP__ && /^exactexportstep$/i.test(token)) return exportExactStep(text,host,slot);
    if (!/^(save|saveas|saveproject|saveacopy)$/i.test(token)) slot.cancel();
    if (host.wall && /^_?makehole$/i.test(text))
      return Promise.resolve(previewWallHole(slot,host.wall,host.log));
    if (__CANONICAL_KERNEL__ && /^exactopenrect$/i.test(token)) return openRect(text,host);
    if (__CANONICAL_KERNEL__ && /^exactsplitthickness$/i.test(token)) return split(text,host);
    if (/^exact(box|move|resize|extrude)$/i.test(token)) return run(text,token,host);
  }
  function wallCut(wall:WallHost,log:Host["log"]) {
    return prepareWallCut(slot,wall,log);
  }
  return {dispatch,beginMove,beginNormal,wallCut,confirm:slot.confirm,cancel:slot.cancel,isSubmitting:slot.isSubmitting,invalidate(){slot.invalidate();runtime?.invalidate();},
    dispose(){slot.cancel();runtime?.dispose();}};
}

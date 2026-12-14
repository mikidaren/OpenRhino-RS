import { isTauriRuntime } from "../../api/bridge";
import { translatable, moveUsage } from "./canonicalArchive";
import type { CurveData, RhinoOptionsState, SubObjectSelection, TriMeshData } from "../../types/blueprint";
import type { LayerState } from "../types";
import { uid } from "../sceneHelpers";
import type { ExactDocumentRegistry } from "./exactDocument";
import { exactTargets } from "./exactTargets";

type Stage = ReturnType<ReturnType<typeof exactTargets>["stage"]> & {
  selectedMeshIds:string[]; selectedCurveIds:string[]; sceneCurves?:CurveData[];
};
type Candidate = {message:string; origins?:ExactDocumentRegistry["origins"]} & (
  {patch:Stage; confirm?:never} | {patch:Pick<Stage,"sceneMeshes">; confirm:()=>void}
);
type Ticket = { release?:()=>void; label:string; current: () => boolean; publish: (value: Candidate) => void };
export type Display = {ticket: Ticket; candidate?: Candidate; confirming?: boolean} | null;

// The ticket owns both the pending worker request and the single use of
// its result. Never look up today's candidate in a stale button callback.
export function previewSlot(show:(display:Display)=>void) {
  let active:Display=null;
  function cancel(ticket=active?.ticket) {
    if(!active || ticket!==active.ticket) return false;
    active=null;
    ticket?.release?.();
    show(null);
    return true;
  }
  function invalidate() {
    if(active && !active.ticket.current()) cancel();
  }
  // Direct commands and previews compete for the same exact document.
  // Reserve before importing the kernel, even if there is no panel to show.
  function start(current:Ticket["current"],publish:Ticket["publish"],delivery:"direct"|"preview"="preview",label="ExactResize",release?:()=>void) {
    active?.ticket.release?.();
    const ticket={current,publish,label,release};
    active={ticket};
    show(delivery==="preview" ? active : null);
    return {
      live:()=>active?.ticket===ticket && current(),
      dismiss:()=>cancel(ticket),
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
      show(active);
      result.confirm();
      return;
    }
    cancel(ticket);
    if(ticket.current()) ticket.publish(result);
  }
  return {start,cancel,confirm,invalidate};
}

export type ExactScope = {
  session:object; revision:number; registry:ExactDocumentRegistry|null;
  meshes:TriMeshData[]; curves:CurveData[]; layers:LayerState[]; activeLayer:string;
  selection:string[]; curveSelection:string[]; face:SubObjectSelection|null;
  pick?:{current:()=>boolean}; mode:RhinoOptionsState["modelingAids"]["pushPullMode"];
  hidden:string[]; locked:string[]; deleted:string[]; hiddenCurves:string[]; lockedCurves:string[];
  busy:boolean; mixed:boolean; extras:boolean;
};
export type Host = {
  read:()=>ExactScope;
  commit:(patch:Stage)=>void;
  log:(kind:"error"|"result",message:string)=>void;
};

function prepare(text:string, op:string, host:Host) {
  const start=host.read();
  const {registry,meshes,selection,curveSelection,face,pick,session,revision,mode}=start;
  const move=op==="exactmove", resize=op==="exactresize", extrude=op==="exactextrude";
  const preview=(move || resize) && /\s+preview$/i.test(text);
  const count=/\s+holes$/i.test(text) ? 3 : /\s+hole$/i.test(text) ? 2 : 1;
  const profiles=extrude ? start.curves.slice(0,count) : [];
  const targets=exactTargets(registry,meshes,move ? selection[0] : resize ? face?.meshId : undefined);
  const owner=targets.owner ?? null;
  const layer=targets.source?.layer ?? profiles[0]?.layer ?? start.activeLayer;
  if (registry && !move && !resize && (registry.size!==1 || extrude || !/\sOrigin=/i.test(text)))
    throw Error("Only a second placed box is supported: ExactBox 4 3 2 Origin=15,0,0 Yaw=0");

  // Validate once before rendering anything. Later invalidation is silent:
  // it belongs to an older request, not to the command now in the input.
  function eligible(s:ExactScope) {
    if (!targets.eligible || s.busy || s.session!==session || s.revision!==revision ||
        s.mode!==mode || s.registry!==registry || s.meshes!==meshes ||
        !s.layers.some(l=>l.name===layer && !l.layerLocked && !l.layerHidden)) return false;
    if (owner && (s.locked.includes(owner.shellId) || s.hidden.includes(owner.shellId) ||
        s.deleted.includes(owner.shellId))) return false;
    if (extrude) return !s.extras && !s.selection.length && profiles.length===count &&
      s.curves.length===count && s.curveSelection===curveSelection && profiles.every((curve,i)=>!!curve.id &&
        curve===s.curves[i] && (curve.layer ?? s.activeLayer)===layer &&
        curveSelection.includes(curve.id) && !s.hiddenCurves.includes(curve.id) && !s.lockedCurves.includes(curve.id)) &&
      curveSelection.length===count;
    if (s.curves.length || s.curveSelection.length) return false;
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
    if (extrude) throw Error(count===3 ? "Select three closed XY polylines on one unlocked layer → ExactExtrude 0.2 Holes (m)" :
      count===2 ? "Select two closed XY polylines on one unlocked layer → ExactExtrude 0.2 Hole (m)" :
      "Select one closed XY polyline on an unlocked layer → ExactExtrude 3 (m)");
    throw Error("Use an empty scene and an unlocked layer without a selection.");
  }
  return {targets,owner,face,profiles,layer,move,preview,extrude,current:()=>eligible(host.read())};
}

type Solver = typeof import("./prismPilot").exactCommand;
const loadSolver = async () => (await import("./prismPilot")).exactCommand;

export function createExactRequests(show:(display:Display)=>void, load:()=>Promise<Solver>=loadSolver) {
  const slot=previewSlot(show);
  let runtime:import("./resizeLease").ResizeRuntime|undefined;

  async function run(text:string, token:string, host:Host) {
    const report=(error:unknown)=>host.log("error",token+": "+(error instanceof Error ? error.message : String(error)));
    let plan:ReturnType<typeof prepare>;
    try { plan=prepare(text,token.toLowerCase(),host); }
    catch(error) { report(error); return; }
    const {current,move,preview,extrude,layer,owner,face,profiles,targets}=plan;
    let lease:ReturnType<import("./resizeLease").ResizeRuntime["start"]>|undefined;
    const request=slot.start(current, candidate=>{
      if (candidate.confirm) throw Error("A resize lease requires confirmation.");
      host.commit(candidate.patch);
      host.log("result",candidate.message);
    },preview ? "preview" : "direct",move ? "ExactMove" : "ExactResize",()=>lease?.close());
    try {
      const command=preview ? text.replace(/\s+preview$/i,"") : text;
      if (__CANONICAL_HANDLES__ && preview && !move && owner?.archive.version==="canonical" && !isTauriRuntime()) {
        const {ResizeRuntime}=await import("./resizeLease");
        if(!request.live()) {request.dismiss();return;}
        runtime ??= new ResizeRuntime();
        const session=lease=runtime.start(command,host,request.live);
        const display=await session.preview();
        request.ready({...display,confirm:()=>{
          void session.confirm().then(()=>{
            request.dismiss();
            host.log("result",display.message);
          },error=>{if(request.dismiss()) report(error);});
        }});
        return;
      }
      const solve=await load();
      if (!request.live()) {request.dismiss(); return;}
      const result=await solve(command,layer,uid("body"),owner,face,request.live,profiles);
      if (!request.live()) {request.dismiss(); return;}
      const staged=targets.stage(result);
      // The panel projects the very same patch handed to the host on Confirm.
      request.ready({
        message:result.message, origins:move ? staged.exactRegistry.origins : undefined,
        patch:{...staged,selectedMeshIds:[],selectedCurveIds:[],...(extrude ? {sceneCurves:[]} : {})},
      });
    } catch(error) {
      if (request.dismiss()) report(error);
    }
  }

  function dispatch(text:string, host:Host) {
    const token=text.split(/\s+/,1)[0]!;
    if (!/^(save|saveas|saveproject|saveacopy)$/i.test(token)) slot.cancel();
    if (/^exact(box|move|resize|extrude)$/i.test(token)) return run(text,token,host);
  }
  return {dispatch,confirm:slot.confirm,cancel:slot.cancel,invalidate(){slot.invalidate();runtime?.invalidate();},
    dispose(){slot.cancel();runtime?.dispose();}};
}

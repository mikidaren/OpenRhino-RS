import { useLayoutEffect, useMemo, useState } from "react";
import { stopViewportToolKeys } from "../../components/stopViewportToolKeys";
import type { CPlaneState } from "../../viewport/cplane";
import type { CurveData, RhinoOptionsState, SubObjectSelection, TriMeshData } from "../../types/blueprint";
import type { DocSnapshot, LayerState } from "../types";
import type { ExactDocumentRegistry } from "./exactDocument";
import { prepareWallCut, previewWallHole, type WallHost } from "./wallHole";


type Candidate = {
  message:string;
  patch:{sceneMeshes:TriMeshData[]};
  confirm?:()=>void | Promise<void>;
};
type Ticket = { release?:()=>void; label:string; current: () => boolean; publish: (value: Candidate) => void };
export type Display = {dragMeshes?:TriMeshData[];ticket: Ticket; candidate?: Candidate; confirming?: boolean} | null;

// The ticket owns both the pending worker request and the single use of
// its result. Never look up today's candidate in a stale button callback.
export function previewSlot(show:(display:Display)=>void) {
  let active:Display=null;
  // Rendering/dismissing a panel is not a document commit acknowledgement.
  const submitting=new Set<Ticket>();
  function cancel(ticket=active?.ticket, onlyLabel?:string) {
    if(!active || ticket!==active.ticket || (onlyLabel !== undefined && ticket.label !== onlyLabel)) return false;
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
  function start(current:Ticket["current"],publish:Ticket["publish"],delivery:"direct"|"preview"|"drag"="preview",label="MakeHole",release?:()=>void) {
    active?.ticket.release?.();
    const ticket={current,publish,label,release};
    active={ticket};
    show(delivery==="preview" ? active : null);
    return {
      live:()=>active?.ticket===ticket && current(),
      dismiss:()=>cancel(ticket),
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
type PreviewHost = {
  wall?:WallHost;
  log:(kind:"error"|"result",message:string)=>void;
};

/** Retired aliases never fall through into an ordinary mesh command. */
export function legacyExactAuthoringNotice(token:string):string|undefined {
  const suffix=" No geometry changed.";
  switch(token.replace(/^[_!-]+/,"").toLowerCase()) {
    case "exactbox": return "ExactBox was retired. Use Box in a v2 exact document, with explicit dimensions or viewport points."+suffix;
    case "exactmove": return "ExactMove was retired. Use Move in a v2 exact document."+suffix;
    case "exactextrude": return "ExactExtrude was retired. Select a supported v2 exact profile and use ExtrudeContour."+suffix;
    case "exactresize": return "ExactResize: legacy exact solids are read-only. Use PushPull or OffsetFace in a v2 exact document."+suffix;
    case "exactopenrect": return "ExactOpenRect was retired. Use BooleanDifference with a compatible Rust cutter, or CutOpening for a supported curved wall."+suffix;
    case "exactsplitthickness": return "ExactSplitThickness was retired. Select a Rust solid and use Split Point=x,y,z Normal=x,y,z in world coordinates."+suffix;
    default: return undefined;
  }
}

export function createWallPreviewRequests(show:(display:Display)=>void) {
  const slot=previewSlot(show);
  function dispatch(text:string, host:PreviewHost) {
    const token=text.split(/\s+/,1)[0]!;
    // A read must never discard a preview just to obtain its selection.
    if (!/^(save|saveas|saveproject|saveacopy)$/i.test(token)) slot.cancel();
    if (host.wall && /^_?makehole$/i.test(text))
      return Promise.resolve(previewWallHole(slot,host.wall,host.log));
    const notice=legacyExactAuthoringNotice(token);
    if (notice) {
      host.log("error",notice);
      return Promise.resolve();
    }
  }
  function wallCut(wall:WallHost,log:PreviewHost["log"]) {
    return prepareWallCut(slot,wall,log);
  }
  return {dispatch,wallCut,confirm:slot.confirm,cancel:slot.cancel,isSubmitting:slot.isSubmitting,invalidate(){slot.invalidate();},
    dispose(){slot.cancel();}};
}

export function renderWallPreviewPanel(display:Display, slot:Pick<ReturnType<typeof previewSlot>,"confirm"|"cancel">, zh:boolean) {
  return display && !display.dragMeshes && (
    <div role="group" aria-label={display.ticket.label} onKeyDown={stopViewportToolKeys}
      data-exact-preview={display.confirming ? "confirming" : display.candidate ? "ready" : "pending"}
      style={{position:"absolute",zIndex:24,top:38,left:"50%",transform:"translateX(-50%)",
        display:"flex",gap:8,alignItems:"center",padding:"6px 10px",maxWidth:"94%",width:"max-content",
        background:"var(--surface, #f8fafc)",border:"1px solid #8896a4",borderRadius:6}}>
      <span>{display.confirming ? (zh?"正在确认…":"Confirming…") : display.candidate
        ? (zh?"预览 · ":"Preview · ")+display.candidate.message
        : zh?"正在计算墙体开洞预览…":"Computing wall opening preview…"}</span>
      <button type="button" disabled={!display.candidate || display.confirming} onClick={()=>slot.confirm(display.ticket)}>
        {zh?"确认":"Confirm"}</button>
      <button type="button" disabled={display.confirming} onClick={()=>slot.cancel(display.ticket)}>{zh?"取消":"Cancel"}</button>
    </div>
  );
}

export function useWallPreview(zh:boolean) {
  const [display,show]=useState<Display>(null);
  const slot=useMemo(()=>createWallPreviewRequests(show),[]);
  useLayoutEffect(()=>slot.invalidate());
  useLayoutEffect(()=>()=>slot.dispose(),[slot]);
  return {panel:renderWallPreviewPanel(display,slot,zh),preview:display?.dragMeshes ?? display?.candidate?.patch.sceneMeshes,
    wallCut:slot.wallCut,active:!!display && !display.dragMeshes,dispatch:slot.dispatch,cancel:slot.cancel,isSubmitting:slot.isSubmitting};
}

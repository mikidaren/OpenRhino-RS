import { useLayoutEffect, useMemo, useState } from "react";
import { stopViewportToolKeys } from "../../components/stopViewportToolKeys";
import type { exactCommand } from "./prismPilot";

import type { ExactDocumentRegistry } from "./exactDocument";

type Candidate = Awaited<ReturnType<typeof exactCommand>>;
type Ticket = { label:string; current: () => boolean; publish: (value: Candidate) => void };
type Display = {ticket: Ticket; origins?: ExactDocumentRegistry["origins"]; candidate?: Candidate; meshes?: Candidate["mesh"][]} | null;

// The ticket owns both the pending worker request and the single use of
// its result. Never look up today's candidate in a stale button callback.
export function previewSlot(show:(display:Display)=>void) {
  let active:Display=null;
  function cancel(ticket=active?.ticket) {
    if(!active || ticket!==active.ticket) return false;
    active=null;
    show(null);
    return true;
  }
  function invalidate() {
    if(active && !active.ticket.current()) cancel();
  }
  // Direct commands and previews compete for the same exact document.
  // Reserve before importing the kernel, even if there is no panel to show.
  function start(current:Ticket["current"],publish:Ticket["publish"],delivery:"direct"|"preview"="preview",label="ExactResize") {
    const ticket={current,publish,label};
    active={ticket};
    show(delivery==="preview" ? active : null);
    return {
      live:()=>active?.ticket===ticket && current(),
      dismiss:()=>cancel(ticket),
      ready(value:Candidate,origins?:ExactDocumentRegistry["origins"]) {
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
        active={ticket,candidate:value,origins,meshes:[value.mesh]};
        show(active);
      },
    };
  }
  function confirm(ticket:Ticket) {
    if(active?.ticket!==ticket || !active.candidate) return;
    const result=active.candidate;
    cancel(ticket);
    if(ticket.current()) ticket.publish(result);
  }
  return {start,cancel,confirm,invalidate};
}

export function useExactPreview(zh:boolean) {
  const [display,show]=useState<Display>(null);
  const slot=useMemo(()=>previewSlot(show),[]);
  useLayoutEffect(()=>slot.invalidate());
  useLayoutEffect(()=>()=>{slot.cancel();},[slot]);
  const panel=display && (
    <div role="group" aria-label={display.ticket.label} onKeyDown={stopViewportToolKeys}
      data-exact-preview={display.candidate ? "ready" : "pending"}
      style={{position:"absolute",zIndex:24,top:38,left:"50%",transform:"translateX(-50%)",
        display:"flex",gap:8,alignItems:"center",padding:"6px 10px",maxWidth:"94%",width:"max-content",
        background:"var(--surface, #f8fafc)",color:"var(--text, #172030)",border:"1px solid #8896a4",borderRadius:6}}>
      <span>{display.candidate
        ? (zh?"预览 · ":"Preview · ")+display.candidate.message
        : zh?"正在计算精确预览…":"Computing exact preview…"}</span>
      <button type="button" disabled={!display.candidate} onClick={()=>slot.confirm(display.ticket)}>
        {zh?"确认":"Confirm"}</button>
      <button type="button" onClick={()=>slot.cancel(display.ticket)}>{zh?"取消":"Cancel"}</button>
    </div>
  );
  return {panel,origins:display?.origins,preview:display?.meshes,active:!!display,start:slot.start,cancel:slot.cancel};
}

import { useLayoutEffect, useMemo, useState } from "react";
import { stopViewportToolKeys } from "../../components/stopViewportToolKeys";
import { createExactRequests, type Display } from "./exactRequest";

export function useExactPreview(zh:boolean) {
  const [display,show]=useState<Display>(null);
  const slot=useMemo(()=>createExactRequests(show),[]);
  useLayoutEffect(()=>slot.invalidate());
  useLayoutEffect(()=>()=>{slot.dispose();},[slot]);
  const rectangle=display?.ticket.label==="ExactExtrude Rect";
  useLayoutEffect(()=>{
    if(!rectangle) return;
    const cancel=()=>slot.cancel();
    window.addEventListener("pagehide",cancel);
    return ()=>window.removeEventListener("pagehide",cancel);
  },[rectangle,slot]);
  const drawing=display?.drawing;
  const moving=display?.ticket.label==="Move";
  const panel=display && !display.dragMeshes && (
    <div role="group" aria-label={display.ticket.label} onKeyDown={stopViewportToolKeys}
      data-exact-preview={drawing ? "drawing" : display.confirming ? "confirming" : display.candidate ? "ready" : "pending"}
      style={{position:"absolute",zIndex:24,top:38,left:"50%",transform:"translateX(-50%)",
        display:"flex",gap:8,alignItems:"center",padding:"6px 10px",maxWidth:"94%",width:"max-content",
        background:"var(--surface, #f8fafc)",color:"var(--text, #172030)",border:"1px solid #8896a4",borderRadius:6}}>
      <span>{drawing && moving ? (drawing.session.pickedPoints.length
        ? zh?"点选移动目标点":"Pick the point to move to"
        : zh?"点选移动基点":"Pick the point to move from") : drawing ? (drawing.session.pickedPoints.length
        ? zh?"点选矩形对角":"Pick opposite corner"
        : zh?"点选矩形第一角":"Pick first corner") : display.confirming ? (zh?"正在确认…":"Confirming…") : display.candidate
        ? (zh?"预览 · ":"Preview · ")+display.candidate.message
        : zh?"正在计算精确预览…":"Computing exact preview…"}</span>
      {rectangle && <span>{zh?"保存不含待确认的矩形":"Save excludes the unconfirmed rectangle"}</span>}
      <button type="button" disabled={!display.candidate || display.confirming} onClick={()=>slot.confirm(display.ticket)}>
        {zh?"确认":"Confirm"}</button>
      <button type="button" disabled={display.confirming} onClick={()=>slot.cancel(display.ticket)}>{zh?"取消":"Cancel"}</button>
    </div>
  );
  return {panel,drawing,origins:display?.candidate?.origins,preview:display?.dragMeshes ?? display?.candidate?.patch.sceneMeshes,
    wallCut:slot.wallCut,beginMove:slot.beginMove,beginNormal:slot.beginNormal,active:!!display && !display.dragMeshes,dispatch:slot.dispatch,cancel:slot.cancel,isSubmitting:slot.isSubmitting};
}

import { useCallback, useEffect, useLayoutEffect, useRef } from "react";
import type { ViewportContextCommand, ViewportContextPosition } from "../viewport/viewportContext";
import { OBJECT_CONTEXT_COMMANDS, VIEW_CONTEXT_COMMANDS } from "../viewport/contextTarget";

const labels: Record<ViewportContextCommand, [string, string]> = {
  Group: ["Make Group", "创建群组"],
  Ungroup: ["Ungroup", "解组"],
  Hide: ["Hide", "隐藏"],
  Lock: ["Lock", "锁定"],
  Delete: ["Erase", "删除"],
  Show: ["Unhide all", "取消隐藏全部"],
  ZoomExtents: ["Zoom extents", "缩放至全图"],
  UndoView: ["Previous view preset", "上一个视图预设"],
  ZoomSelected: ["Zoom selected", "缩放至所选"],
  SelNone: ["Deselect all", "取消选择"],
};

export default function ViewportContextMenu({position, selected, zh, close, run}: {
  position:ViewportContextPosition; selected:boolean; zh:boolean;
  close:()=>void; run:(command:ViewportContextCommand)=>void;
}) {
  const root=useRef<HTMLDivElement>(null);
  const returnCanvas=useRef<HTMLCanvasElement|null>(null);
  useLayoutEffect(()=>{
    const previous=document.activeElement;
    if (previous instanceof HTMLCanvasElement && previous.dataset.modelViewport === "true") {
      returnCanvas.current=previous;
    }
    root.current?.querySelector<HTMLButtonElement>("button")?.focus({preventScroll:true});
  },[]);
  const restoreViewportFocus=useCallback(()=>{
    const active=document.activeElement;
    const ownsFocus=root.current?.contains(active);
    if (position.focusInvoker && (ownsFocus || active === document.body)) {
      position.focusInvoker();
    } else {
      const canvas=returnCanvas.current;
      if (canvas?.isConnected && ownsFocus) canvas.focus({preventScroll:true});
    }
  },[position.focusInvoker]);
  useEffect(()=>{
    const outside=(event:PointerEvent)=>{
      if (event.target instanceof Node && !root.current?.contains(event.target)) close();
    };
    const escape=(event:KeyboardEvent)=>{
      if (event.key!=="Escape" || event.isComposing) return;
      const active=document.activeElement;
      if (active !== document.body && !root.current?.contains(active)) {
        // A separately focused widget handles its own Escape.
        close();
        return;
      }
      event.preventDefault(); event.stopPropagation(); restoreViewportFocus(); close();
    };
    document.addEventListener("pointerdown",outside,true);
    document.addEventListener("keydown",escape,true);
    window.addEventListener("blur",close);
    return ()=>{
      document.removeEventListener("pointerdown",outside,true);
      document.removeEventListener("keydown",escape,true);
      window.removeEventListener("blur",close);
    };
  },[close,restoreViewportFocus]);

  const choices = selected ? OBJECT_CONTEXT_COMMANDS : VIEW_CONTEXT_COMMANDS;
  return <div role="menu" tabIndex={-1} ref={root} aria-label={zh ? "视口操作" : "Viewport actions"}
    onContextMenu={e=>e.preventDefault()}
    onKeyDown={e=>{
      e.stopPropagation();
      if (e.key==="Tab") { close(); return; }
      if (!["ArrowDown","ArrowUp","Home","End"].includes(e.key)) return;
      e.preventDefault();
      const buttons=Array.from(e.currentTarget.querySelectorAll("button"));
      const i=buttons.findIndex(b=>b===document.activeElement);
      const n=buttons.length;
      buttons[e.key==="Home"?0:e.key==="End"?n-1:(i+(e.key==="ArrowDown"?1:-1)+n)%n]?.focus();
    }}
    style={{position:"fixed", zIndex:82, left:Math.max(8,Math.min(position.x,window.innerWidth-228)),
      top:Math.max(8,Math.min(position.y,window.innerHeight-(choices.length*38+20))),width:216,padding:5,
      border:"1px solid var(--line-strong)",borderRadius:9,background:"var(--bg-2)",boxShadow:"0 8px 24px #0006"}}>
    {choices.map(command=><button key={command} role="menuitem" type="button"
      onClick={()=>{restoreViewportFocus();close();run(command);}}
      style={{display:"block",width:"100%",padding:"9px 12px",textAlign:"left",fontSize:13,
        color:"var(--text-0)",border:"none",borderRadius:5,background:"transparent"}}
      onMouseEnter={e=>{e.currentTarget.style.background="var(--accent-soft)";}}
      onMouseLeave={e=>{e.currentTarget.style.background="transparent";}}>
      {labels[command][zh?1:0]}
    </button>)}
  </div>;
}

import { useEffect, useRef } from "react";
import type { ViewportContextCommand, ViewportContextPosition } from "../viewport/viewportContext";

const labels: Record<ViewportContextCommand,[string,string]> = {
  ZoomExtents:["Zoom extents","缩放至全图"],
  UndoView:["Previous view preset","上一个视图预设"],
  ZoomSelected:["Zoom selected","缩放至所选"],
  SelNone:["Deselect all","取消选择"],
};

export default function ViewportContextMenu({position, selected, zh, close, run}: {
  position:ViewportContextPosition; selected:boolean; zh:boolean;
  close:()=>void; run:(command:ViewportContextCommand)=>void;
}) {
  const root=useRef<HTMLDivElement>(null);
  useEffect(()=>{
    const outside=(event:PointerEvent)=>{
      if (event.target instanceof Node && !root.current?.contains(event.target)) close();
    };
    const escape=(event:KeyboardEvent)=>{
      if (event.key!=="Escape" || event.isComposing) return;
      event.preventDefault(); event.stopPropagation(); close();
    };
    document.addEventListener("pointerdown",outside,true);
    document.addEventListener("keydown",escape,true);
    window.addEventListener("blur",close);
    return ()=>{
      document.removeEventListener("pointerdown",outside,true);
      document.removeEventListener("keydown",escape,true);
      window.removeEventListener("blur",close);
    };
  },[close]);

  const choices:ViewportContextCommand[]=selected ? ["ZoomSelected","SelNone"] : ["ZoomExtents","UndoView"];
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
      top:Math.max(8,Math.min(position.y,window.innerHeight-104)),width:216,padding:5,
      border:"1px solid var(--line-strong)",borderRadius:9,background:"var(--bg-2)",boxShadow:"0 8px 24px #0006"}}>
    {choices.map((command,i)=><button key={command} role="menuitem" type="button" autoFocus={i===0}
      onClick={()=>{close();run(command);}}
      style={{display:"block",width:"100%",padding:"9px 12px",textAlign:"left",fontSize:13,
        color:"var(--text-0)",border:"none",borderRadius:5,background:"transparent"}}
      onMouseEnter={e=>{e.currentTarget.style.background="var(--accent-soft)";}}
      onMouseLeave={e=>{e.currentTarget.style.background="transparent";}}>
      {labels[command][zh?1:0]}
    </button>)}
  </div>;
}

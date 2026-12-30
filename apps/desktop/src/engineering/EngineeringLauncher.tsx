import {lazy,Suspense,useEffect,useRef,useState} from "react";
import type {EngineeringLauncherProps} from "./engineeringTypes";
import "./engineering.css";

const EngineeringWorkbench=lazy(()=>import("./EngineeringWorkbench"));
/** The drawer is lazy and never requests native data before open. Closing the
 * drawer does not close a live CAD document or publish a private branch. */
export function EngineeringLauncher(props:EngineeringLauncherProps){
  const [open,setOpen]=useState(false),[opened,setOpened]=useState(false),trigger=useRef<HTMLButtonElement>(null);
  const zh=props.language==="zh-CN";
  const close=()=>{setOpen(false);requestAnimationFrame(()=>trigger.current?.focus());};
  useEffect(()=>{
    if(!open)return;
    const key=(e:KeyboardEvent)=>{
      // Only escape inside the actual drawer. CAD shortcuts remain owned by
      // the viewport and no global document Escape silently closes a stage.
      if(e.key==="Escape"&&(e.target as HTMLElement|null)?.closest(".engineering-drawer")){
        e.preventDefault(); e.stopPropagation();close();
      }
    };
    window.addEventListener("keydown",key,true);
    return()=>window.removeEventListener("keydown",key,true);
  },[open]);
  return <>
    <button ref={trigger} className="engineering-launcher" type="button" aria-expanded={open}
      aria-controls="engineering-workbench" onClick={()=>open?close():(setOpened(true),setOpen(true))}
      title={zh?"工程协同":"Engineering collaboration"}>
      {zh?"工程协同":"Engineering"}
    </button>
    {opened&&<Suspense fallback={open?<aside id="engineering-workbench" className="engineering-drawer" aria-live="polite">
      <span>{zh?"正在打开工程协同…":"Opening engineering workbench…"}</span>
      <button type="button" onClick={close}>{zh?"关闭":"Close"}</button>
    </aside>:null}>
      <EngineeringWorkbench {...props} open={open} onClose={close}/>
    </Suspense>}
  </>;
}

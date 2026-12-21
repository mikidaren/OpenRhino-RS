import {useEffect,useId,useRef,useState,type KeyboardEvent} from "react";
import {createPortal} from "react-dom";
import {Layers} from "lucide-react";
import {t,type AppLanguage} from "../i18n/index";

export type RhinoStatusLayer=Readonly<{name:string;visible?:boolean;locked?:boolean}>;
type Props={
  activeLayer:string;language:AppLanguage;layers?:readonly RhinoStatusLayer[];
  onSelectActiveLayer?:(name:string)=>void;onOpenLayers?:()=>void;
};
export function availableStatusLayers(layers:readonly RhinoStatusLayer[]|undefined):string[]{
  return [...new Set((layers??[]).filter(layer=>layer.visible!==false&&!layer.locked&&layer.name.trim()).map(layer=>layer.name))];
}
export function nextStatusLayerFocus(key:string,current:number,count:number):number|undefined {
  if(!count)return;
  if(key==="Home")return 0;
  if(key==="End")return count-1;
  if(key==="ArrowUp")return current<=0?count-1:current-1;
  if(key==="ArrowDown")return (current+1)%count;
}
type Position={left:number;bottom:number;width:number;maxHeight:number;initial:"active"|"first"|"last"};

export function RhinoStatusLayerMenu({activeLayer,language,layers,onSelectActiveLayer,onOpenLayers}:Props){
  const names=availableStatusLayers(layers);
  const canChoose=!!(onSelectActiveLayer&&names.length);
  const [anchor,setAnchor]=useState<Position|null>(null),open=!!anchor&&canChoose;
  const trigger=useRef<HTMLButtonElement>(null),menu=useRef<HTMLDivElement>(null);
  const menuId=useId();
  const label=t(language,"status.activeLayer")+(language==="zh-CN"?"：":": ")+activeLayer;
  const title=[label,canChoose?t(language,"status.switchLayerHint"):"",onOpenLayers?t(language,"status.openLayersHint"):""].filter(Boolean).join(" · ");
  const close=(restoreFocus=false)=>{
    setAnchor(null);
    if(restoreFocus)trigger.current?.focus({preventScroll:true});
  };
  const show=(initial:Position["initial"])=>{
    const button=trigger.current,win=button?.ownerDocument.defaultView;
    if(!canChoose||!button||!win)return;
    const rect=button.getBoundingClientRect();
    const width=Math.min(Math.max(196,rect.width),win.innerWidth-8);
    setAnchor({left:Math.max(4,Math.min(rect.left,win.innerWidth-width-4)),bottom:win.innerHeight-rect.top+1,
      width,maxHeight:Math.max(0,rect.top-8),initial});
  };
  const openPanel=()=>{
    if(!onOpenLayers)return;
    close(open);onOpenLayers();
  };
  useEffect(()=>{
    if(anchor&&!canChoose)setAnchor(null);
  },[anchor,canChoose]);
  useEffect(()=>{
    const panel=menu.current,button=trigger.current;
    if(!open||!anchor||!panel||!button)return;
    const doc=button.ownerDocument,win=doc.defaultView;
    const items=Array.from(panel.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]'));
    const focused=anchor.initial==="last"?items[items.length-1]:anchor.initial==="first"?items[0]:
      items.find(item=>item.getAttribute("aria-checked")==="true")??items[0];
    focused?.focus();
    const outside=(event:Event)=>{
      if(event.target instanceof Node&&!panel.contains(event.target)&&!button.contains(event.target))setAnchor(null);
    };
    const resized=()=>{setAnchor(null);if(panel.contains(doc.activeElement))button.focus({preventScroll:true});};
    doc.addEventListener("pointerdown",outside,true);
    doc.addEventListener("focusin",outside);
    win?.addEventListener("resize",resized);
    return ()=>{
      doc.removeEventListener("pointerdown",outside,true);
      doc.removeEventListener("focusin",outside);
      win?.removeEventListener("resize",resized);
    };
  },[open,anchor]);

  const onMenuKey=(event:KeyboardEvent<HTMLDivElement>)=>{
    if(event.nativeEvent.isComposing||event.ctrlKey||event.altKey||event.metaKey)return;
    const items=Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('[role="menuitemradio"]'));
    const next=nextStatusLayerFocus(event.key,items.indexOf(event.currentTarget.ownerDocument.activeElement as HTMLButtonElement),items.length);
    if(next!==undefined){
      event.preventDefault();event.stopPropagation();items[next]?.focus();
    }else if(event.key==="Escape"){
      event.preventDefault();event.stopPropagation();close(true);
    }else if(event.key==="Tab"){
      event.stopPropagation();close(true);
    }else if(event.key==="Enter"||event.key===" "){
      event.stopPropagation(); // Native button activation; don't repeat a modeling command.
    }
  };
  const content=<><Layers size={11} className="rhino-layer-pill__icon" aria-hidden="true"/>
    <span className="rhino-layer-pill__name">{activeLayer}</span></>;
  if(!canChoose&&!onOpenLayers)return <span className="rhino-layer-pill" data-testid="rhino-status-layer" title={label}>{content}</span>;

  const doc=trigger.current?.ownerDocument;
  return <>
    <button ref={trigger} type="button" className="rhino-layer-pill" data-testid="rhino-status-layer" title={title} aria-label={label}
      aria-haspopup={canChoose?"menu":undefined} aria-expanded={canChoose?open:undefined} aria-controls={open?menuId:undefined}
      onClick={()=>open?close():show("active")}
      onContextMenu={event=>{
        if(!onOpenLayers)return;
        event.preventDefault();event.stopPropagation();openPanel();
      }}
      onKeyDown={event=>{
        if(event.nativeEvent.isComposing||event.ctrlKey||event.altKey||event.metaKey)return;
        if((event.key==="ContextMenu"||(event.shiftKey&&event.key==="F10"))&&onOpenLayers){
          event.preventDefault();event.stopPropagation();openPanel();
        }else if(canChoose&&(event.key==="ArrowDown"||event.key==="ArrowUp")){
          event.preventDefault();event.stopPropagation();show(event.key==="ArrowUp"?"last":"first");
        }else if(open&&event.key==="Escape"){
          event.preventDefault();event.stopPropagation();close(true);
        }else if(event.key==="Enter"||event.key===" "){
          event.stopPropagation();
        }
      }}>{content}</button>
    {open&&anchor&&doc&&createPortal(<div ref={menu} id={menuId} className="rhino-menu__dropdown"
      style={{position:"fixed",top:"auto",bottom:anchor.bottom,left:anchor.left,width:anchor.width,minWidth:0,
        boxSizing:"border-box",maxHeight:anchor.maxHeight}}
      role="menu" aria-label={t(language,"status.switchLayer")} onKeyDown={onMenuKey}>
      {names.map(name=><button key={name} className="rhino-menu__item" type="button" role="menuitemradio"
        aria-checked={name===activeLayer} tabIndex={-1} title={name}
        onClick={()=>{close(true);if(name!==activeLayer)onSelectActiveLayer?.(name);}}>
        <span className="rhino-menu__item-check" aria-hidden="true">{name===activeLayer?"✓":""}</span>
        <span className="rhino-menu__item-label">{name}</span>
      </button>)}
    </div>,doc.body)}
  </>;
}

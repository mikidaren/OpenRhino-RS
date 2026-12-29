import { useEffect, useRef, useState } from "react";
import type { ReactNode, Ref } from "react";
import { createPortal } from "react-dom";
import { t, type AppLanguage } from "../i18n/index";
import { isTauriRuntime } from "../api/bridge";
import { setGumballSettings, useGumballSettings } from "../viewport/gumballSettings";
import { ProductUpdates } from "./ProductUpdates";
import { RhinoCommandHint } from "./RhinoCommandHint";
import { RHINO_MENUS, type MenuEntry, type MenuAction, type MenuItemSpec } from "./rhinoMenuCatalog";
import { isMenuCommandPlanned } from "../rhino/ribbonAvailability";

type WorkspaceAction = "clipboardCopy" | "clipboardPaste" | "repeat" | "layers" | "properties" |
  "render" | "renderPreview" | "renderWindow" | "renderSafeFrame" | "renderSafeFrameSettings" | "renderProperties" | "raytraced";
export interface RhinoMenuBarProps {
  exactDocument?: boolean;
  onRunCommand: (cmd: string) => void;
  onPlannedCommand?: (message: string) => void;
  workspaceActions?: Partial<Record<WorkspaceAction, () => void>>;
  onOpenOptions?: () => void;
  onOpenShortcuts?: () => void;
  onOpenIceHall?: () => void;
  onImportCad?: () => void;
  onOpenReferenceImages?: () => void;
  onExportCad?: () => void;
  onExportSelectedCad?: () => void;
  onImportSkp?: () => void;
  onExportSkp?: () => void;
  language?: AppLanguage;
  blueprintOpen?: boolean;
  onToggleBlueprint?: () => void;
  rightSlot?: ReactNode;
  profileControl?: ReactNode;
}
type ActionMap = Partial<Record<MenuAction, () => void>>;
const plannedMessage = (locale: "en"|"zh", item: MenuItemSpec) => locale === "zh"
  ? `${item.zh}：此 ${item.tier} 功能尚未启用。`
  : `${item.en}: this ${item.tier} feature is planned, not available yet.`;
export function activateRhinoMenuItem(
  item: MenuItemSpec, locale: "en"|"zh", actions:ActionMap,
  run:(command:string)=>void, notify:(message:string)=>void,
  exactPlanned = false,
) {
  if (exactPlanned) {
    notify(plannedMessage(locale, item));
    return false;
  }
  const act = item.action && actions[item.action];
  if (act) { act(); return true; }
  if (item.command) { run(item.command); return true; }
  notify(plannedMessage(locale, item)); return false;
}

type MenuPanelProps = {
  locale: "en"|"zh"; exactDocument?:boolean; nativeDesktop?:boolean; menuId?: string; entries: readonly MenuEntry[];
  accessibleName:string; openGroups:readonly string[]; onToggleGroup:(path:string[])=>void;
  activate:(item:MenuItemSpec)=>void; actions:ActionMap; checked?:(item:MenuItemSpec)=>boolean;
  style?: React.CSSProperties; panelRef?:Ref<HTMLDivElement>;
};
/** Stateless surface; uses the same callbacks on mouse, Enter and Space. */
export function RhinoMenuPanel({
  locale,exactDocument,nativeDesktop=false,menuId,entries,accessibleName,openGroups,onToggleGroup,activate,actions,checked,style,panelRef,
}:MenuPanelProps) {
  const lang = locale === "zh" ? "zh-CN" : "en";
  const renderEntries = (items:readonly MenuEntry[], parents:readonly string[] = []):ReactNode =>
    items.map((item,index)=>{
      if(item.kind === "separator") return <div key={index} role="separator" aria-hidden="true"
        style={{height:1,background:"rgba(127,127,127,0.34)",margin:"5px 8px"}}/>;
      if(item.kind === "group"){
        const path=[...parents,item.id], expanded=path.every((value,i)=>openGroups[i]===value);
        return <div key={item.id}>
          <button type="button" role="menuitem" aria-haspopup="menu" aria-expanded={expanded} data-menu-path={path.join(":")}
            className={`rhino-menu__item rhino-menu__item--group${expanded?" is-open":""}`}
            style={{fontSize:"calc(11px * var(--menu-popup-scale, 1))"}}
            onClick={()=>onToggleGroup(expanded ? [...parents] : path)}>
            <span className="rhino-menu__item-check" aria-hidden="true"/>
            <span className="rhino-menu__item-label">{item[locale]}</span>
            <span className="rhino-menu__item-shortcut" aria-hidden="true">{expanded?"▾":"▸"}</span>
          </button>
          {expanded && <div role="menu" aria-label={item[locale]} style={{paddingInlineStart:14}}>
            {renderEntries(item.entries,path)}
          </div>}
        </div>;
      }
      const exactPlanned = Boolean(exactDocument && menuId && item.command && isMenuCommandPlanned(menuId, item.command, true));
      const unavailable = exactPlanned || (!item.command && !(item.action && actions[item.action]));
      const role=item.action==="world"||item.action==="object"||item.action==="cplane"?"menuitemradio":
        item.action==="angleSnap"||item.action==="blueprint"?"menuitemcheckbox":"menuitem";
      const label=exactDocument && item.command==="Export3DM" ? t(lang,"feature.native3dmMenu") : item[locale];
      const detail=unavailable ? plannedMessage(locale,item) : item.hint?.[locale];
      const shortcut=item.command==="Trim"&&!nativeDesktop?"":item.shortcut;
      const helpCommand = item.action ? undefined : item.command ?? item.helpCommand;
      const button = <button key={index} type="button" role={role} aria-disabled={unavailable||undefined}
        aria-checked={role==="menuitem"?undefined:!!checked?.(item)} title={helpCommand ? undefined : detail} data-priority={item.tier}
        className="rhino-menu__item" style={{fontSize:"calc(11px * var(--menu-popup-scale, 1))",opacity:unavailable ? .35 : undefined}} onClick={()=>activate(item)}>
        <span className="rhino-menu__item-check" aria-hidden="true">{checked?.(item)?"✓":""}</span>
        <span className="rhino-menu__item-label" style={item.scopeNote?{whiteSpace:"normal"}:undefined}>
          {label}{unavailable && (locale==="zh"?"（规划中）":" (Planned)")}
          {item.scopeNote && <small style={{display:"block",fontSize:"0.9em",fontWeight:400,opacity:.85}}>{item.scopeNote[locale]}</small>}
        </span>
        {shortcut&&<span className="rhino-menu__item-shortcut">{shortcut}</span>}
      </button>;
      return helpCommand
        ? <RhinoCommandHint key={index} command={helpCommand} planned={unavailable} label={item.zh.replace(/\([a-z0-9]\)(?=…|$)/gi, "").replace(/…$/, "")}
            language={lang} tier={item.tier} shortcut={shortcut}>{button}</RhinoCommandHint>
        : button;
    });
  return <div ref={panelRef} className="rhino-menu__dropdown" role="menu" aria-label={accessibleName} style={style}>{renderEntries(entries)}</div>;
}

export function RhinoMenuBar(props: RhinoMenuBarProps): JSX.Element {
  const lang = props.language === "zh-CN" ? "zh-CN" : "en";
  const locale = lang === "zh-CN" ? "zh" : "en";
  const [anchor,setAnchor]=useState<{id:string;top:number;left:number;scale:number}|null>(null);
  const [openGroups,setOpenGroups]=useState<string[]>([]);
  const [notice,setNotice]=useState("");
  const [productUpdatesOpenRequest,setProductUpdatesOpenRequest]=useState(0);
  const barRef=useRef<HTMLDivElement>(null);
  const panelRef=useRef<HTMLDivElement>(null);
  const gumball=useGumballSettings();
  const openMenu=(id:string,button:HTMLElement)=>{
    const r=button.getBoundingClientRect();
    const scale=Number(window.getComputedStyle(button).getPropertyValue("--tomo-ui-scale"));
    setOpenGroups([]);
    setAnchor({id,top:r.bottom+1,left:Math.max(0,Math.min(r.left,window.innerWidth-336)),
      scale:Number.isFinite(scale)&&scale>0?scale:1});
  };
  const closeMenu=()=>{setAnchor(null);setOpenGroups([]);};
  const actions:ActionMap={
    ...props.workspaceActions,
    world:()=>setGumballSettings({space:"world"}),object:()=>setGumballSettings({space:"object"}),cplane:()=>setGumballSettings({space:"cplane"}),
    angleSnap:()=>setGumballSettings({angleSnap:!gumball.angleSnap}),
    options:props.onOpenOptions??(()=>props.onRunCommand("Options")),
    shortcuts:props.onOpenShortcuts??(()=>props.onRunCommand("Help")),
    blueprint:props.onToggleBlueprint??(()=>props.onRunCommand("Grasshopper")),
    importCad:props.onImportCad, exportCad:props.onExportCad, exportSelectedCad:props.onExportSelectedCad,
    importSkp:props.onImportSkp,exportSkp:props.onExportSkp,iceHall:props.onOpenIceHall,referenceImages:props.onOpenReferenceImages,
    productUpdates:()=>setProductUpdatesOpenRequest(n=>n+1),
  };
  useEffect(()=>{
    const outside=(event:PointerEvent)=>{
      if(anchor && event.target instanceof Node&&!barRef.current?.contains(event.target)&&!panelRef.current?.contains(event.target))closeMenu();
    };
    const keyboard=(event:KeyboardEvent)=>{
      if(event.isComposing||event.keyCode===229)return;
      if(event.altKey&&!event.ctrlKey&&!event.metaKey&&!event.shiftKey){
        const target=RHINO_MENUS.find(menu=>menu.mnemonic===event.key.toUpperCase());
        const button=target&&barRef.current?.querySelector<HTMLButtonElement>(`[data-top-menu="${target.id}"]`);
        if(target&&button){
          event.preventDefault();event.stopPropagation();
          button.focus();openMenu(target.id,button);return;
        }
      }
      if(!anchor||event.key!=="Escape")return;
      if(!(event.target instanceof HTMLElement)||!event.target.closest(".rhino-menu, .rhino-menu__dropdown")){
        closeMenu();return;
      }
      event.preventDefault();event.stopPropagation();
      if(openGroups.length){
        panelRef.current?.querySelector<HTMLButtonElement>(`[data-menu-path="${openGroups.join(":")}"]`)?.focus();
        setOpenGroups(openGroups.slice(0,-1));
      }else{
        barRef.current?.querySelector<HTMLButtonElement>(`[data-top-menu="${anchor.id}"]`)?.focus();
        closeMenu();
      }
    };
    document.addEventListener("pointerdown",outside,true);
    document.addEventListener("keydown",keyboard,true);
    return ()=>{
      document.removeEventListener("pointerdown",outside,true);
      document.removeEventListener("keydown",keyboard,true);
    };
  },[anchor,openGroups]);

  return <div ref={barRef} className="rhino-menu-bar" role="menubar" aria-label={t(lang,"menubar.aria","Rhino menu bar")}>
    <div className="rhino-menu-bar__rail">
      {RHINO_MENUS.map(menu=>{
        const open=anchor?.id===menu.id, label=locale==="zh"?`${menu.zh}(${menu.mnemonic})`:menu.en;
        return <div key={menu.id} className="rhino-menu" onKeyDown={event=>{
          if(event.altKey||event.ctrlKey||event.metaKey)return;
          if(["Enter"," ","Tab","ArrowUp","ArrowDown"].includes(event.key))event.stopPropagation();
          if(!open||!(event.key==="ArrowUp"||event.key==="ArrowDown"))return;
          event.preventDefault();
          const list=Array.from(panelRef.current?.querySelectorAll<HTMLButtonElement>(".rhino-menu__item")??[]);
          const idx=list.indexOf(document.activeElement as HTMLButtonElement);
          if(list.length)list[idx<0 ? (event.key==="ArrowUp"?list.length-1:0) :
            (idx+(event.key==="ArrowUp"?-1:1)+list.length)%list.length]?.focus();
        }}>
          <button type="button" role="menuitem" aria-haspopup="menu" aria-expanded={open}
            aria-keyshortcuts={`Alt+${menu.mnemonic}`} data-top-menu={menu.id}
            className={`rhino-menu__top${open?" is-open":""}`}
            onClick={event=>open?closeMenu():openMenu(menu.id,event.currentTarget)}
            onMouseEnter={event=>{if(anchor&&!open)openMenu(menu.id,event.currentTarget);}}>
            {label}
          </button>
          {open && createPortal(<RhinoMenuPanel panelRef={panelRef} locale={locale} accessibleName={label} exactDocument={props.exactDocument} nativeDesktop={isTauriRuntime()} menuId={menu.id}
            entries={menu.entries} actions={actions} openGroups={openGroups} onToggleGroup={setOpenGroups}
            checked={item=>item.action==="world"||item.action==="object"||item.action==="cplane"?gumball.space===item.action:
              item.action==="angleSnap"?gumball.angleSnap:item.action==="blueprint"&&!!props.blueprintOpen}
            activate={item=>{
              // Planned items stay focusable to explain themselves, but cannot dispatch modeling.
              const didActivate=activateRhinoMenuItem(item,locale,actions,props.onRunCommand,
                message=>{setNotice(message);props.onPlannedCommand?.(message)},
                Boolean(props.exactDocument && item.command && isMenuCommandPlanned(menu.id, item.command, true)));
              if(didActivate)closeMenu();
            }}
            style={{position:"fixed",top:anchor.top,left:anchor.left,width:"min(330px,calc(100vw - 8px))",
              boxSizing:"border-box","--menu-popup-scale":anchor.scale,
              maxHeight:`min(70vh,560px,calc(100dvh - ${anchor.top}px - 8px))`} as React.CSSProperties}/>,document.body)}
        </div>;
      })}
      <span className="rhino-menu-bar__spacer"/>
      {props.rightSlot&&<div className="rhino-menu-bar__right-slot">{props.rightSlot}</div>}
    </div>
    {props.profileControl&&<div className="rhino-menu-bar__profile">{props.profileControl}</div>}
    <span role="status" aria-live="polite" style={{position:"absolute",width:1,height:1,overflow:"hidden",clipPath:"inset(50%)"}}>{notice}</span>
    {/* The TOMO3D progress dialog remains available from Help → About. */}
    <ProductUpdates language={lang} openRequest={productUpdatesOpenRequest}/>
  </div>;
}
export default RhinoMenuBar;

import { useEffect, useId, useRef, useState } from "react";
import type {AppLanguage} from "../i18n/index";
import { SketchupLocalComponents, type LocalComponentMenu } from "./sketchUpTools/SketchupLocalComponents";
import { findCommandTooltipEntry } from "../rhino/commandTooltipCatalog";
import { toolIconHelp } from "../rhino/toolIconHelp";
import { SketchupToolGlyph } from "./sketchUpTools/SketchupToolGlyphs";
import {
  SKETCHUP_MAIN_TOOL_GROUPS, SKETCHUP_SECONDARY_TOOL_GROUPS,
  SKETCHUP_TOOL_PRESETS, type SketchupToolAction,type SketchupToolGroup,type SketchupToolPreset,
} from "./sketchUpTools/sketchupToolCatalog";
import "./sketchUpTools/SketchupToolStrip.css";

interface Props {
  language:AppLanguage;
  activeCommand?:string;
  onRunCommand:(name:string)=>void;
  onSelect:()=>void;
  onLayers?:()=>void;
  onProperties?:()=>void;
  onMaterials?:()=>void;
  onPrepareComponents?:()=>LocalComponentMenu|null;
  paintingObjects?:boolean;
  /** Reserved for future positively identified reference slots. */
  onEnvironment?:()=>void;
  onShadows?:()=>void;
  onSketchPushPull?:()=>void;
  onZoomWindow?:()=>void;
  onPreviousView?:()=>void;
  onPan?:()=>void; onFov?:()=>void; onLook?:()=>void;
  onFocusViewport?:()=>void;
}

export function SketchupToolStrip({language,activeCommand,onRunCommand,onSelect,onLayers,onProperties,onMaterials,onSketchPushPull,onZoomWindow,onPreviousView,onPan,onFov,onLook,onFocusViewport,paintingObjects,onPrepareComponents}:Props){
  const locale=language==="zh-CN"?1:0;
  const [preset,setPreset]=useState<SketchupToolPreset|"components"|null>(null);
  const [componentMenu,setComponentMenu]=useState<LocalComponentMenu|null>(null);
  const dialog=useRef<HTMLDialogElement>(null),titleId=useId();
  useEffect(()=>{
    if(preset && dialog.current && !dialog.current.open) dialog.current.showModal();
  },[preset]);
  const dismiss=()=>{
    // Close synchronously in every path; a queued native close event must
    // not clear a newer chooser reopened with the same toolbar button.
    dialog.current?.close();
    setPreset(null);
    setComponentMenu(null);
  };
  const callbacks:Record<SketchupToolAction,(()=>void)|undefined>={
    select:onSelect,pull:onSketchPushPull,layers:onLayers,materials:onMaterials??onProperties,
    zoomWindow:onZoomWindow, previousView:onPreviousView, pan:onPan, fov:onFov, look:onLook,
    components:onPrepareComponents?()=>{
      const menu=onPrepareComponents();
      if(menu){setComponentMenu(menu);setPreset("components");}
    }:undefined,
  };
  const active=activeCommand?.toLowerCase();
  const group=({id,name,tools}:SketchupToolGroup)=>(
    <div role="group" aria-label={name[locale]} key={id} className="sketchup-tool-strip__group" data-toolbar-group={id}>
      {tools.map((tool,index)=>{
        const title=tool.name[locale], command="command" in tool?tool.command:undefined;
        const commandArgs="command" in tool?tool.args:undefined;
        const callback="action" in tool?callbacks[tool.action]:undefined;
        const action=command ? ()=>{onRunCommand(commandArgs?`${command} ${commandArgs}`:command);onFocusViewport?.();}
          : "preset" in tool ? ()=>setPreset(tool.preset)
          : callback && ("action" in tool) && (tool.action==="select" || tool.action==="pull" || tool.action==="zoomWindow" || tool.action==="previousView" || tool.action==="pan" || tool.action==="fov" || tool.action==="look")
            ? ()=>{callback();onFocusViewport?.();} : callback;
        const disabledReason="unavailable" in tool ? tool.unavailable[locale]
          :"action" in tool && !callback ? tool.missing[locale] : undefined;
        const isActive=Boolean(action) && (command ? !commandArgs && active===command.toLowerCase()
          : "action" in tool && (tool.action==="select" && !active && !paintingObjects || tool.action==="materials" && paintingObjects || tool.action==="components" && active==="componentinsert" || tool.action==="pull"&&(active==="pushpull"||active==="sketchpushpull")));
        const materialFallback="action" in tool && tool.action==="materials" && !onMaterials && onProperties;
        const copy=command && findCommandTooltipEntry(command);
        const fallback=tool.id==="line" ? toolIconHelp("SuperLine")?.[locale] : command ? (copy ? (locale ? copy.zh.definition : copy.en.definition) : toolIconHelp(command)?.[locale]) : tool.id==="select" ? (locale ? "选择模型中的物件，以进行移动或编辑。" : "Select objects in the model for moving or editing.") : tool.id==="push" ? (locale ? "沿面法线推拉选定面。" : "Push or pull a selected face along its normal.") : undefined;
        const detail=disabledReason ?? (materialFallback
          ? (locale?"打开现有属性面板，不直接涂面。":"Open the existing Properties panel; does not paint faces.")
          : tool.help?.[locale] ?? fallback);
        const hint=[title+(tool.key?` (${tool.key})`:""),detail].filter(Boolean).join(" · ");
        return <span className="su-tool-cell" title={hint} key={`${tool.id}-${index}`}>
          <button type="button" className="sketchup-tool-strip__button" data-sketchup-tool={tool.id}
            data-command={command} title={hint} aria-label={title}
            aria-description={detail} aria-haspopup={"preset" in tool || "action" in tool && tool.action==="components" ? "dialog" : undefined}
            aria-pressed={isActive||undefined} aria-disabled={!action||undefined} disabled={!action} onClick={action}>
            <SketchupToolGlyph name={tool.id}/>
          </button>
        </span>;
      })}
    </div>
  );
  return <nav className="sketchup-tool-strip" data-layout="large-tool-set"
    aria-label={locale?"SketchUp 常用工具":"SketchUp tools"}>
    <div className="sketchup-tool-strip__primary">{SKETCHUP_MAIN_TOOL_GROUPS.map(group)}</div>
    <div className="sketchup-tool-strip__secondary">{SKETCHUP_SECONDARY_TOOL_GROUPS.map(group)}</div>
    <dialog className="su-tool-presets" ref={dialog}
      onCancel={event=>{event.preventDefault();dismiss();}}
      onKeyDown={event=>event.stopPropagation()} aria-labelledby={titleId}>
      {preset==="components" && componentMenu && <>
        <h2 id={titleId}>{locale?"本工程组件":"Local components"}</h2>
        <SketchupLocalComponents language={language} menu={componentMenu} close={dismiss}/>
      </>}
      {preset && preset!=="components" && <>
        <h2 id={titleId}>{preset==="camera"?(locale?"相机视图":"Camera views"):(locale?"施工平面预设":"Construction plane presets")}</h2>
        <div className="su-tool-presets__choices">
          {SKETCHUP_TOOL_PRESETS[preset].map(choice=>
            <button type="button" key={choice.command} onClick={()=>{dismiss();onRunCommand(choice.command);onFocusViewport?.();}}>
              {choice.name[locale]}
            </button>)}
        </div>
        <button className="su-tool-presets__cancel" type="button" onClick={dismiss}>{locale?"取消":"Cancel"}</button>
      </>}
    </dialog>
  </nav>;
}

import { useLayoutEffect, useRef } from "react";
import type { RhinoOptionsState } from "../../types/blueprint";
import { SketchupEnvironmentPanel, environmentRenderPatch, environmentSettingsFromOptions } from "../sketchupEnvironment/SketchupEnvironmentPanel";
import type { SketchEnvironmentPresetId } from "../sketchupEnvironment/SketchupEnvironmentPanel";
import { SketchUpMaterials, type SketchupMaterialsProps } from "./SketchUpMaterials";
import { SketchUpShadows, type SketchUpShadowsProps } from "./SketchUpShadows";
import { SketchUpTray, type SketchUpTrayProps } from "./SketchUpTray";
import { SketchUpTags, type SketchUpTagsProps } from "./SketchUpTags";
import "./SketchUpWorkbenchTray.css";

export interface SketchUpWorkbenchTrayProps extends Omit<SketchUpTrayProps,"materials"|"environment"|"shadows"|"layers"> {
  tags:Omit<SketchUpTagsProps,"language">;
  material:Omit<SketchupMaterialsProps,"language">;
  options:RhinoOptionsState;
  onEnvironmentChange:(presetId:SketchEnvironmentPresetId,patch:ReturnType<typeof environmentRenderPatch>)=>void;
  shadow:Omit<SketchUpShadowsProps,"language">;
  focusOnMount?:boolean;
  onAutoClose?:()=>void;
}
export default function SketchUpWorkbenchTray({
  tags,material,options,onEnvironmentChange,shadow,onClose,onAutoClose,focusOnMount,pinned=true,language="en",...chrome
}:SketchUpWorkbenchTrayProps) {
  const host=useRef<HTMLDivElement>(null);
  const hover=useRef(false);
  useLayoutEffect(()=>{
    if (focusOnMount) host.current?.querySelector<HTMLButtonElement>("button[aria-expanded]:not([disabled])")?.focus();
  },[focusOnMount]);
  const baseline={backgroundTop:options.appearance.viewportBgTop,envStyle:options.render.envStyle};
  return <div ref={host} className={pinned ? "tomo-su-workbench-tray" : "tomo-su-workbench-tray is-floating"}
    onPointerEnter={()=>{hover.current=true;}}
    onPointerLeave={()=>{hover.current=false;if(!pinned&&!host.current?.contains(document.activeElement))onAutoClose?.();}}
    onBlur={e=>{if(!pinned&&!hover.current&&!host.current?.contains(e.relatedTarget))onAutoClose?.();}}>
    <SketchUpTray {...chrome} pinned={pinned} language={language} onClose={onClose}
      layers={<SketchUpTags {...tags} language={language}/>}
      materials={<SketchUpMaterials {...material} language={language}/>}
      environment={<SketchupEnvironmentPanel zh={language==="zh-CN"} baseline={baseline}
        settings={environmentSettingsFromOptions(options)}
        onChange={settings=>onEnvironmentChange(settings.presetId,environmentRenderPatch(settings))}/>}
      shadows={<SketchUpShadows {...shadow} language={language}/>}/>
  </div>;
}

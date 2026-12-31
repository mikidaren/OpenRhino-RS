import { useEffect } from "react";
import { warmRenderPane } from "../render/preparePane";
import { Download, Sun } from "lucide-react";
import { RhinoMenuBar, type RhinoMenuBarProps } from "../components/RhinoMenuBar";
import { ViewportProfileSwitch } from "../components/ViewportProfileSwitch";
import { t, type AppLanguage } from "../i18n";
import type { LayoutMode } from "./types";

type Props = Omit<RhinoMenuBarProps, "blueprintOpen" | "profileControl" | "rightSlot" | "language"> & {
  renderActive?:boolean; onRender?:()=>void;
  language: AppLanguage;
  layoutMode: LayoutMode;
  runtime: { isTauri: boolean; status: string };
  chooseWorkspaceLayout: (layout: LayoutMode) => void;
  stepExport: { exact: boolean; run: () => void };
  sunlight?: { elevation: number; change: (elevation: number) => void };
};

function RenderWarmup() {
  useEffect(() => {
    // Warm only when the main workspace has had time to settle. Pointer intent
    // can start this earlier without allocating a closed render surface.
    let idle: number | undefined;
    const timer = window.setTimeout(() => {
      if (typeof window.requestIdleCallback === "function") idle = window.requestIdleCallback(warmRenderPane);
      else warmRenderPane();
    }, 1500);
    return () => {
      window.clearTimeout(timer);
      if (idle !== undefined) window.cancelIdleCallback(idle);
    };
  }, []);
  return null;
}

export function WorkspaceMenu({ language, layoutMode, runtime, chooseWorkspaceLayout,
  stepExport, sunlight, renderActive,onRender, ...actions }: Props) {
  const layouts: { id: LayoutMode; label: string }[] = [
    { id: "split", label: t(language, "layout.split", "Split") },
    { id: "viewport", label: "3D" },
    { id: "blueprint", label: t(language, "layout.blueprint", "Blueprint") },
  ];
  return (
    <RhinoMenuBar exactDocument={stepExport.exact}
      {...actions}
      blueprintOpen={layoutMode !== "viewport"}
      language={language}
      profileControl={<>
          <RenderWarmup />
          <button type="button" onPointerEnter={warmRenderPane} onFocus={warmRenderPane} onClick={(e) => { onRender?.(); if (e?.detail) e.currentTarget.blur(); }} aria-pressed={renderActive} style={{background:"#164d51",color:"white",border:0,borderRadius:4,padding:"4px 9px",cursor:"pointer",whiteSpace:"nowrap"}}>{language === "zh-CN" ? "TOMO 渲染" : "TOMO Render"}</button>
          <ViewportProfileSwitch language={language} /></>}
      rightSlot={
        <>
          <span
            className={`runtime-badge runtime-badge--mini${runtime.isTauri ? " is-tauri" : " is-browser"}`}
            title={`${runtime.isTauri ? "Desktop — Rust core via Tauri v2" : "Web — exact modeling via Rust WASM"} · ${runtime.status}`}
          >
            <span className="runtime-badge__dot" />
            {runtime.isTauri ? "Desktop" : "Web"}
          </span>
          <div className="layout-seg layout-seg--mini" role="group" aria-label="Layout mode">
            {layouts.map(({id, label}) => (
              <button key={id} onContextMenu={id==="split"?event=>{event.preventDefault();
                const menu=event.currentTarget.parentElement!.querySelector("dialog")!;
                menu.style.left=Math.min(event.clientX,window.innerWidth-240)+"px";
                menu.style.top=event.clientY+"px";
                menu.showPopover();}:undefined} type="button" className={layoutMode === id && !(renderActive&&id==="viewport") ? "is-active" : ""}
                onClick={(e) => { chooseWorkspaceLayout(id); if (e?.detail) e.currentTarget.blur(); }}>{label}</button>
            ))}
            <dialog ref={d=>d?.setAttribute("popover","auto")} style={{margin:0,position:"fixed",padding:10,borderRadius:8,border:"1px solid #8794a3"}} onClick={e=>e.currentTarget.hidePopover()}>
              <strong>Split</strong> · <button onClick={onRender}>{language === "zh-CN" ? "TOMO 渲染" : "TOMO Render"}</button>
              <button onClick={()=>chooseWorkspaceLayout("split")}>Blueprint</button>
            </dialog>
          </div>
          <button type="button" className="menu-right-btn" onClick={(e) => { stepExport.run(); if (e?.detail) e.currentTarget.blur(); }}
            title={stepExport.exact ? "Export selected exact body as STEP AP242" : "Export current geometry as STEP AP214"}>
            <Download size={12} /> STEP
          </button>
          {sunlight && (
            <label
              className="sun-quick-slider sun-quick-slider--mini"
              title={`Sun elevation ${Math.round(sunlight.elevation)}° — scrub daylight shadows live (full Sun settings: Options → Render & Sun)`}
            >
              <Sun size={12} />
              <span>Sun {Math.round(sunlight.elevation)}°</span>
              <input type="range" min={2} max={85} step={1} value={sunlight.elevation}
                aria-label="Sun elevation degrees"
                onChange={(event) => sunlight.change(Number(event.target.value))} />
            </label>
          )}
        </>
      }
    />
  );
}

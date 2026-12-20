import { Download, Sun } from "lucide-react";
import { RhinoMenuBar, type RhinoMenuBarProps } from "../components/RhinoMenuBar";
import { ViewportProfileSwitch } from "../components/ViewportProfileSwitch";
import { t, type AppLanguage } from "../i18n";
import type { LayoutMode } from "./types";

type Props = Omit<RhinoMenuBarProps, "blueprintOpen" | "profileControl" | "rightSlot" | "language"> & {
  language: AppLanguage;
  layoutMode: LayoutMode;
  runtime: { isTauri: boolean; status: string };
  chooseWorkspaceLayout: (layout: LayoutMode) => void;
  stepExport: { exact: boolean; run: () => void };
  sunlight?: { elevation: number; change: (elevation: number) => void };
};

export function WorkspaceMenu({ language, layoutMode, runtime, chooseWorkspaceLayout,
  stepExport, sunlight, ...actions }: Props) {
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
      profileControl={<ViewportProfileSwitch language={language} />}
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
              <button key={id} type="button" className={layoutMode === id ? "is-active" : ""}
                onClick={() => chooseWorkspaceLayout(id)}>{label}</button>
            ))}
          </div>
          <button type="button" className="menu-right-btn" onClick={stepExport.run}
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

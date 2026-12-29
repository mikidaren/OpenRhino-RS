import type { CommandLog } from "./commandContracts";
import type { AidKey } from "../../types";
import { DISPLAY_BY_COMMAND } from "../../constants";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import {isSurfaceAnalysisCommandV2,surfaceAnalysisChoiceV2} from "../../surfaceAnalysisOptionsV2";
import type { DisplayMode,ModelingAids,RhinoOptionsState } from "../../../types/blueprint";

export interface DisplayAidsPorts {
  setDisplayMode: React.Dispatch<React.SetStateAction<DisplayMode>>;
  clearCurvatureGraph?: () => void;
  aids: ModelingAids;
  setRhinoOptions: React.Dispatch<React.SetStateAction<RhinoOptionsState>>;
  log: CommandLog;
  toggleAid: (key: AidKey) => void;
}
export interface DisplayAidsInput {
  name: string;
  raw?:string;
}

export function routeDisplayAids(ports: DisplayAidsPorts, input: DisplayAidsInput): CommandRouteResult {
  const {
    setDisplayMode, aids, setRhinoOptions, log, toggleAid,
  } = ports;
  const { name } = input;
  if(isSurfaceAnalysisCommandV2(name)){
    const choice=surfaceAnalysisChoiceV2(name,input.raw??"");
    const modes={Zebra:"zebra",Gaussian:"curvature-gaussian",Mean:"curvature-mean",Minimum:"curvature-minimum",Maximum:"curvature-maximum",Off:"shaded"} as const satisfies Record<string,DisplayMode>;
    if(!choice){log("info","Surface analysis: choose Zebra, Gaussian, Mean, Minimum, Maximum, or Off.");return;}
    setDisplayMode(modes[choice]);
    if(choice==="Off")ports.clearCurvatureGraph?.();
    log("result",choice==="Off"?"Surface analysis: off.":choice==="Zebra"?"Zebra surface analysis.":`Curvature analysis: ${choice.toLowerCase()}.`);
    return;
  }
  /* ---- Display modes ---- */
  const displayCmd = DISPLAY_BY_COMMAND[name];
  if (displayCmd) {
    setDisplayMode(displayCmd);
    log("result", `Display mode: ${name}.`);
    return;
  }

  /* SelectionFilter family: handled at the top of executeParsed
     (Q-18B, before the lazy gap-fill packs) — see above. */

  /* ---- Modeling aids ---- */
  if (name === "Grid" || name === "Ortho" || name === "Osnap" || name === "Gumball" || name === "Snap" || name === "Planar") {
    const key: AidKey =
      name === "Grid" ? "showGrid" : name === "Ortho" ? "ortho" : name === "Osnap" ? "osnap" : name === "Snap" ? "gridSnap" : name === "Planar" ? "planar" : "gumball";
    const next = !aids[key];
    toggleAid(key);
    if (key === "showGrid") {
      setRhinoOptions((prev) =>
        prev.grid.showGrid === next ? prev : { ...prev, grid: { ...prev.grid, showGrid: next } },
      );
    }
    log("result", `${name}: ${next ? "ON" : "OFF"}.`);
    return;
  }
  return NEXT_COMMAND;
}

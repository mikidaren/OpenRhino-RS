import type { AidKey } from "../../types";
import { DISPLAY_BY_COMMAND } from "../../constants";
import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { DisplayMode, ModelingAids, RhinoOptionsState } from "../../../types/blueprint";

export interface DisplayAidsPorts {
  setDisplayMode: React.Dispatch<React.SetStateAction<DisplayMode>>;
  aids: ModelingAids;
  setRhinoOptions: React.Dispatch<React.SetStateAction<RhinoOptionsState>>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  toggleAid: (key: AidKey) => void;
}
export interface DisplayAidsInput {
  name: string;
}

export function routeDisplayAids(ports: DisplayAidsPorts, input: DisplayAidsInput): CommandRouteResult {
  const {
    setDisplayMode, aids, setRhinoOptions, log, toggleAid,
  } = ports;
  const { name } = input;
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
  if (name === "Grid" || name === "Ortho" || name === "Osnap" || name === "Gumball") {
    const key: AidKey =
      name === "Grid" ? "showGrid" : name === "Ortho" ? "ortho" : name === "Osnap" ? "osnap" : "gumball";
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

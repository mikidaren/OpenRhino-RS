import {runWeatherCommand} from "../../../render/weatherPanelState";
import type { CommandLog } from "./commandContracts";
import { applySelectionFilterCommand } from "../../../rhino/macroRunner";
import { findOptString } from "../../sceneHelpers";
import { NEXT_COMMAND } from "./routeResult";
import type { SelectionFilterState } from "../../../components/SelectionFilterBar";
import type { SubDSelectionMode } from "../../../types/blueprint";
import type { ParsedCommand } from "../../../rhino/commands";

interface RouteWorkspaceCommandPorts {
  setSelectionFilter: React.Dispatch<React.SetStateAction<SelectionFilterState>>;
  setSelectionFilterOpen: React.Dispatch<React.SetStateAction<boolean>>;
  selectionFilterRef: React.MutableRefObject<SelectionFilterState>;
  selectionFilterOpenRef: React.MutableRefObject<boolean>;
  setSubDSelectionMode: React.Dispatch<React.SetStateAction<SubDSelectionMode>>;
  setPointsOn: React.Dispatch<React.SetStateAction<boolean>>;
  log: CommandLog;
  applySunStudyCommand: (command: string) => boolean;
  triggerImportGh: () => void;
  saveTomo3DProject: (asName?: string | undefined) => Promise<boolean>;
  triggerOpenProject: () => void;
}
export interface RouteWorkspaceCommandInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
}

export function routeWorkspaceCommand(ports: RouteWorkspaceCommandPorts, input: RouteWorkspaceCommandInput) {
  const {
    setSelectionFilter, setSelectionFilterOpen, selectionFilterRef, selectionFilterOpenRef,
    setSubDSelectionMode, setPointsOn, log, applySunStudyCommand, triggerImportGh, saveTomo3DProject,
    triggerOpenProject,
  } = ports;
  const { parsed, name, options } = input;
  /* ---- Q-16B: .tomo3d.json project Save / SaveAs / Open ----
     Intercepted before every gap-fill pack (R6-11B also lists SaveAs)
     so Save/SaveAs always write the correct project schema and Open always
     opens the project picker. */
  if (name === "Save" || name === "SaveAs" || name === "SaveProject" || name === "SaveACopy") return (async () => {
    const fileOpt = findOptString(options, ["File", "Filename", "Name", "Path"]);
    await saveTomo3DProject(fileOpt || undefined);
    return;
  })();
  if (name === "Open" || name === "OpenProject") {
    triggerOpenProject();
    return;
  }
  /* Q-23B: ImportGH opens the Grasshopper picker (also intercepted in
     executeRawSingle, since ImportGH is not a catalog entry). */
  if (name === "ImportGH") {
    triggerImportGh();
    return;
  }

  /* ---- Q-18B: Live Selection Filter commands, handled in App BEFORE
     every lazy gap-fill pack. Bare `SelectionFilter` toggles the
     floating dock; the sub-object forms (Edges/Faces/Vertices/None)
     update the live filter state (and PointsOn grips) and show the
     dock — none of this may be delegated to a lazy pack that can
     only log. ---- */
  const selectionFilterResult = applySelectionFilterCommand(
    selectionFilterRef.current,
    name,
    selectionFilterOpenRef.current,
    parsed.rawArgs,
  );
  if (selectionFilterResult) {
    selectionFilterRef.current = selectionFilterResult.filter;
    setSelectionFilter(selectionFilterResult.filter);
    selectionFilterOpenRef.current = selectionFilterResult.open;
    setSelectionFilterOpen(selectionFilterResult.open);
    if (selectionFilterResult.pointsOn !== null) setPointsOn(selectionFilterResult.pointsOn);
    if (selectionFilterResult.kind === "Edges") setSubDSelectionMode("edge");
    else if (selectionFilterResult.kind === "Faces") setSubDSelectionMode("face");
    else if (selectionFilterResult.kind === "Vertices") setSubDSelectionMode("vertex");
    else if (selectionFilterResult.kind === "None") setSubDSelectionMode("auto");
    log("result", selectionFilterResult.message);
    return;
  }

  /*---- Q-20B: Live Sun & Shadow Study commands, handled in App BEFORE
     every lazy gap-fill pack. Bare `Sun`/`SunStudy` (catalog alias)
     toggles the floating SunStudyPanel, `SunOn` opens + syncs it and
     `SunOff` closes it — none of this may be delegated to a lazy pack
     that can only log. ----*/
  if(runWeatherCommand(name))return;
  if (applySunStudyCommand(name)) {
    return;
  }
  return NEXT_COMMAND;
}

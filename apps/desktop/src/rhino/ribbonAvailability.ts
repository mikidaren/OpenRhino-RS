import { leftToolbarCatalogPartA } from "./leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "./leftToolbarCatalogPartB";
import { leftToolbarCommand } from "./leftToolbarDispatch";
import type { RibbonTabId } from "./toolbarConfig";

function collectLeftToolbarCommands(): Set<string> {
  const available = new Set<string>();
  for (const group of [...leftToolbarCatalogPartA, ...leftToolbarCatalogPartB]) {
    for (const item of group.items) {
      const cmd = leftToolbarCommand(item);
      if (!cmd) continue;
      available.add(cmd);
      available.add(cmd.split(/\s+/)[0]);
    }
  }
  return available;
}

/** Every command the Rhino 9 left tool palette can actually run. */
export const LEFT_TOOLS_AVAILABLE_COMMANDS: ReadonlySet<string> = collectLeftToolbarCommands();

/** Exact-only commands that have no ordinary left-tool equivalent. */
export const EXACT_RIBBON_ONLY_AVAILABLE: ReadonlySet<string> = new Set([
  "ToNURBS", "ToggleSubDDisplay", "SubDRevolve",
  "NurbsCurve", "Offset2D", "Trim2D", "Fillet2D", "Chamfer2D", "JoinCurves", "OffsetFace", "MoveEdge", "CutOpening", "OffsetSolid",
  "FilletEdgeChain", "VariableFilletEdge", "ShellWithOpenings", "SplitHeightfieldByPlane", "DoorwayDifference",
  "DupEdge", "DupBorder", "Reverse", "CreateSolid", "CurvatureAnalysis", "CurvatureAnalysisOff", "ZebraOff",
]);

/** Modeling tabs whose ribbon entries must mirror the left tools. */
export const ALIGNED_MODELING_TABS: ReadonlySet<RibbonTabId> = new Set(["Curve", "Surface", "Solid", "SubD"]);

/** Commands that stay planned even outside the aligned modeling tabs. */
export const PLANNED_RIBBON_COMMANDS: ReadonlySet<string> = new Set(["GlobalEdgeContinuity", "BatchRenderNamedViews"]);

export function isRibbonCommandPlanned(tab: RibbonTabId, canonical: string, exactAuthority: boolean): boolean {
  if(canonical==="Project"||canonical==="Pull")return tab!=="Curve"||!exactAuthority;
  if (PLANNED_RIBBON_COMMANDS.has(canonical)) return true;
  if (!ALIGNED_MODELING_TABS.has(tab)) return false;
  if (LEFT_TOOLS_AVAILABLE_COMMANDS.has(canonical)) return false;
  if (exactAuthority && EXACT_RIBBON_ONLY_AVAILABLE.has(canonical)) return false;
  return true;
}

export function isMenuCommandPlanned(menuId: string, command: string, exactDocument: boolean): boolean {
  if(command==="Project"||command==="Pull")return menuId!=="Curve"||!exactDocument;
  if (PLANNED_RIBBON_COMMANDS.has(command)) return true;
  if (!exactDocument) return false;
  if (menuId === "Curve" || menuId === "Surface" || menuId === "Solid" || menuId === "SubD") {
    return isRibbonCommandPlanned(menuId as RibbonTabId, command, true);
  }
  if (menuId === "Mesh" && command === "ToMesh") {
    return true;
  }
  return false;
}

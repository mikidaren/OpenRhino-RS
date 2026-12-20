import { beforeModelingCommands } from "../app/commands/dispatch/beforeModelingCommands";
import { routeWorkspaceCommand } from "../app/commands/dispatch/routeWorkspaceCommand";
import { DEFAULT_SELECTION_FILTER } from "../components/SelectionFilterBar";
import { findCommandSpec, type ParsedCommand } from "../rhino/commands";

/** Actual parsed-command precedence with in-memory UI/transport effects. */
export async function probeWorkspaceCommand(name: string, handled?: "layer"|"plugin") {
  const seen: string[]=[];
  const fallback = findCommandSpec("Help");
  if (!fallback) throw new Error("missing catalog baseline");
  const spec = findCommandSpec(name) ?? {...fallback, name};
  const parsed: ParsedCommand = { spec, options: {}, rawArgs: "", hasExplicitArgs: false };
  await beforeModelingCommands({
    current:()=>true,
    documentAndView: () => routeWorkspaceCommand({
      setSelectionFilter: () => {seen.push("filter");}, setSelectionFilterOpen: () => {},
      selectionFilterRef: {current:{...DEFAULT_SELECTION_FILTER}}, selectionFilterOpenRef: {current:false},
      setSubDSelectionMode: () => {}, setPointsOn: () => {}, log: () => {},
      applySunStudyCommand(command) {if(command==="Sun" || command==="SunStudy"){seen.push(command);return true;}return false;},
      triggerImportGh: () => {}, triggerOpenProject: () => {}, saveTomo3DProject: async () => true,
    }, { parsed, name, options:{} }),
    layer: async () => {seen.push("layer");return handled==="layer";},
    plugin: async () => {seen.push("plugin");return handled==="plugin";},
    refusesMeshBoolean: () => false,
    firstCompatibilityPack: async () => {seen.push("pack");return false;},
  });
  return seen;
}

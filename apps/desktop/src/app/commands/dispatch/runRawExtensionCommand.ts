import { retainedExportNotice } from "../../../cad/retainedExportNotice";
import type { EvaluationRuntime } from "../../../core/blueprint/evaluationRuntime";
import type { DocumentStore } from "../../documentStore";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import type { RhinoOptionsState } from "../../../types/blueprint";
import { NEXT_COMMAND } from "./routeResult";

export interface RunRawExtensionCommandPorts {
  graphRef: EvaluationRuntime;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  setLastCommand: React.Dispatch<React.SetStateAction<string | null>>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
  applySunStudyCommand: (command: string) => boolean;
  handleLayerStateCommand: (rawName: string, rawArgs: string, options?: Record<string, string> | undefined) => Promise<boolean>;
  handlePluginCommand: (rawName: string, rawArgs?: string, options?: Record<string, string> | undefined) => Promise<boolean>;
  triggerImportGh: () => void;
}

export function runRawExtensionCommand(ports: RunRawExtensionCommandPorts, commandToken: string, projectToken: string, text: string) {
  const {
    graphRef, documentStore, rhinoOptionsRef, setLastCommand, log, applySunStudyCommand,
    handleLayerStateCommand, handlePluginCommand, triggerImportGh,
  } = ports;
  const delivered = runNamedToolCommand(ports, commandToken, text);
  if (delivered !== NEXT_COMMAND) return delivered;
  /* Q-29B2b: `ExportGHX` is not a catalog entry either — export the
     current Blueprint graph as Grasshopper .ghx XML (lazy ghExport). */
  if (projectToken === "exportghx") return (async () => {
    if (documentStore.getSnapshot().cadLineReferences.length) {
      log("error",retainedExportNotice(rhinoOptionsRef.current.appearance.language === "zh-CN"));
      return;
    }
    log("command", text);
    setLastCommand("ExportGHX");
    try {
      const mod = await import("../../../core/blueprint/ghExport");
      const res = mod.downloadBlueprintGhx(graphRef.current);
      const notice = mod.ghxCurveNotice(graphRef.current, rhinoOptionsRef.current.appearance.language === "zh-CN");
      log(notice ? "info" : "result", `ExportGHX: exported ${res.filename} (${res.nodeCount} nodes, ${res.wireCount} wires).${notice ? " " + notice : ""}`);
    } catch (err) {
      log("error", `ExportGHX failed: ${err instanceof Error ? err.message : String(err)}`);
    }
    return;
  })();
  return NEXT_COMMAND;
}

export type NamedToolCommandPorts = Pick<RunRawExtensionCommandPorts,
  "setLastCommand" | "log" | "applySunStudyCommand" | "handleLayerStateCommand" | "handlePluginCommand" | "triggerImportGh">;

export function runNamedToolCommand(ports: NamedToolCommandPorts, commandToken: string, text: string) {
  const { setLastCommand, log, applySunStudyCommand, handleLayerStateCommand, handlePluginCommand, triggerImportGh } = ports;
  const projectToken = commandToken.toLowerCase();
  /* Q-20B: `SunOn`/`SunOff` are not catalog entries, so handle the Sun
     Study family before catalog resolution (bare `Sun`/`SunStudy`
     toggle the panel too, exactly as in executeParsed). */
  if (applySunStudyCommand(commandToken)) {
    log("command", text);
    setLastCommand("Sun");
    return;
  }
  /* Q-21B: LayerStateManager / SaveLayerState / RestoreLayerState are
     not catalog entries, so intercept them before catalog resolution
     (exactly like SunOn/SunOff above). */
  {
    const layerToken = commandToken.toLowerCase().replace(/^_+/, "").replace(/^!/, "");
    if (
      layerToken === "layerstatemanager" ||
      layerToken === "savelayerstate" ||
      layerToken === "restorelayerstate"
    ) return (async () => {
      log("command", text);
      setLastCommand(
        layerToken === "layerstatemanager"
          ? "LayerStateManager"
          : layerToken === "savelayerstate"
            ? "SaveLayerState"
            : "RestoreLayerState",
      );
      await handleLayerStateCommand(commandToken, text.slice(commandToken.length).trim());
    })();
  }
  /* Q-24B: PlugInManager / Plugins / 插件管理器， CommercialCluster,
     UnaAnalyze, CommercialFloorplan and SpaceSyntaxVGA are plug-in
     commands, not catalog entries, so intercept them before catalog
     resolution (exactly like LayerStateManager above) — the handler
     dynamic-imports ./plugins/sdk, ./plugins/mitUnaPlugin and
     ./plugins/uclSpaceSyntaxPlugin so they stay out of the entry chunk. */
  {
    const pluginToken = commandToken.toLowerCase().replace(/^_+/, "").replace(/^!/, "");
    if (
      pluginToken === "pluginmanager" ||
      pluginToken === "plugins" ||
      pluginToken === "插件管理器" ||
      pluginToken === "commercialcluster" ||
      pluginToken === "unaanalyze" ||
      pluginToken === "optimizecluster" ||
      pluginToken === "commercialfloorplan" ||
      pluginToken === "spacesyntaxvga" ||
      pluginToken === "solarradiation" ||
      pluginToken === "windcanyon" ||
      pluginToken === "solarcourtyard" ||
      pluginToken === "egressanalyze" ||
      pluginToken === "daylightdepth" ||
      pluginToken === "towercoreplan" ||
      pluginToken === "parkinglayout" ||
      pluginToken === "trussfea" ||
      pluginToken === "funicularvault" ||
      pluginToken === "timbergridshell" ||
      pluginToken === "topooptcantilever" ||
      pluginToken === "embodiedcarbon" ||
      pluginToken === "sabinert60" ||
      pluginToken === "auditoriumraytrace" ||
      pluginToken === "concerthall" ||
      pluginToken === "acousticcanopy" ||
      pluginToken === "walkshedisochrone" ||
      pluginToken === "landuseentropy" ||
      pluginToken === "todmasterplan" ||
      pluginToken === "transitcorridor" ||
      pluginToken === "adaptiveshading" ||
      pluginToken === "robotictoolpath" ||
      pluginToken === "kineticorigamifacade" ||
      pluginToken === "robotictimberpavilion" ||
      pluginToken === "socialforcecrowd" ||
      pluginToken === "fruinlosaudit" ||
      pluginToken === "transitconcourse" ||
      pluginToken === "stadiumvomitory"
    ) return (async () => {
      log("command", text);
      setLastCommand(commandToken);
      await handlePluginCommand(commandToken, text.slice(commandToken.length).trim());
      return;
    })();
  }
  /* Q-23B: `ImportGH` is not a catalog entry, so handle it before
     catalog resolution (exactly like SunOn/SunOff above) — it opens
     the Grasshopper .gh/.ghx picker for the Blueprint editor. */
  if (projectToken === "importgh") {
    log("command", text);
    setLastCommand("ImportGH");
    triggerImportGh();
    return;
  }
  return NEXT_COMMAND;
}

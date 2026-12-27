import type { CommandLog } from "./commandContracts";
import { fmt2 } from "../../sceneHelpers";
import type { RhinoOptionsState,TriMeshData,ArchObjectProps } from "../../../types/blueprint";
import type { SubDCage } from "../../../core/geometry/subdKey";
import { NEXT_COMMAND } from "./routeResult";

export interface RunRawProjectCommandPorts {
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneMeshesRef: { readonly current: TriMeshData[]; };
  archPropsMapRef: React.MutableRefObject<Record<string, ArchObjectProps>>;
  subdCagesRef: React.MutableRefObject<Map<string, SubDCage>>;
  blockObjectMapRef: React.MutableRefObject<Map<string, string>>;
  log: CommandLog;
  saveTomo3DProject: (asName?: string | undefined) => Promise<boolean>;
  triggerOpenProject: () => void;
  onExactTakeoff?: () => boolean;
}

export function runRawProjectCommand(ports: RunRawProjectCommandPorts, text: string, projectToken: string) {
  const {
    rhinoOptionsRef, sceneMeshesRef, archPropsMapRef, subdCagesRef, blockObjectMapRef, log,
    saveTomo3DProject, triggerOpenProject,
  } = ports;
  if (
    projectToken === "save" ||
    projectToken === "saveas" ||
    projectToken === "saveproject" ||
    projectToken === "saveacopy"
  ) return (async () => {
    const fileMatch = /\b(?:file|filename|name|path)\s*=\s*(\S+)/i.exec(text);
    let asName = fileMatch?.[1]?.replace(/^"|"$/g, "");
    if (projectToken === "saveas" && fileMatch && /^["']/.test(fileMatch[1]!)) {
      const value = text.slice(fileMatch.index + fileMatch[0].length - fileMatch[1]!.length);
      const quoted = /^(?:"((?:\\.|[^"\\])*)"|'((?:\\.|[^'\\])*)')(?=\s|$)/.exec(value);
      if (!quoted) {
        log("error", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? "SaveAs：请用成对的引号括住完整文件名。"
          : "SaveAs: enclose the full filename in matching quotes.");
        return;
      }
      asName = quoted[1] ?? quoted[2];
    }
    log("command", text);
    await saveTomo3DProject(asName || undefined);
    return;
  })();
  if (projectToken === "open" || projectToken === "openproject") {
    log("command", text);
    triggerOpenProject();
    return;
  }
  /* Q-19B: architectural quantity takeoff CSV. Intercepted before
     catalog resolution; the takeoff module is dynamic-imported so it
     code-splits out of the entry chunk. */
  if (
    projectToken === "exporttakeoffcsv" ||
    projectToken === "quantitytakeoff" ||
    projectToken === "schedulecsv"
  ) {
    if(ports.onExactTakeoff?.())return;
    return (async () => {
      log("command", text);
      const { computeQuantityTakeoff, downloadTakeoffCsv } = await import("../../../core/takeoffCsv");
      // Project totals count authored meshes, not transient Blueprint previews.
      // Selection and viewport visibility are deliberately not quantity filters.
      const summary = computeQuantityTakeoff(
        sceneMeshesRef.current,
        archPropsMapRef.current,
        rhinoOptionsRef.current.units,
        subdCagesRef.current,
        blockObjectMapRef.current,
      );
      downloadTakeoffCsv(summary);
      const measured = summary.grandTotal.measuredCount;
      const coverage = measured < summary.objectCount ? ` (measured only ${measured}/${summary.objectCount})` : "";
      log(
        "result",
        `Quantity takeoff exported: ${summary.objectCount} object(s), ` +
          `${summary.totalTriangles} triangles, volume ` +
          (summary.totalVolume === null ? "N/A (open or unverified objects)." : `${fmt2(summary.totalVolume)} ${rhinoOptionsRef.current.units}^3${coverage}.`),
      );
      return;
    })();
  }
  return NEXT_COMMAND;
}

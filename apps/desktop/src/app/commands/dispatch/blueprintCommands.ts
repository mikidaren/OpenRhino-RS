import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";
import type { LayoutMode } from "../../types";
import type { EvaluationRuntime, BuildOutcome } from "../../../core/blueprint/evaluationRuntime";

export interface BlueprintPorts {
  setLayoutMode: React.Dispatch<React.SetStateAction<LayoutMode>>;
  graphRef: EvaluationRuntime;
  compileGraph: () => Promise<BuildOutcome>;
  log: (kind: "command" | "info" | "result" | "error", text: string, warnings?: readonly string[] | undefined) => void;
}
export interface BlueprintInput {
  name: string;
}

export function routeBlueprint(ports: BlueprintPorts, input: BlueprintInput): CommandRouteResult {
  const {
    setLayoutMode, graphRef, compileGraph, log,
  } = ports;
  const { name } = input;
  /* ---- Blueprint ---- */
  if (name === "Build") return (async () => {
    const build = await compileGraph();
    if (build.state === "superseded") return;
    if (build.state === "ready") {
      const res = build.result;
      const errors = res.diagnostics.filter((d) => d.severity.toLowerCase().includes("error")).length;
      log(
        errors > 0 ? "error" : "result",
        `Build “${graphRef.current.name}”: ${res.meshes.length} meshes · ${res.curves.length} curves · ` +
          `${res.total_duration_ms.toFixed(1)} ms${errors ? ` · ${errors} error(s) — see Diagnostics` : " · no errors"}.`,
      );
    } else {
      log("error", "Build failed — see the Diagnostics strip.");
    }
    return;
  })();
  if (name === "Grasshopper") {
    setLayoutMode((prev) => (prev === "viewport" ? "split" : prev));
    log("result", "Grasshopper: UE Blueprint canvas shown (use the Blueprint panel toggle to change layout).");
    return;
  }
  return NEXT_COMMAND;
}

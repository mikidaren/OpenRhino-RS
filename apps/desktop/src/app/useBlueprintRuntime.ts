import {pruneBlueprintClusters} from "../core/blueprint/blueprintClusters";
import { useCallback, useEffect, useRef, useState } from "react";
import { deferBlankBlueprint } from "./deferBlankBlueprint";
import { createEvaluationBackend, isTauriRuntime } from "../api/bridge";
import { migrateNativePrimitivePorts } from "../core/blueprint/nativePrimitivePortMigration";
import { EvaluationRuntime } from "../core/blueprint/evaluationRuntime";
import type { BlueprintGraph, EvaluationResult } from "../types/blueprint";
import { EMPTY_GRAPH } from "./constants";

export function useBlueprintRuntime(setStatus: (text: string) => void) {
  const [graph, renderGraph] = useState(EMPTY_GRAPH);
  const [result, renderResult] = useState<EvaluationResult | null>(null);
  const resultRef = useRef(result);
  const [compiling, setCompiling] = useState(false);
  const [autoEval, renderAutoEval] = useState(true);

  const [runtime] = useState(() => new EvaluationRuntime(
    EMPTY_GRAPH,
    createEvaluationBackend(),
    (outcome, snapshot) => {
      if (outcome.state === "failed") {
        const e = outcome.error;
        setStatus(`Build failed: ${e instanceof Error ? e.message : String(e)}`);
      } else if (outcome.state === "ready") {
        const res = outcome.result;
        resultRef.current = res;
        renderResult(res);
        const errors = res.diagnostics.filter((d) => d.severity.toLowerCase().includes("error")).length;
        setStatus(
          `Build “${snapshot.name}”: ${res.meshes.length} meshes · ${res.curves.length} curves · ` +
          `${res.total_duration_ms.toFixed(1)} ms${errors ? ` · ${errors} error(s)` : " · no errors"}`,
        );
      }
    },
    setCompiling,
  ));

  // Automatic editing starts enabled. Skip only the initial empty build;
  // the first edit, Open and Ctrl+B still use the normal runtime.
  useEffect(() => {
    if (!deferBlankBlueprint(runtime.current, isTauriRuntime())) runtime.setAutomatic(true);
    return () => runtime.dispose();
  }, [runtime]);

  const setAutoEval = useCallback((enabled: boolean) => {
    runtime.setAutomatic(enabled);
    renderAutoEval(enabled);
  }, [runtime]);

  const changeGraph = useCallback((next: BlueprintGraph, kinetic: boolean | "scrub" = false) => {
    const current = pruneBlueprintClusters(kinetic ? next : migrateNativePrimitivePorts(next));
    runtime.change(current, kinetic);
    renderGraph(current);
  }, [runtime]);

  // Direct material/grip edits and project replacement own the preview now.
  const replaceResult = useCallback((next: EvaluationResult | null) => {
    if (next === null) runtime.resetProject();
    else runtime.invalidate();
    resultRef.current = next;
    renderResult(next);
  }, [runtime]);

  const compileGraph = useCallback(() => {
    return runtime.build();
  }, [runtime]);

  return {
    graph, graphRef: runtime, changeGraph, result, resultRef, replaceResult,
    autoEval, setAutoEval, compiling, compileGraph,
  };
}

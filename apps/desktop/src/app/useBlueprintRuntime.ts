import { useCallback, useEffect, useRef, useState } from "react";
import type { LayoutMode } from "./types";
import { deferBlankBlueprint } from "./deferBlankBlueprint";
import { createEvaluationBackend, isTauriRuntime } from "../api/bridge";
import { EvaluationRuntime } from "../core/blueprint/evaluationRuntime";
import type { BlueprintGraph, EvaluationResult } from "../types/blueprint";
import { EMPTY_GRAPH } from "./constants";

export function useBlueprintRuntime(setStatus: (text: string) => void, layout: LayoutMode) {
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

  // This flag only owns the initial 220 ms timer. Automatic graph edits
  // start enabled; an explicit build, import or edit always takes priority.
  const deferred = useRef(deferBlankBlueprint(graph, layout, isTauriRuntime()));
  useEffect(() => {
    if (!deferred.current) runtime.setAutomatic(true);
    return () => runtime.dispose();
  }, [runtime]);

  useEffect(() => {
    if (layout === "viewport" || !deferred.current) return;
    deferred.current = false;
    if (autoEval && runtime.current === EMPTY_GRAPH && !runtime.currentEvaluation) runtime.setAutomatic(true);
  }, [layout, runtime, autoEval]);

  const setAutoEval = useCallback((enabled: boolean) => {
    deferred.current = false;
    runtime.setAutomatic(enabled);
    renderAutoEval(enabled);
  }, [runtime]);

  const changeGraph = useCallback((next: BlueprintGraph, kinetic: boolean | "scrub" = false) => {
    deferred.current = false;
    runtime.change(next, kinetic);
    renderGraph(next);
  }, [runtime]);

  // Direct material/grip edits and project replacement own the preview now.
  const replaceResult = useCallback((next: EvaluationResult | null) => {
    deferred.current = false;
    runtime.invalidate();
    resultRef.current = next;
    renderResult(next);
  }, [runtime]);

  const compileGraph = useCallback(() => {
    deferred.current = false;
    return runtime.build();
  }, [runtime]);

  return {
    graph, graphRef: runtime, changeGraph, result, resultRef, replaceResult,
    autoEval, setAutoEval, compiling, compileGraph,
  };
}

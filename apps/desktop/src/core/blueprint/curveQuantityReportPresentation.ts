import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import {sameEvaluationInputs} from "./evaluationRuntime";
import {curveQuantityGraph,curveQuantityKind,type CurveQuantityReport} from "./curveQuantityReport";
export function currentCurveQuantityReports(result:EvaluationResult|null,graph:BlueprintGraph){
  const reports=new Map<string,CurveQuantityReport>();
  if(!result?.exactBlueprint?.complete)return reports;
  const evaluated=curveQuantityGraph(result);
  if(!evaluated||!sameEvaluationInputs(evaluated,graph))return reports;
  const visible=new Set(graph.nodes.filter(n=>curveQuantityKind(n.kind)&&n.preview!==false).map(n=>n.id));
  for(const report of result.exactBlueprint.curveQuantityReports??[])if(visible.has(report.node))reports.set(report.node,report);
  return reports;
}

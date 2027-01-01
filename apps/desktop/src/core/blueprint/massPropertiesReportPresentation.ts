import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import {sameEvaluationInputs} from "./evaluationRuntime";
import {massPropertiesGraph,type MassPropertiesReport} from "./massPropertiesReport";
export function currentMassPropertiesReports(result:EvaluationResult|null,graph:BlueprintGraph){
  const reports=new Map<string,MassPropertiesReport>();
  if(!result?.exactBlueprint?.complete)return reports;
  const evaluated=massPropertiesGraph(result);
  if(!evaluated||!sameEvaluationInputs(evaluated,graph))return reports;
  const visible=new Set(graph.nodes.filter(n=>n.kind==="math.brep_mass_props"&&n.preview!==false).map(n=>n.id));
  for(const report of result.exactBlueprint.massPropertiesReports??[])if(visible.has(report.node))reports.set(report.node,report);
  return reports;
}

import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import {sameEvaluationInputs} from "./evaluationRuntime";
import {DATA_PANEL_KIND,dataPanelGraph,type DataPanelReport} from "./dataPanelReport";
export function currentDataPanelReports(result:EvaluationResult|null,graph:BlueprintGraph){
  const reports=new Map<string,DataPanelReport>();
  if(!result?.exactBlueprint?.complete)return reports;
  const source=dataPanelGraph(result);
  if(!source||!sameEvaluationInputs(source,graph))return reports;
  const nodes=new Set(graph.nodes.filter(n=>n.kind===DATA_PANEL_KIND).map(n=>n.id));
  for(const row of result.exactBlueprint.dataPanelReports??[])if(nodes.has(row.node))reports.set(row.node,row.report);
  return reports;
}

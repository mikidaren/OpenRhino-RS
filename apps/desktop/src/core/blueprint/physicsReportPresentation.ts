import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import {sameEvaluationInputs} from "./evaluationRuntime";
import {physicsReportGraph,type PhysicsSolveReport} from "./physicsSolveReports";

/** Compute once per graph/result publication, not once per rendered node. */
export function currentPhysicsReports(result:EvaluationResult|null,graph:BlueprintGraph){
  const reports=new Map<string,PhysicsSolveReport>();
  if(!result?.exactBlueprint?.complete)return reports;
  const evaluatedGraph=physicsReportGraph(result);
  if(!evaluatedGraph||!sameEvaluationInputs(evaluatedGraph,graph))return reports;
  const visible=new Set(graph.nodes.filter(n=>n.kind==="physics.solve"&&n.preview!==false).map(n=>n.id));
  for(const report of result.exactBlueprint.physicsReports??[])if(visible.has(report.node))reports.set(report.node,report);
  return reports;
}

const fmt=(v:number)=>Number(v.toPrecision(4)).toString();
export function physicsReportPresentation(report:PhysicsSolveReport,language:"en"|"zh-CN"){
  const zh=language==="zh-CN";
  const scope=zh?"形态求解；非结构验算。":"Form finding; not structural certification.";
  if(report.status==="invalid")return {text:zh?"求解无效":"Invalid solve",title:(zh?"求解未返回有效指标。":"The solve did not return valid metrics.")+" "+scope};
  if(report.status==="unavailable"||!report.metrics)return {text:zh?"报告不可用":"Report unavailable",title:(zh?"报告缺失、无效或相互冲突。":"The solver report is missing, invalid or inconsistent.")+" "+scope};
  const m=report.metrics;
  const status=report.status==="equilibrium"
    ? (zh?"力平衡":"Force equilibrium")
    : report.status==="iteration_limit"?(zh?"迭代上限（未收敛）":"Iteration limit (not converged)"):(zh?"停滞（未收敛）":"Stalled (not converged)");
  const text=m.maxPenetration>0
    ? `${status} · ${zh?"穿透":"penetration"} ${fmt(m.maxPenetration)} m`
    : `${status} · ${m.iterations} ${zh?"次":"iter"}`;
  const note=report.status==="equilibrium"
    ? (zh?"力平衡不表示所有几何误差为零。":"Force equilibrium does not imply zero geometric residuals.")
    : (zh?"预览为有限中间结果。":"Preview is a finite intermediate result.");
  const lines=zh?[
    status,`迭代：${m.iterations}；粒子：${m.particleCount}`,
    `未平衡力（相对值）：${fmt(m.maxFreeForce)}`,`最大长度误差：${fmt(m.maxDistanceError)} m`,
    `最大角度误差：${fmt(m.maxAngleError)} rad`,`最大穿透：${fmt(m.maxPenetration)} m`,note,scope,
  ]:[
    status,`Iterations: ${m.iterations}; particles: ${m.particleCount}`,
    `Relative free force: ${fmt(m.maxFreeForce)}`,`Max distance error: ${fmt(m.maxDistanceError)} m`,
    `Max angle error: ${fmt(m.maxAngleError)} rad`,`Max penetration: ${fmt(m.maxPenetration)} m`,note,scope,
  ];
  return {text,title:lines.join("\n")};
}

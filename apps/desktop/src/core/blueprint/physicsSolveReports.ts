import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";

import type {PhysicsSolveReport} from "../../types/blueprintPhysicsReport";
export type {PhysicsSolveReport} from "../../types/blueprintPhysicsReport";

const record=(v:unknown):v is Record<string,unknown>=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const finiteResidual=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v)&&v>=0;
const count=(v:unknown):v is number=>finiteResidual(v)&&Number.isSafeInteger(v);
function decode(node:string,row:Record<string,unknown>):PhysicsSolveReport {
  if(row.status==="invalid"&&row.metrics===undefined)return {node,status:"invalid"};
  if((row.status==="equilibrium"||row.status==="iteration_limit"||row.status==="stalled")&&record(row.metrics)){
    const {iterations,particleCount,maxFreeForce,maxDistanceError,maxAngleError,maxPenetration}=row.metrics;
    if(count(iterations)&&count(particleCount)&&finiteResidual(maxFreeForce)&&finiteResidual(maxDistanceError)&&
      finiteResidual(maxAngleError)&&finiteResidual(maxPenetration))
      return {node,status:row.status,metrics:{iterations,particleCount,maxFreeForce,maxDistanceError,maxAngleError,maxPenetration}};
  }
  return {node,status:"unavailable"};
}

/** Conflicting reports never turn green based on whichever batch arrived last. */
export function mergePhysicsSolveReports(target:Map<string,PhysicsSolveReport>,reports:readonly PhysicsSolveReport[]){
  for(const report of reports){
    const previous=target.get(report.node);
    if(!previous)target.set(report.node,report);
    else if(JSON.stringify(previous)!==JSON.stringify(report))target.set(report.node,{node:report.node,status:"unavailable"});
  }
}

/** Optional read-only metadata is independent of valid geometry receipts. */
export function readPhysicsSolveReports(raw:unknown,solverNodes:ReadonlySet<string>):readonly PhysicsSolveReport[]{
  const reports=new Map<string,PhysicsSolveReport>();
  if(Array.isArray(raw))for(const row of raw){
    if(record(row)&&typeof row.node==="string"&&solverNodes.has(row.node))
      mergePhysicsSolveReports(reports,[decode(row.node,row)]);
  }
  return [...reports.values()];
}

// The Worker clones its reply. Bind the published result to the main-thread
// input only when EvaluationRuntime receives it. No graph copies travel in IPC,
// no state is persisted, and no preview/Bake object identity changes.
const evaluatedGraphs=new WeakMap<EvaluationResult,BlueprintGraph>();
export function associatePhysicsReportGraph(result:EvaluationResult,graph:BlueprintGraph){
  if(result.exactBlueprint?.physicsReports?.length)evaluatedGraphs.set(result,graph);
}
export function physicsReportGraph(result:EvaluationResult){
  return evaluatedGraphs.get(result);
}

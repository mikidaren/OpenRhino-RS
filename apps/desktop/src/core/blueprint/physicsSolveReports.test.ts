import {expect,it,vi} from "vitest";
import type {BlueprintGraph,EvaluationResult} from "../../types/blueprint";
import type {PhysicsSolveReport} from "../../types/blueprintPhysicsReport";
import {createExactBlueprintEvaluatorV2} from "./exactBlueprintBackendV2";
import {EvaluationRuntime} from "./evaluationRuntime";
import {currentPhysicsReports,physicsReportPresentation} from "./physicsReportPresentation";
import {readPhysicsSolveReports} from "./physicsSolveReports";
import {readExactBlueprintPreviewResultV2} from "./exactBlueprintPreviewV2";

const makeGraph=(iterations:number):BlueprintGraph=>({version:"1",name:"Supported particle network",description:"",
  // 33 independent native body previews force two Rust read batches. Each
  // endpoint beam consumes the same solver points via a real native list pin.
  // Protocol fixture: numerical convergence/penetration are tested by the native solver, not TS.
  nodes:[{id:"anchor",kind:"physics.anchor",position:[-3,0],params:{indices:{kind:"FloatList",value:[0]}}},
    {id:"spring",kind:"physics.spring",position:[-2,0],params:{a:{kind:"FloatList",value:[0]},b:{kind:"FloatList",value:[1]},rest_lengths:{kind:"FloatList",value:[2]},stiffness:{kind:"Float",value:1}}},
    {id:"goals",kind:"physics.merge_goals",position:[-1,0],params:{}},
    {id:"solver",kind:"physics.solve",position:[0,0],params:{max_iterations:{kind:"Int",value:iterations},points:{kind:"Vec3List",value:[{x:0,y:0,z:0},{x:1,y:0,z:0}]}}},
    ...Array.from({length:33},(_,i)=>({id:"member"+i,kind:"list.beams_between",position:[i+1,0] as [number,number],params:{ends:{kind:"Vec3List" as const,value:[{x:0,y:1,z:0},{x:1,y:1,z:0}]}}}))],
  wires:[{id:"a",from_node:"anchor",from_pin:"goals",to_node:"goals",to_pin:"a"},
    {id:"b",from_node:"spring",from_pin:"goals",to_node:"goals",to_pin:"b"},
    {id:"g",from_node:"goals",from_pin:"goals",to_node:"solver",to_pin:"goals"},
    ...Array.from({length:33},(_,i)=>({id:"wire"+i,from_node:"solver",from_pin:"points",to_node:"member"+i,to_pin:"starts"}))],
});
const metric=(iterations:number,penetration=.02)=>({iterations,particleCount:2,maxFreeForce:iterations===0?1:1e-7,maxDistanceError:.03,maxAngleError:.002,maxPenetration:penetration});
const report=(status:"equilibrium"|"iteration_limit"|"stalled",iterations:number,penetration=.02):PhysicsSolveReport=>({node:"solver",status,metrics:metric(iterations,penetration)});
const geometry={kind:"body",status:"ready",positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[],
  triangleFaceIds:["f"],edgeSegmentIds:[],placement:{origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}};

function evaluator(reports:(batch:number)=>unknown){
  let batch=0;
  const run=createExactBlueprintEvaluatorV2({
    catalog:async()=>JSON.stringify({"list.beams_between":["geometry"]}),
    evaluate:vi.fn(async raw=>{
      const request=JSON.parse(raw);
      return JSON.stringify({ok:true,views:request.outputs.map((p:{body:string})=>({entityId:p.body,display:geometry})),
        physicsReports:reports(++batch)});
    }),
  });
  return {run,batches:()=>batch};
}
async function publish(graph:BlueprintGraph,run:(graph:BlueprintGraph)=>Promise<EvaluationResult>){
  const runtime=new EvaluationRuntime(graph,{evaluate:async g=>structuredClone(await run(g)),dispose(){}},()=>{},()=>{});
  const outcome=await runtime.build();expect(outcome.state).toBe("ready");
  if(outcome.state!=="ready")throw Error("Not evaluated");
  expect(runtime.currentEvaluation?.result).toBe(outcome.result); // Bake ownership unaffected
  runtime.dispose();
  return outcome.result;
}
for(const [maximum,status,iterations] of [[0,"iteration_limit",0],[300,"equilibrium",12]] as const){
  it("preserves "+status+" native evidence across two batches and the Worker publication",async()=>{
    const graph=makeGraph(maximum),r=report(status,iterations),invocation=evaluator(()=>[r]);
    const result=await publish(graph,invocation.run);
    expect(invocation.batches()).toBe(2);
    expect(result.meshes).toHaveLength(33);
    expect(result.exactBlueprint?.physicsReports).toEqual([r]);
    expect(currentPhysicsReports(result,graph).get("solver")).toEqual(r);
    const presentation=physicsReportPresentation(r,"zh-CN");
    expect(presentation.title).toContain("最大穿透：0.02 m");
    expect(presentation.title).toContain("非结构验算");
    expect(presentation.text).toContain(status==="equilibrium"?"力平衡":"未收敛");
    expect(physicsReportPresentation(r,"en").title).toContain("not structural certification");
    expect(physicsReportPresentation(r,"en").title).toContain("Iterations: "+iterations);
  });
}
it("never interprets an unavailable, contradictory or invalid report as equilibrium, while keeping valid geometry",async()=>{
  const graph=makeGraph(300);
  for(const reports of [(batch:number)=>[report(batch===1?"equilibrium":"iteration_limit",12)],
      (batch:number)=>batch===1?[{node:"solver",status:"equilibrium",metrics:{...metric(12),maxFreeForce:-1}}]:[report("equilibrium",12)],
      ()=>[{node:"solver",status:"invalid"}]]){
    const result=await publish(graph,evaluator(reports).run);
    expect(result.meshes).toHaveLength(33);
    const r=currentPhysicsReports(result,graph).get("solver")!;
    expect(["unavailable","invalid"]).toContain(r.status);
    expect(r.metrics).toBeUndefined();
    expect(physicsReportPresentation(r,"en").title).not.toContain("Iterations:");
  }
  expect(readPhysicsSolveReports([{node:"foreign",status:"equilibrium",metrics:metric(12)}],new Set(["solver"]))).toEqual([]);
});
it("does not carry an old report across edits, deletion, hidden nodes, project replacement or disconnected wires",async()=>{
  const graph=makeGraph(300),r=report("equilibrium",12,0);
  const result=await publish(graph,evaluator(()=>[r]).run);
  expect(currentPhysicsReports(result,graph).size).toBe(1);
  expect(currentPhysicsReports(result,{...graph,nodes:graph.nodes.map(n=>n.id==="solver"?{...n,position:[30,40]}:n)}).size).toBe(1);
  expect(currentPhysicsReports(result,makeGraph(0)).size).toBe(0);
  expect(currentPhysicsReports(result,{...graph,name:"Different project",nodes:[],wires:[]}).size).toBe(0);
  expect(currentPhysicsReports(result,{...graph,nodes:graph.nodes.map(n=>n.id==="solver"?{...n,preview:false}:n)}).size).toBe(0);
  expect(currentPhysicsReports(result,{...graph,wires:graph.wires.slice(1)}).size).toBe(0);
  // Older host has no optional field and does not invent a report.
  const legacy=await publish(graph,evaluator(()=>undefined).run);
  expect(legacy.meshes).toHaveLength(33);
  expect(legacy.exactBlueprint?.physicsReports).toBeUndefined();
  expect(currentPhysicsReports(legacy,graph).size).toBe(0);
});
it("deduplicates native per-node reports independently of geometry and ignores hidden solver metadata",()=>{
  const graph=makeGraph(300),r=report("stalled",3);
  const request={graph,outputs:[{node:"member0",port:"geometry",body:"preview"}],chordTolerance:.001};
  const raw=JSON.stringify({ok:true,views:[{entityId:"preview",display:1}],physicsReports:[r,r]});
  const parsed=readExactBlueprintPreviewResultV2(raw,request,(_id,d)=>d);
  expect(parsed.ok&&parsed.value.physicsReports).toEqual([r]);
  const hidden={...request,graph:{...graph,nodes:graph.nodes.map(n=>n.id==="solver"?{...n,preview:false}:n)}};
  const result=readExactBlueprintPreviewResultV2(raw,hidden,(_id,d)=>d);
  expect(result.ok&&result.value.physicsReports).toBeUndefined();
});

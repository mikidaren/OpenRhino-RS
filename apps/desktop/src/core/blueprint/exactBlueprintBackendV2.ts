import {DATA_REPORT_PORT,readDataPanelReport,type DataPanelReceipt,type DataPanelReport} from "./dataPanelReport";
import {MASS_REPORT_PORT,readMassPropertiesRows,type MassPropertiesReport,type MassPropertiesRow} from "./massPropertiesReport";
import {mergePhysicsSolveReports,type PhysicsSolveReport} from "./physicsSolveReports";
import type {BlueprintGraph,BlueprintTreeReceipt,EvaluationResult,TriMeshData} from "../../types/blueprint";
import {projectKernelBodyDisplayV2,projectKernelCurveDisplayV2,projectKernelPointDisplayV2,type KernelRenderCacheV2} from "../../app/kernelReadProjectionV2";
import {exactBlueprintPreviewRequestV2,readExactBlueprintPreviewResultV2,type ExactBlueprintPreviewResultV2} from "./exactBlueprintPreviewV2";
import {blueprintTopologyPortKind,nativeBlueprintCurveLineage,supportedBlueprintVisualPorts} from "./blueprintVisualPorts";
import {PreviewBatchReuse} from "./previewBatchReuse";
import {blueprintVisualPositionCount,readBlueprintVisualPayload} from "./blueprintVisualReceipt";
import type {BlueprintPreviewPayload,BlueprintPreviewVisual} from "../../types/blueprintPreviewVisual";
type LocalBodyPreview=Pick<KernelRenderCacheV2,"bodyId"|"placement"|"positions"|"normals"|"indices"|"edges">;
type WorldBodyPreview={bodyId:string}&Pick<TriMeshData,"positions"|"normals"|"indices"|"edges">;
type BodyPreview=LocalBodyPreview|WorldBodyPreview;
type Projected = {kind:"body";cache:BodyPreview}|{kind:"visual";visual:BlueprintPreviewPayload}|{kind:"mass-report";rows:readonly MassPropertiesRow[]|undefined}|{kind:"data-report";report:DataPanelReport|undefined};
function nativeVisual(id:string,raw:unknown):BlueprintPreviewPayload|undefined {
  const p=projectKernelPointDisplayV2(id,raw);if(p)return {kind:"points",points:[p.point]};
  const c=projectKernelCurveDisplayV2(id,raw);if(c)return {kind:"curve",origin:c.placement.origin,positions:c.positions};
}


type Ports=Readonly<{catalog():Promise<string>;evaluate(input:string):Promise<string>}>;
type Tuple=readonly [number,number,number];
// Native permits 32 displays per read. Keep its display budget across the
// whole publication without changing the single, atomic Bake request.
const nativePreviewBatchSize=32;
const previewPositionBudget=350_000;

// Only an empty plan caused by explicit hiding needs the full pin types.
// Ordinary exact-body previews stay on the compact native capability table.
let visualPorts:Promise<ReadonlyMap<string,readonly string[]>>|undefined;
function readVisualPorts(){
  return visualPorts??=import("./catalog").then(({buildCatalog})=>new Map(buildCatalog().map(spec=>[
    spec.kind,spec.outputs.filter(p=>p.pin_type==="Geometry"||p.pin_type==="GeometryList"||
      p.pin_type==="Curve"||p.pin_type==="CurveList").map(p=>p.id),
  ]))).catch(error=>{
    visualPorts=undefined;
    throw error;
  });
}

function previewMesh(cache:BodyPreview):TriMeshData {
  if(!("placement" in cache))return {id:cache.bodyId,name:"Exact Blueprint preview",layer:"Default",color:[214,92,92],
    positions:cache.positions,normals:cache.normals,indices:cache.indices,edges:cache.edges};
  const {origin:o,x_axis:x,y_axis:y,normal:z}=cache.placement;
  const dir=([a,b,c]:Tuple):[number,number,number]=>[
    a*x.x+b*y.x+c*z.x,a*x.y+b*y.y+c*z.y,a*x.z+b*y.z+c*z.z,
  ];
  const point=(p:Tuple):[number,number,number]=>{
    const [a,b,c]=dir(p);
    return [a+o.x,b+o.y,c+o.z];
  };
  // These are read-only preview buffers. They are never input to Bake.
  return {id:cache.bodyId,name:"Exact Blueprint preview",layer:"Default",color:[214,92,92],
    positions:cache.positions.map(point),normals:cache.normals.map(dir),indices:[...cache.indices],edges:cache.edges.map(point)};
}

const blank=(start:number,diagnostics:EvaluationResult["diagnostics"]=[],complete=false):EvaluationResult=>({
  meshes:[],curves:[],diagnostics,timings:[],total_duration_ms:Math.max(0,performance.now()-start),
  freecad_sync_requested:false,exactBlueprint:{complete,pins:[]},
});

/** The same stateless Rust catalogue and evaluator are supplied by both hosts. */
export function createExactBlueprintEvaluatorV2(ports:Ports,{reuseWorkerBatches=false}={}){
  // A worker retains at most one projected receipt, not its original Rust JSON.
  // Count numeric buffers, plus an allowance for each member's metadata.
  const reuse=reuseWorkerBatches?new PreviewBatchReuse<ExactBlueprintPreviewResultV2<Projected>>(2_500_000):undefined;
  // Only Worker-owned preview receipts have stable publication object
  // identities. The main-thread result is a separate structured clone.
  let worldMeshes=new WeakMap<BodyPreview,TriMeshData>();
  let catalogue:Promise<ReadonlyMap<string,string[]>>|undefined;
  const readCatalogue=async()=>{
    const data:unknown=JSON.parse(await ports.catalog());
    if(!data||typeof data!=="object"||Array.isArray(data))throw Error("Invalid Rust Blueprint catalogue.");
    const rows=Object.entries(data);
    if(rows.some(([key,items])=>!key||!Array.isArray(items)||items.some(p=>typeof p!=="string"||!p)))
      throw Error("Invalid Rust Blueprint catalogue pins.");
    return new Map<string,string[]>(rows);
  };
  const evaluate=async (graph:BlueprintGraph,output?:import("./evaluationRuntime").BlueprintEvaluationOutput):Promise<EvaluationResult>=>{
    const start=performance.now();
    if(graph.nodes.length===0){if(!output)reuse?.reset();return blank(start,[],true);}
    try{
      const map=await(catalogue??=readCatalogue().catch(e=>{catalogue=undefined;throw e;}));
      const bodyPorts=(kind:string)=>map.get(kind)??[];
      const planned=exactBlueprintPreviewRequestV2(graph,bodyPorts,0.001,undefined,undefined,supportedBlueprintVisualPorts,output);
      if(!planned.ok){if(!output)reuse?.reset();return blank(start,[{severity:"error",message:planned.error.message}]);}
      const request=planned.value;
      if(!request.outputs.length){
        reuse?.reset();
        const visuals=await readVisualPorts();
        const checked=exactBlueprintPreviewRequestV2(graph,bodyPorts,0.001,undefined,kind=>visuals.get(kind)??[],supportedBlueprintVisualPorts);
        return checked.ok ? blank(start,[],true) : blank(start,[{severity:"error",message:checked.error.message}]);
      }
      let graphSnapshot:string|undefined;
      const nodeKinds=new Map(graph.nodes.map(n=>[n.id,n.kind]));
      const isCurve=nativeBlueprintCurveLineage(graph);
      const visualPin=(p:{node:string;port:string})=>isCurve(p.node,p.port)||supportedBlueprintVisualPorts(nodeKinds.get(p.node)??"").includes(p.port);
      const visualIds=new Set(request.outputs.filter(visualPin).map(p=>p.body));
      const massReportIds=new Set(request.outputs.filter(p=>nodeKinds.get(p.node)==="math.brep_mass_props"&&p.port===MASS_REPORT_PORT).map(p=>p.body));
      const massReports:MassPropertiesReport[]=[];
      const dataReportIds=new Set(request.outputs.filter(p=>nodeKinds.get(p.node)==="output.data_panel"&&p.port===DATA_REPORT_PORT).map(p=>p.body));
      const dataReports:DataPanelReceipt[]=[];
      const curveIds=new Set(request.outputs.filter(p=>isCurve(p.node,p.port)).map(p=>p.body));
      const topologyIds=new Map(request.outputs.map(p=>[p.body,blueprintTopologyPortKind(nodeKinds.get(p.node)??"",p.port)]));
      const meshIds=new Set(request.outputs.filter(p=>nodeKinds.get(p.node)==="physics.mesh_display"&&p.port==="display").map(p=>p.body));
      const blueprintVisuals:BlueprintPreviewVisual[]=[];

      const views:Array<Readonly<{node:string;port:string;item?:number;display:BodyPreview}>>=[];
      const readyPins:Array<Readonly<{node:string;port:string;status:"ready";memberCount?:number;aliases?:readonly string[]}>>=[];
      const diagnostics:EvaluationResult["diagnostics"]=[];
      const trees:BlueprintTreeReceipt[]=[];
      const physicsReports=new Map<string,PhysicsSolveReport>();
      const failedPins:Array<Readonly<{node:string;port:string;status:"failed"}>>=[];
      const chunks=Array.from({length:Math.ceil(request.outputs.length/nativePreviewBatchSize)},(_,index)=>
        request.outputs.slice(index*nativePreviewBatchSize,(index+1)*nativePreviewBatchSize));
      const pending=!output&&chunks.length>1?reuse?.begin(graph,chunks,request.chordTolerance):undefined;
      if(!pending&&!output)reuse?.reset();
      const receipts:ExactBlueprintPreviewResultV2<Projected>[]=[];
      let positions=0,receiptWeight=0;
      for(const [index,outputs] of chunks.entries()){
        const batch={...request,outputs};
        const prior=pending?.reusable[index];
        const result=prior?{ok:true as const,value:prior}:readExactBlueprintPreviewResultV2<BlueprintGraph,Projected>(
          await ports.evaluate(`{"graph":${graphSnapshot??=JSON.stringify(request.graph)},"outputs":${JSON.stringify(outputs)},"chordTolerance":${batch.chordTolerance}}`),
          batch,(id,raw)=>{
          if(massReportIds.has(id))return {kind:"mass-report",rows:readMassPropertiesRows(raw)};
          if(dataReportIds.has(id))return {kind:"data-report",report:readDataPanelReport(raw)};
          if(visualIds.has(id)){
            const visual=readBlueprintVisualPayload(raw,(v,childId)=>nativeVisual(childId??id,v),id);
            const topology=topologyIds.get(id);
            if(curveIds.has(id)!==(visual?.kind==="curve"||visual?.kind==="curves"))return;
            if(visual?.kind==="topology"?visual.topologyKind!==topology:topology!==undefined)return;
            if((visual?.kind==="mesh")!==meshIds.has(id))return;
            return visual&&{kind:"visual",visual};
          }
          if([...visualIds].some(visual=>id.startsWith(`${visual}:item:`)))return;
          const cache=projectKernelBodyDisplayV2(id,raw);
          if(cache){
            const {bodyId,placement,positions,normals,indices,edges}=cache;
            // Do not keep the discarded native topology/pick tables in a
            // preview receipt whose world mesh never reads them.
            const local:LocalBodyPreview={bodyId,placement,positions,normals,indices,edges};
            if(pending){
              const world=previewMesh(local);
              return {kind:"body",cache:{bodyId,positions:world.positions,normals:world.normals,indices:world.indices,edges:world.edges}};
            }
            return {kind:"body",cache:local};
          }
        });
        if(!result.ok)return blank(start,[{severity:"error",message:result.error.message}]);
        if(pending){
          receipts.push(result.value);
          const {items:_,...metadata}=result.value;
          receiptWeight+=JSON.stringify(metadata).length;
        }
        for(const row of result.value.items){
          if(row.display.kind==="data-report"){
            if(row.display.report){
              dataReports.push({node:row.node,report:row.display.report});
              if(pending)receiptWeight+=JSON.stringify(row.display.report).length+row.node.length+64;
            }else diagnostics.push({node_id:row.node,severity:"warning",message:"Invalid native Blueprint data panel receipt."});
            continue;
          }
          if(row.display.kind==="mass-report"){
            if(row.display.rows){
              massReports.push({node:row.node,rows:row.display.rows});
              if(pending)receiptWeight+=JSON.stringify(row.display.rows).length+row.node.length+row.port.length+64;
            }
            else diagnostics.push({node_id:row.node,severity:"warning",message:"Invalid native Blueprint quantity report; quantities unavailable."});
            continue;
          }
          const count=row.display.kind==="body"?row.display.cache.positions.length:blueprintVisualPositionCount(row.display.visual);
          positions+=count;
          if(pending) {
            if(row.display.kind==="body"){
              const m=row.display.cache;
              receiptWeight+=3*(count+m.normals.length+m.edges.length)+m.indices.length+64;
            }else{
              const v=row.display.visual;
              receiptWeight+=3*count+64;
              if(v.kind==="curves")receiptWeight+=v.curves.length*8;
              if(v.kind==="topology")for(const member of v.members){
                receiptWeight+=member.sourceNode.length+member.sourcePort.length+16;
                for(const item of member.items)receiptWeight+=item.indices.length+item.topologyId.length+8;
              }
            }
          }
          if(positions>previewPositionBudget)
            return blank(start,[{severity:"error",message:"Exact Blueprint preview exceeds its display budget."}]);
          if(row.display.kind==="body")views.push({...row,display:row.display.cache});
          else blueprintVisuals.push({...row.display.visual,id:`gh-visual::${JSON.stringify([row.node,row.port])}`,node:row.node,port:row.port});
        }
        trees.push(...(result.value.trees??[]));
        mergePhysicsSolveReports(physicsReports,result.value.physicsReports??[]);
        for(const pin of result.value.ready)if(!visualPin(pin))readyPins.push({...pin,status:"ready"});
        for(const d of result.value.diagnostics){
          diagnostics.push({node_id:d.node,severity:"error",message:d.message});
          if(!visualPin(d))failedPins.push({node:d.node,port:d.port,status:"failed"});
        }
      }
      const meshes=views.map(row=>{
        const id=row.item===undefined?`gh-preview::${row.node}::${row.display.bodyId}`:`gh-preview::${row.node}::${row.port}::item:${row.item}`;
        const old=pending?worldMeshes.get(row.display):undefined;
        if(old?.id===id)return old;
        const mesh={...previewMesh(row.display),id};
        if(pending)worldMeshes.set(row.display,mesh);
        return mesh;
      });
      if(meshes.some(m=>m.positions.some(p=>!p.every(Number.isFinite))||m.edges.some(p=>!p.every(Number.isFinite))))
        return blank(start,[{severity:"error",message:"Blueprint world preview is not representable."}]);
      pending?.commit(diagnostics.length?undefined:receipts,receiptWeight);
      return {...blank(start,diagnostics,true),meshes,...(blueprintVisuals.length&&{blueprintVisuals:Object.freeze(blueprintVisuals)}),exactBlueprint:{complete:true,
        pins:[...readyPins,...failedPins],
        ...(trees.length&&{trees}),
        ...(physicsReports.size&&{physicsReports:Object.freeze([...physicsReports.values()])}),
        ...(massReports.length&&{massPropertiesReports:Object.freeze(massReports)}),
        ...(dataReports.length&&{dataPanelReports:Object.freeze(dataReports)}),
        visuals:views.map((row,index)=>({entityId:meshes[index].id,node:row.node,port:row.port})),
      }};
    }catch(error){
      if(!output)reuse?.reset();
      return blank(start,[{severity:"error",message:error instanceof Error?error.message:"Exact Rust Blueprint evaluation unavailable."}]);
    }
  };
  return Object.assign(evaluate,{resetPreviewReuse:()=>{reuse?.reset();worldMeshes=new WeakMap();}});
}

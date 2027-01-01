import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";

export const GH_ARC_GUID = "bb59bffc-f54c-4682-9778-f6c3fe74fce3";
export const STOCK_ARC_EXPORT = "gh.stock_arc";
export const RAD_TO_ARC_DEG = 180 / Math.PI;
type Mode = "literal" | "scalar" | "domain";
const num = (value:number):PinValue => ({kind:"Float",value});
const str = (value:string):PinValue => ({kind:"String",value});
const getMode = (node:NodeInstance):Mode|undefined => {
  const tag=node.params.gh_stock_arc_mode;
  if(node.kind==="curve.arc_plane" && tag?.kind==="String" &&
     (tag.value==="literal"||tag.value==="scalar"||tag.value==="domain")) return tag.value;
};
export function lowerStockArcs(nodes:NodeInstance[],wires:Wire[],occupied:Set<string>) {
  const byTarget=new Map(wires.filter(w=>w.to_pin==="gh_arc_angle").map(w=>[w.to_node,w]));
  const wireIds=new Set(wires.map(w=>w.id));
  function unique(stem:string,ids:Set<string>) {
    let id=stem,i=2; while(ids.has(id)) id=`${stem}:${i++}`; ids.add(id); return id;
  }
  for(const arc of nodes.slice()){
    const mode=getMode(arc), live=byTarget.get(arc.id);
    if((mode!=="domain"&&mode!=="scalar")||!live) continue;
    interface Adapter { domain?:string; start?:string; end?:string }
    const keys:Adapter={};
    const add=(role:keyof Adapter,kind:string,params:Record<string,PinValue>)=>{
      const id=unique(`stock-arc:${arc.id}:${role}`,occupied);
      keys[role]=id;
      nodes.push({id,kind,params,position:[arc.position[0]-160,arc.position[1]],label:role==="domain"?"Angle domain":"Radians → degrees"});
      return id;
    };
    const connect=(from_node:string,from_pin:string,to_node:string,to_pin:string)=>
      wires.push({id:unique(`stock-arc:${from_node}:${from_pin}:${to_pin}`,wireIds),from_node,from_pin,to_node,to_pin});
    const end=add("end","math.mul",{b:num(RAD_TO_ARC_DEG)});
    connect(end,"result",arc.id,"end_deg");
    if(mode==="scalar"){
      live.to_node=end; live.to_pin="a";
      arc.params.start_deg=num(0);
    } else {
      const start=add("start","math.mul",{b:num(RAD_TO_ARC_DEG)});
      const domain=add("domain","math.deconstruct_domain",{});
      live.to_node=domain; live.to_pin="domain";
      connect(domain,"start",start,"a");
      connect(domain,"end",end,"a");
      connect(start,"result",arc.id,"start_deg");
    }
    arc.params.gh_stock_arc_adapters=str(JSON.stringify(keys));
  }
}

/** Reconstitute only unchanged, privately-owned conversion adapters. */
export function foldStockArcs(graph:BlueprintGraph):BlueprintGraph {
  const input=new Map<string,Wire[]>(), output=new Map<string,Wire[]>();
  for(const w of graph.wires){
    const ins=input.get(w.to_node)??[]; ins.push(w); input.set(w.to_node,ins);
    const outs=output.get(w.from_node)??[]; outs.push(w); output.set(w.from_node,outs);
  }
  const nodes=new Map(graph.nodes.map(n=>[n.id,n]));
  const remove=new Set<string>(), updates=new Map<string,NodeInstance>(), restore=new Map<Wire,Wire>();
  const link=(w:Wire,id:string,from:string,to:string)=>w.to_node===id&&w.from_pin===from&&w.to_pin===to;
  for(const n of graph.nodes){
    const mode=getMode(n);
    if(!mode) continue;
    const angles=(input.get(n.id)??[]).filter(w=>w.to_pin==="start_deg"||w.to_pin==="end_deg");
    if(mode==="literal"){
      if(angles.length) continue;
    } else {
      const meta=n.params.gh_stock_arc_adapters;
      if(meta?.kind!=="String") continue;
      let ids:{domain?:string;start?:string;end?:string};
      try {ids=JSON.parse(meta.value);} catch {continue;}
      const mul=(key:string|undefined,pin:string)=>{
        if(!key) return;
        const node=nodes.get(key), ins=input.get(key)??[], outs=output.get(key)??[];
        const factor=node?.params.b;
        if(node?.kind!=="math.mul"||Object.keys(node.params).length!==1||factor?.kind!=="Float"||factor.value!==RAD_TO_ARC_DEG||
           ins.length!==1||ins[0].to_pin!=="a"||outs.length!==1||!link(outs[0],n.id,"result",pin)) return;
        return ins[0];
      };
      const end=mul(ids?.end,"end_deg");
      if(!end) continue;
      let live=end;
      if(mode==="scalar"){
        if(angles.length!==1||n.params.start_deg?.kind!=="Float"||n.params.start_deg.value!==0) continue;
      } else {
        const start=mul(ids?.start,"start_deg"), domain=nodes.get(ids?.domain??"");
        const ins=domain&&input.get(domain.id);
        if(!start||!domain||domain.kind!=="math.deconstruct_domain"||Object.keys(domain.params).length||
           angles.length!==2||ins?.length!==1||ins[0].to_pin!=="domain"||
           start.from_node!==domain.id||start.from_pin!=="start"||end.from_node!==domain.id||end.from_pin!=="end"||
           output.get(domain.id)?.length!==2) continue;
        live=ins[0]; remove.add(domain.id); remove.add(ids.start!);
      }
      remove.add(ids.end!);
      restore.set(live,{...live,to_node:n.id,to_pin:"gh_arc_angle"});
    }
    const params={...n.params};
    const a=params.start_deg,b=params.end_deg, stored=params.gh_arc_radians;
    if(a?.kind==="Float"&&b?.kind==="Float") {
      // Replay untouched original radian bits rather than converting twice.
      const useStored=stored?.kind==="Interval"&&(mode!=="literal"||
        stored.value.start*RAD_TO_ARC_DEG===a.value&&stored.value.end*RAD_TO_ARC_DEG===b.value);
      params.gh_arc_angle=useStored?stored:{kind:"Interval",value:{start:a.value/RAD_TO_ARC_DEG,end:b.value/RAD_TO_ARC_DEG}};
    }
    updates.set(n.id,{...n,kind:STOCK_ARC_EXPORT,params});
  }
  if(!updates.size) return graph;
  return {...graph,nodes:graph.nodes.filter(n=>!remove.has(n.id)).map(n=>updates.get(n.id)??n),
    wires:graph.wires.flatMap(w=>restore.get(w)??(remove.has(w.from_node)||remove.has(w.to_node)?[]:w))};
}

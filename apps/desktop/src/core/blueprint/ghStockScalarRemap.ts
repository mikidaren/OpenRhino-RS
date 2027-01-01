import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";

export const GH_REMAP_GUID = "2fcc2743-8339-4cdf-a046-a1f17439191d";
// Export-only identity, never added to the runtime catalog.
export const STOCK_REMAP_EXPORT = "gh.stock_remap_numbers";
export const REMAP_DOMAINS = ["source_domain", "target_domain"] as const;
type DomainPort = typeof REMAP_DOMAINS[number];
const bounds = { source_domain: ["in_min", "in_max"], target_domain: ["out_min", "out_max"] } as const;
const float = (value: number): PinValue => ({kind:"Float",value});
const interval = (start: number, end: number): PinValue => ({kind:"Interval",value:{start,end}});
const marker = (value: string): PinValue => ({kind:"String",value});
const number = (p: PinValue | undefined): number | undefined =>
  p?.kind === "Float" && Number.isFinite(p.value) ? p.value : undefined;

function wireAdjacency(wires: readonly Wire[]) {
  const input = new Map<string,Wire[]>(), output = new Map<string,Wire[]>();
  for (const wire of wires) {
    const ins = input.get(wire.to_node) ?? [];
    ins.push(wire); input.set(wire.to_node,ins);
    const outs = output.get(wire.from_node) ?? [];
    outs.push(wire); output.set(wire.from_node,outs);
  }
  return {input,output};
}

export const isStockRemap = (node: NodeInstance | undefined) =>
  node?.kind === "math.remap" && node.params.gh_stock_remap?.kind === "Bool" && node.params.gh_stock_remap.value;

/** Native exact math only: oriented Interval deconstruction, affine R,
 * and C clamped against target endpoints (native Clamp orders the bounds). */
export function lowerStockScalarRemaps(nodes: NodeInstance[], wires: Wire[], occupied: Set<string>) {
  const remaps = nodes.filter(isStockRemap);
  const wireIds = new Set(wires.map(w => w.id));
  const adjacency=wireAdjacency(wires);
  function unique(seed: string, used: Set<string>) {
    let id=seed, i=2;
    while(used.has(id)) id=seed+":"+i++;
    used.add(id); return id;
  }
  const connection = (from_node: string, from_pin: string, to_node: string, to_pin: string) => {
    const id=unique(`stock-remap:${from_node}:${from_pin}:${to_node}:${to_pin}`,wireIds);
    wires.push({id, from_node, from_pin, to_node, to_pin});
  };
  for(const node of remaps){
    const adapterIds: Partial<Record<DomainPort | "clip", string>> = {};
    const append = (role: DomainPort | "clip", kind: string, label: string, dx: number) => {
      const id=unique(`stock-remap:${node.id}:${role}`,occupied);
      adapterIds[role]=id;
      const helper: NodeInstance = {id,kind,label,position:[node.position[0]+dx,node.position[1]],params:{}};
      nodes.push(helper); return helper;
    };
    const clip=append("clip","math.clamp","Clipped (C)",220);
    for(const w of adjacency.output.get(node.id) ?? []) if(w.from_pin==="clipped"){
      w.from_node=clip.id;
      w.from_pin="result";
    }
    for(const role of REMAP_DOMAINS){
      const [a,b]=bounds[role];
      const input=adjacency.input.get(node.id)?.find(w=>w.to_pin===role);
      const stored=node.params[role];
      if(stored?.kind==="Interval"){
        node.params[a]=float(stored.value.start);
        node.params[b]=float(stored.value.end);
        if(role==="target_domain"){
          clip.params.min=float(stored.value.start);
          clip.params.max=float(stored.value.end);
        }
      }
      if(input){
        const helper=append(role,"math.deconstruct_domain",role==="source_domain"?"Source Domain (S)":"Target Domain (T)",-220);
        input.to_node=helper.id; input.to_pin="domain";
        connection(helper.id,"start",node.id,a);
        connection(helper.id,"end",node.id,b);
        if(role==="target_domain"){
          connection(helper.id,"start",clip.id,"min");
          connection(helper.id,"end",clip.id,"max");
        }
      }
    }
    connection(node.id,"result",clip.id,"value");
    node.params.gh_stock_remap_adapters=marker(JSON.stringify(adapterIds));
  }
}

/** Only fold intact owned adapters. Modified/shared helpers remain explicit
 * graph nodes instead of rewriting them back to a stale Grasshopper socket. */
export function foldStockScalarRemaps(graph: BlueprintGraph): BlueprintGraph {
  const removed=new Set<string>(), updates=new Map<string,NodeInstance>(), changes=new Map<Wire,Wire|null>();
  const remaps=graph.nodes.filter(isStockRemap);
  if(!remaps.length) return graph;
  const adjacency=wireAdjacency(graph.wires), nodes=new Map(graph.nodes.map(n=>[n.id,n]));
  const input=(id:string,pin?:string)=>(adjacency.input.get(id)??[]).filter(w=>pin===undefined||w.to_pin===pin);
  const output=(id:string)=>adjacency.output.get(id)??[];
  for(const node of remaps){
    const receipt=node.params.gh_stock_remap_adapters;
    if(receipt?.kind!=="String") continue;
    let ids: Partial<Record<DomainPort|"clip",string>>;
    try { ids=JSON.parse(receipt.value); } catch { continue; }
    if(!ids || typeof ids.clip!=="string") continue;
    const clip=nodes.get(ids.clip);
    if(clip?.kind!=="math.clamp") continue;
    const clipIn=input(clip.id,"value");
    if(clipIn.length!==1||clipIn[0].from_node!==node.id||clipIn[0].from_pin!=="result") continue;
    const deleting=new Set([clip.id]);
    const rewrites=new Map<Wire,Wire|null>([[clipIn[0],null]]);
    const params: NodeInstance["params"]={};
    if(node.params.value) params.value=node.params.value;
    let intact=true;
    for(const role of REMAP_DOMAINS){
      const [a,b]=bounds[role], helperId=ids[role];
      const linkedA=input(node.id,a), linkedB=input(node.id,b);
      const min=input(clip.id,"min"), max=input(clip.id,"max");
      if(typeof helperId==="string"){
        const helper=nodes.get(helperId);
        const link=helper?.kind==="math.deconstruct_domain" && input(helper.id);
        const routes=helper&&output(helper.id);
        const expected:[Wire[],string][]=[[linkedA,"start"],[linkedB,"end"]];
        if(role==="target_domain") expected.push([min,"start"],[max,"end"]);
        if(!helper||!link||!routes||link.length!==1||link[0].to_pin!=="domain"||
           routes.length!==expected.length||expected.some(([ws,p])=>ws.length!==1||ws[0].from_node!==helper.id||ws[0].from_pin!==p)){
          intact=false;break;
        }
        deleting.add(helper.id);
        rewrites.set(link[0],{...link[0],to_node:node.id,to_pin:role});
        for(const wire of routes) rewrites.set(wire,null);
        if(node.params[role]?.kind==="Interval") params[role]=node.params[role];
      } else {
        const start=number(node.params[a]),end=number(node.params[b]);
        if(linkedA.length||linkedB.length||start===undefined||end===undefined||
           (role==="target_domain"&&(min.length||max.length||number(clip.params.min)!==start||number(clip.params.max)!==end))){
          intact=false;break;
        }
        params[role]=interval(start,end);
      }
    }
    if(!intact||input(clip.id).some(w=>!rewrites.has(w))||
       output(clip.id).some(w=>w.from_pin!=="result")||
       output(node.id).some(w=>w.from_pin!=="result")) continue;
    for(const wire of output(clip.id)) rewrites.set(wire,{...wire,from_node:node.id,from_pin:"clipped"});
    for(const id of deleting) removed.add(id);
    for(const [old,next] of rewrites) changes.set(old,next);
    updates.set(node.id,{...node,kind:STOCK_REMAP_EXPORT,params});
  }
  return updates.size ? {...graph,nodes:graph.nodes.filter(n=>!removed.has(n.id)).map(n=>updates.get(n.id)??n),
    wires:graph.wires.flatMap(w=>changes.has(w)?changes.get(w)??[]:w)} : graph;
}

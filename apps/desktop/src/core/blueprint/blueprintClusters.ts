import {cloneClusterPublicParameters} from "./parameterSurface";
import type { BlueprintCluster, BlueprintClusterPort, BlueprintGraph, NodeInstance, NodeSpec, PinDef, PinDirection, PinType, Wire } from "../../types/blueprint";

const knownPinTypes: ReadonlySet<string> = new Set<PinType>([
  "Exec", "Float", "Int", "Bool", "String", "Vec3", "Plane", "Curve", "Geometry",
  "Brep", "BrepList", "NurbsCurve", "NurbsSurface", "FloatList", "BoolList",
  "Interval", "CurveList", "GeometryList", "Vec3List", "FloatTree", "BoolTree",
  "Vec3Tree", "PhysicsGoals", "EdgeRefs", "FaceRefs", "VertexRefs",
]);
const record = (x: unknown): x is Record<string, unknown> =>
  !!x && typeof x === "object" && !Array.isArray(x);
const nonEmpty = (x: unknown): x is string => typeof x === "string" && !!x.trim();
const portKey = (direction: PinDirection, nodeId: string, pinId: string) =>
  JSON.stringify([direction, nodeId, pinId]);

function withClusters(graph: BlueprintGraph, clusters: BlueprintCluster[]): BlueprintGraph {
  if (clusters.length) return { ...graph, clusters };
  const { clusters: _discard, ...rest } = graph;
  return rest;
}

/** Strictly retain authored interfaces, including disconnected ports. Never repair
 * malformed metadata by dropping the hidden graph or any canonical wires. */
export function readBlueprintClusters(
  raw: unknown, nodes: readonly NodeInstance[], wires: readonly Wire[],
): BlueprintCluster[] | undefined {
  if (raw === undefined) return undefined;
  if (!Array.isArray(raw)) throw Error("Blueprint clusters must be an array.");
  const allNodes = new Set(nodes.map((node) => node.id));
  const occupied = new Set<string>();
  const ids = new Set<string>();
  const result: BlueprintCluster[] = [];
  for (const item of raw) {
    if (!record(item) || !nonEmpty(item.id) || allNodes.has(item.id) || ids.has(item.id) ||
      !nonEmpty(item.name) || !Array.isArray(item.position) || item.position.length !== 2 ||
      !item.position.every(p => typeof p === "number" && Number.isFinite(p)) ||
      !Array.isArray(item.nodeIds) || item.nodeIds.length === 0 || !Array.isArray(item.ports))
      throw Error("Invalid Blueprint cluster record.");
    ids.add(item.id);
    const members = new Set<string>();
    for (const nodeId of item.nodeIds) {
      if (!nonEmpty(nodeId) || !allNodes.has(nodeId) || occupied.has(nodeId))
        throw Error("Blueprint cluster has missing or overlapping members.");
      occupied.add(nodeId);
      members.add(nodeId);
    }
    const ports: BlueprintClusterPort[] = [];
    const portIds = new Set<string>();
    const endpoints = new Set<string>();
    for (const rawPort of item.ports) {
      if (!record(rawPort) || !nonEmpty(rawPort.id) || !nonEmpty(rawPort.name) ||
        (rawPort.direction !== "Input" && rawPort.direction !== "Output") ||
        typeof rawPort.pinType !== "string" || !knownPinTypes.has(rawPort.pinType) ||
        !nonEmpty(rawPort.nodeId) || !members.has(rawPort.nodeId) || !nonEmpty(rawPort.pinId))
        throw Error("Invalid Blueprint cluster port.");
      const key = portKey(rawPort.direction, rawPort.nodeId, rawPort.pinId);
      if (portIds.has(rawPort.id) || endpoints.has(key)) throw Error("Duplicate Blueprint cluster port.");
      portIds.add(rawPort.id); endpoints.add(key);
      ports.push({
        id: rawPort.id, name: rawPort.name, direction: rawPort.direction,
        pinType: rawPort.pinType as PinType, nodeId: rawPort.nodeId, pinId: rawPort.pinId,
      });
    }
    result.push({ id: item.id, name: item.name, position: [item.position[0], item.position[1]],
      nodeIds: [...members], ports });
  }
  // Validate all crossing edges once, even for documents with many clusters.
  const owners = new Map<string,BlueprintCluster>(), boundary = new Map<string,Set<string>>();
  for(const cluster of result){
    for(const id of cluster.nodeIds) owners.set(id,cluster);
    boundary.set(cluster.id,new Set(cluster.ports.map(p=>portKey(p.direction,p.nodeId,p.pinId))));
  }
  for(const w of wires){
    const a=owners.get(w.from_node),b=owners.get(w.to_node);
    if(a===b)continue;
    if(a&&!boundary.get(a.id)?.has(portKey("Output",w.from_node,w.from_pin))||
       b&&!boundary.get(b.id)?.has(portKey("Input",w.to_node,w.to_pin)))
      throw Error("Blueprint cluster is missing a crossing-wire port.");
  }
  return result;
}

export function packBlueprintCluster(
  graph: BlueprintGraph, selected: readonly string[], catalog: readonly NodeSpec[],
  id: string, name: string,
): BlueprintGraph {
  const selection = new Set(selected), nodesById = new Map(graph.nodes.map(n => [n.id,n]));
  const selectedNodes = graph.nodes.filter(n => selection.has(n.id));
  if (!id || !name.trim() || nodesById.has(id) || graph.clusters?.some(c => c.id === id) ||
    selectedNodes.length === 0 || selectedNodes.length !== selection.size)
    throw Error("Select real Blueprint nodes before packing a cluster.");
  if (graph.clusters?.some(c => c.nodeIds.some(n => selection.has(n))))
    throw Error("Unpack the existing cluster before nesting or repacking its nodes.");
  const byKind = new Map(catalog.map(s => [s.kind,s]));
  const ports: BlueprintClusterPort[] = [];
  const seen = new Set<string>();
  function add(direction: PinDirection, nodeId: string, pinId: string) {
    const key = portKey(direction,nodeId,pinId);
    if (seen.has(key)) return; // fan-out is one exposed output, all actual edges remain
    const node = nodesById.get(nodeId)!;
    const spec = byKind.get(node.kind);
    const pin = (direction === "Input" ? spec?.inputs : spec?.outputs)?.find(p => p.id === pinId);
    if (!pin) throw Error(`Cannot expose unknown typed port ${node.kind}.${pinId}.`);
    seen.add(key);
    ports.push({ id: key, name: `${node.label ?? spec?.title ?? node.kind} · ${pin.name}`,
      direction, pinType: pin.pin_type, nodeId, pinId });
  }
  for (const wire of graph.wires) {
    const fromInside = selection.has(wire.from_node), toInside = selection.has(wire.to_node);
    if (fromInside === toInside) continue;
    if (fromInside) add("Output",wire.from_node,wire.from_pin);
    else add("Input",wire.to_node,wire.to_pin);
  }
  const position: [number,number] = [Infinity,Infinity];
  for(const node of selectedNodes){
    position[0]=Math.min(position[0],node.position[0]);position[1]=Math.min(position[1],node.position[1]);
  }
  const clusters = [...graph.clusters ?? [],{ id, name, position, nodeIds: selectedNodes.map(n=>n.id), ports }];
  return withClusters(graph,clusters);
}

export function unpackBlueprintCluster(graph: BlueprintGraph,id: string): BlueprintGraph {
  if (!graph.clusters?.some(c => c.id === id)) return graph;
  return withClusters(graph,graph.clusters.filter(c => c.id !== id));
}

/** During real node edits, clean up references to deleted members/ports only.
 * Metadata changes do not rewrite surviving native nodes or wire identities. */
export function pruneBlueprintClusters(graph: BlueprintGraph): BlueprintGraph {
  if (!graph.clusters?.length) return graph;
  const nodes = new Set(graph.nodes.map(n=>n.id));
  let changed = false;
  const clusters = graph.clusters.flatMap(cluster => {
    const nodeIds = cluster.nodeIds.filter(id=>nodes.has(id));
    if (nodeIds.length===cluster.nodeIds.length) return [cluster];
    changed = true;
    if (!nodeIds.length) return [];
    return [{...cluster,nodeIds,ports:cluster.ports.filter(p=>nodes.has(p.nodeId))}];
  });
  return changed?withClusters(graph,clusters):graph;
}

export function addBlueprintClusterMembers(graph: BlueprintGraph,id: string | null,nodeIds: readonly string[]): BlueprintGraph {
  if (!id || !nodeIds.length || !graph.clusters?.some(c=>c.id===id)) return graph;
  return {...graph,clusters:graph.clusters.map(c=>c.id===id?{...c,nodeIds:[...c.nodeIds,...nodeIds]}:c)};
}

export function expandBlueprintClusterSelection(graph:BlueprintGraph, ids:readonly string[]): string[] {
  const clusters=new Map((graph.clusters??[]).map(c=>[c.id,c.nodeIds]));
  const real=new Set(graph.nodes.map(n=>n.id));
  return [...new Set(ids.flatMap(id=>clusters.get(id)??(real.has(id)?[id]:[])))];
}

export interface BlueprintClusterProjection {
  nodes: readonly NodeInstance[];
  wires: readonly Wire[];
  specs: readonly NodeSpec[];
  proxyIds: ReadonlySet<string>;
  boundaryIds: ReadonlySet<string>;
}
const proxyKind = (id:string) => `editor.cluster:${id}`;
const pinDef=(p:BlueprintClusterPort,direction=p.direction): PinDef =>
  ({id:p.id,name:p.name,pin_type:p.pinType,direction});

function proxy(cluster:BlueprintCluster,id:string,position:[number,number],name:string,inputs:PinDef[],outputs:PinDef[]) {
  const kind=proxyKind(id);
  const spec:NodeSpec={kind,title:name,category:"Flow",is_pure:false,
    description:`${cluster.nodeIds.length} original Blueprint nodes`,inputs,outputs};
  const node:NodeInstance={id,kind,position,params:{},label:name};
  return {node,spec};
}

/** Draw a cluster's outer interface or its editable inner graph. This is an
 * editor projection only and must never be passed to native evaluation/Bake. */
export function projectBlueprintClusters(graph:BlueprintGraph,openId:string|null):BlueprintClusterProjection {
  const clusters=graph.clusters??[], proxyIds=new Set<string>(), boundaryIds=new Set<string>();
  if(!clusters.length) return {nodes:graph.nodes,wires:graph.wires,specs:[],proxyIds,boundaryIds};
  const active=clusters.find(c=>c.id===openId);
  const members=new Map<string,BlueprintCluster>();
  const ports=new Map<string,Map<string,BlueprintClusterPort>>();
  for(const c of clusters){for(const n of c.nodeIds)members.set(n,c);
    ports.set(c.id,new Map(c.ports.map(p=>[portKey(p.direction,p.nodeId,p.pinId),p])));}
  const getPort=(c:BlueprintCluster,dir:PinDirection,node:string,pin:string)=>{
    const p=ports.get(c.id)?.get(portKey(dir,node,pin));
    if(!p)throw Error("Blueprint cluster crossing does not have a retained port.");
    return p;
  };
  if(active){
    const nodes=graph.nodes.filter(n=>members.get(n.id)===active),specs:NodeSpec[]=[];
    const occupied=new Set([...graph.nodes.map(n=>n.id),...clusters.map(c=>c.id)]);
    function unique(prefix:string){let id=prefix,i=1;while(occupied.has(id))id=`${prefix}:${i++}`;occupied.add(id);return id;}
    const inputId=unique(active.id+":input"), outputId=unique(active.id+":output");
    let minX=active.position[0],maxX=active.position[0],minY=active.position[1];
    for(const node of nodes){minX=Math.min(minX,node.position[0]);maxX=Math.max(maxX,node.position[0]);minY=Math.min(minY,node.position[1]);}
    const inputPorts=active.ports.filter(p=>p.direction==="Input"),outputPorts=active.ports.filter(p=>p.direction==="Output");
    if(inputPorts.length){const p=proxy(active,inputId,[minX-320,minY],"Cluster Inputs",[],inputPorts.map(p=>pinDef(p,"Output")));nodes.push(p.node);specs.push(p.spec);boundaryIds.add(inputId);}
    if(outputPorts.length){const p=proxy(active,outputId,[maxX+320,minY],"Cluster Outputs",outputPorts.map(p=>pinDef(p,"Input")),[]);nodes.push(p.node);specs.push(p.spec);boundaryIds.add(outputId);}
    const wires=graph.wires.flatMap(w=>{
      const a=members.get(w.from_node)===active,b=members.get(w.to_node)===active;
      if(a&&b)return [w];if(!a&&!b)return [];
      return [a?{...w,to_node:outputId,to_pin:getPort(active,"Output",w.from_node,w.from_pin).id}:
        {...w,from_node:inputId,from_pin:getPort(active,"Input",w.to_node,w.to_pin).id}];
    });
    return {nodes,wires,specs,proxyIds,boundaryIds};
  }
  const nodes=graph.nodes.filter(n=>!members.has(n.id)),specs:NodeSpec[]=[];
  for(const c of clusters){const p=proxy(c,c.id,c.position,c.name,c.ports.filter(p=>p.direction==="Input").map(p=>pinDef(p)),
      c.ports.filter(p=>p.direction==="Output").map(p=>pinDef(p)));
    proxyIds.add(c.id);nodes.push(p.node);specs.push(p.spec);}
  const wires=graph.wires.flatMap(w=>{
    const a=members.get(w.from_node),b=members.get(w.to_node);
    if(a&&a===b)return []; // hide only internal edges from the outer presentation
    if(!a&&!b)return [w];
    return [{...w,...(a?{from_node:a.id,from_pin:getPort(a,"Output",w.from_node,w.from_pin).id}:{}),
      ...(b?{to_node:b.id,to_pin:getPort(b,"Input",w.to_node,w.to_pin).id}:{})}];
  });
  return {nodes,wires,specs,proxyIds,boundaryIds};
}

export function resolveBlueprintClusterPort(graph:BlueprintGraph,nodeId:string,pinId:string,direction:PinDirection) {
  const cluster=graph.clusters?.find(c=>c.id===nodeId);
  if(!cluster)return graph.nodes.some(n=>n.id===nodeId)?{nodeId,pinId}:null;
  const port=cluster.ports.find(p=>p.id===pinId&&p.direction===direction);
  return port?{nodeId:port.nodeId,pinId:port.pinId}:null;
}

export function duplicateBlueprintCluster(graph:BlueprintGraph,id:string,uid:(kind:"node"|"wire"|"cluster")=>string,
  {copyInternalWires=true,formulaDraftCopies}: {copyInternalWires?:boolean;formulaDraftCopies?:Map<string,string>} = {}) {

  const cluster=graph.clusters?.find(c=>c.id===id);if(!cluster)return null;
  const copies=new Map<string,string>(), members=new Set(cluster.nodeIds);
  const occupied=new Set([...graph.nodes.map(n=>n.id),...(graph.clusters??[]).map(c=>c.id),...graph.wires.map(w=>w.id)]);
  function allocate(kind:"node"|"wire"|"cluster"){
    const id=uid(kind);if(!id||occupied.has(id))throw Error("Duplicate generated Blueprint identity.");
    occupied.add(id);return id;
  }
  const nodes=graph.nodes.filter(n=>members.has(n.id)).map(n=>{
    const id=allocate("node");copies.set(n.id,id);
    return {...structuredClone(n),id,position:[n.position[0]+28,n.position[1]+28] as [number,number]};
  });
  const wires=copyInternalWires?graph.wires.flatMap(w=>members.has(w.from_node)&&members.has(w.to_node)?[
    {...w,id:allocate("wire"),from_node:copies.get(w.from_node)!,to_node:copies.get(w.to_node)!}]:[]):[];
  const cloned:BlueprintCluster={...cluster,id:allocate("cluster"),position:[cluster.position[0]+28,cluster.position[1]+28],
    nodeIds:cluster.nodeIds.map(n=>copies.get(n)!),ports:cluster.ports.map(p=>{
      const nodeId=copies.get(p.nodeId)!;return {...p,nodeId,id:portKey(p.direction,nodeId,p.pinId)};
    })};
  return {graph:cloneClusterPublicParameters(withClusters({...graph,nodes:[...graph.nodes,...nodes],wires:wires.length?[...graph.wires,...wires]:graph.wires},
    [...graph.clusters??[],cloned]),copies,id,cloned.id,()=>allocate("node"),formulaDraftCopies),clusterId:cloned.id,copies};

}

/** Move displayed nodes/proxies while preserving hidden members' relative layout. */
export function positionBlueprintClusterProjection(
  graph: BlueprintGraph, positions: ReadonlyMap<string,[number,number]>,
): BlueprintGraph {
  const members=new Map<string,[number,number]>();
  const clusters=graph.clusters?.map(cluster=>{
    const position=positions.get(cluster.id);
    if(!position)return cluster;
    const delta:[number,number]=[position[0]-cluster.position[0],position[1]-cluster.position[1]];
    for(const id of cluster.nodeIds)members.set(id,delta);
    return {...cluster,position};
  });
  const nodes=graph.nodes.map(node=>{
    const p=positions.get(node.id);
    if(p)return {...node,position:p};
    const d=members.get(node.id);
    return d?{...node,position:[node.position[0]+d[0],node.position[1]+d[1]] as [number,number]}:node;
  });
  return {...graph,nodes,...(clusters?{clusters}:{})};
}

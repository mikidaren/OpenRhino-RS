// Plan one exact Blueprint preview edit from the native publication, not a
// render ID. The host stages the draft and owns confirmation/history.
import type {BlueprintGraph,EvaluationResult,NodeInstance,NodeSpec,Wire,Vec3} from "../../types/blueprint";
import {exactBlueprintOutputInputPin,sameExactBlueprintOutput} from "./exactBlueprintOutputPins";
import {sameEvaluationInputs} from "./evaluationRuntime";
import {buildCatalog} from "./catalog";
import {nativeTypedPortsCompatible} from "./nativeTypedPorts";
type Port = Readonly<{node:string;port:string}>;
export type ExactBodyMoveReceipt = Readonly<{
  // Same opaque publication reference throughout pointer-down, preview and apply.
  publication: object;
  // A graph snapshot held by that publication, not a reshaped copy.
  graph: BlueprintGraph;
  source: Port;
  kind: "native-body";
  cardinality: "single" | "group";
  // Wire ID from the actual selected sink. The adapter must not select one
  // among multiple visibly identical sink routes without user intent.
  sinkWire?: string;
  /** If one native display represents several visible exact sinks, move them
   * together rather than guessing a single route. */
  sinkWires?: readonly string[];
  aliases?: readonly string[];
}>;
/** Resolve a picked mesh only through its actual Rust publication. The render
 * id is temporary and never becomes a native document object identifier. */
export function readExactBodyMoveReceipt(graph:BlueprintGraph,visible:EvaluationResult|null,
  current:Readonly<{graph:BlueprintGraph;result:EvaluationResult}>|null,entityId:string):ExactBodyMoveReceipt|undefined {
  const published=current?.result;
  if(!current||!sameEvaluationInputs(graph,current.graph)||!visible||visible!==published||!published?.exactBlueprint)return;
  const visual=published.exactBlueprint.visuals?.filter(v=>v.entityId===entityId)??[];
  if(visual.length!==1||published.meshes.filter(m=>m.id===entityId).length!==1)return;
  const {node,port}=visual[0]!;
  const pins=published.exactBlueprint.pins.filter(p=>p.node===node&&p.port===port);
  if(pins.length!==1||pins[0]!.status!=="ready")return;
  const pin=pins[0]!;
  const source=graph.nodes.find(n=>n.id===node);
  if(!source)return;
  const sinks=graph.wires.filter(w=>w.from_node===node&&(sameExactBlueprintOutput(source.kind,w.from_pin,port)||pin.aliases?.includes(w.from_pin))&&
    graph.nodes.some(n=>n.id===w.to_node&&n.preview!==false&&exactBlueprintOutputInputPin(n.kind)===w.to_pin));
  return {graph,publication:current,source:{node,port},kind:"native-body",
    cardinality:pin.memberCount===undefined?"single":"group",aliases:pin.aliases,...(sinks.length===1?{sinkWire:sinks[0]!.id}:sinks.length>1?{sinkWires:sinks.map(w=>w.id)}:{})};
}
type Request = Readonly<{
  mode:"linked"|"independent";
  graph:BlueprintGraph;
  publication:object;
  receipt:ExactBodyMoveReceipt;
  offset:Vec3;
  catalog?:ReadonlyMap<string,NodeSpec>;
  // Allocated once per gesture and reused across drag frames.
  ids:Readonly<{node:string;wire:string}>;
}>;
type Plan =
 | {kind:"unchanged"}
 | {kind:"unavailable";reason:"stale"|"address"|"group"|"sink"|"invalid-motion"|"collision"}
 | {kind:"linked";base:BlueprintGraph;draft:BlueprintGraph;output:Port}
 | {kind:"independent";base:BlueprintGraph;temporary:BlueprintGraph;output:Port};

const has = (x:Vec3) => Number.isFinite(x.x)&&Number.isFinite(x.y)&&Number.isFinite(x.z);
const same = (a:Wire,p:Port,kind:string) => a.from_node===p.node&&sameExactBlueprintOutput(kind,a.from_pin,p.port);
const geometry = "geometry";
let defaultCatalog:ReadonlyMap<string,NodeSpec>|undefined;
const fail = (reason: Extract<Plan,{kind:"unavailable"}>["reason"]) => ({kind:"unavailable",reason} as const);
function authoredOffset(node: NodeInstance):Vec3|undefined {
  const pin=node.params.offset as {kind?:unknown;value?:Vec3}|undefined;
  if(pin===undefined) return {x:0,y:0,z:0};
  return pin?.kind==="Vec3" && pin.value && has(pin.value) ? pin.value:undefined;
}

export function planPreviewMove(r:Request):Plan {
  const {graph,receipt,mode,ids,offset}=r;
  if(receipt.graph!==graph || receipt.publication!==r.publication) return fail("stale");
  if(receipt.cardinality!=="single")return fail("group");
  if(!has(offset))return fail("invalid-motion");
  if(offset.x===0&&offset.y===0&&offset.z===0)return {kind:"unchanged"};
  const source=graph.nodes.find(n=>n.id===receipt.source.node);
  if(!source||!receipt.source.port)return fail("address");
  const consumers=graph.wires.filter(w=>same(w,receipt.source,source.kind)||w.from_node===source.id&&receipt.aliases?.includes(w.from_pin));
  const sinkIds=receipt.sinkWires??(receipt.sinkWire===undefined?[]:[receipt.sinkWire]);
  const sinks=consumers.filter(w=>sinkIds.includes(w.id));
  if(mode==="linked"&&sinkIds.length) {
    if(sinks.length!==sinkIds.length||sinks.some(sink=>{
      const sinkNode=graph.nodes.find(n=>n.id===sink.to_node);
      return !sinkNode||exactBlueprintOutputInputPin(sinkNode.kind)!==sink.to_pin||
        graph.wires.filter(w=>w.to_node===sink.to_node&&w.to_pin===sink.to_pin).length!==1;
    }))return fail("sink");
  } else if(mode==="linked"&&consumers.length) {
    // Not terminal and no explicit output-sink ownership was witnessed.
    return fail("sink");
  }
  // #1502 exposes exact native aliases and certified stock Transform routes.
  const catalog=r.catalog??(defaultCatalog??=new Map(buildCatalog().map(n=>[n.kind,n])));
  const outputs=catalog.get(source.kind)?.outputs;
  const equivalent=(p:string)=>sameExactBlueprintOutput(source.kind,p,receipt.source.port)||receipt.aliases?.includes(p);
  const sourcePin=outputs?.find(p=>p.pin_type==="Geometry"&&equivalent(p.id))??
    outputs?.find(p=>equivalent(p.id)&&nativeTypedPortsCompatible({nodeKind:"transform.move",pinId:geometry,pinType:"Geometry"},
      {nodeKind:source.kind,pinId:p.id,pinType:p.pin_type}));
  if(!sourcePin)return fail("address");
  const moveKind="transform.move",moveInput=geometry;
  const make = (nodes:NodeInstance[], wires:Wire[]): BlueprintGraph =>
    ({...graph,nodes,wires});

  // Reuse an unshared terminal Move whose offset is authored as a literal,
  // not externally driven. An unrelated consumer never gets displaced.
  const literal=authoredOffset(source);
  const geometrySources=graph.wires.filter(w=>w.to_node===source.id&&w.to_pin===moveInput);
  const canReuse=mode==="linked"&&source.kind===moveKind&&
    geometrySources.length===1&&consumers.length===sinks.length&&
    !graph.wires.some(w=>w.to_node===source.id&&w.to_pin==="offset")&&literal!==undefined;
  if(canReuse) {
    const next={x:literal.x+offset.x,y:literal.y+offset.y,z:literal.z+offset.z};
    if(!has(next))return fail("invalid-motion");
    const edited:NodeInstance={...source,params:{...source.params,offset:{kind:"Vec3",value:next}}};
    return {kind:"linked",base:graph,draft:make(graph.nodes.map(n=>n===source?edited:n),graph.wires),output:receipt.source};
  }
  if(!ids.node||!ids.wire||graph.nodes.some(n=>n.id===ids.node)||graph.clusters?.some(c=>c.id===ids.node)||graph.wires.some(w=>w.id===ids.wire))return fail("collision");
  const output={node:ids.node,port:geometry};
  const move: NodeInstance={id:ids.node,kind:moveKind,position:[source.position[0]+220,source.position[1]],params:{offset:{kind:"Vec3",value:{...offset}}}};
  const input: Wire={id:ids.wire,from_node:source.id,from_pin:sourcePin.id,to_node:move.id,to_pin:moveInput};
  const sourceCluster=graph.clusters?.find(c=>c.nodeIds.includes(source.id));
  const draft=(wires:Wire[]):BlueprintGraph=>{
    const next=make([...graph.nodes,move],wires);
    if(!sourceCluster)return next;
    // Keep a new modifier inside its source component. Moving an internal
    // body must not invent a crossing wire with no retained interface.
    const memberIds=[...sourceCluster.nodeIds,move.id];
    const members=new Set(memberIds);
    let ports=sourceCluster.ports;
    if(wires.some(w=>w.from_node===move.id&&!members.has(w.to_node))){
      const movedPorts=ports.filter(p=>p.direction==="Output"&&p.nodeId===source.id&&
        sinks.some(w=>w.from_pin===p.pinId&&!members.has(w.to_node)));
      const retained=movedPorts.length===1&&!wires.some(w=>w.from_node===source.id&&
        w.from_pin===movedPorts[0].pinId&&!members.has(w.to_node))?movedPorts[0]:undefined;
      // The native Move output is the catalog's Geometry port.
      const exposed={id:retained?.id??JSON.stringify(["Output",move.id,geometry]),
        name:retained?.name??"Move · Geometry",direction:"Output" as const,
        pinType:"Geometry" as const,nodeId:move.id,pinId:geometry};
      ports=retained?ports.map(p=>p===retained?exposed:p):[...ports,exposed];
    }
    return {...next,clusters:graph.clusters!.map(c=>c===sourceCluster?{...c,nodeIds:memberIds,ports}:c)};
  };
  if(mode==="independent"){
    // Execute only output, in one native Bake CAS. No live graph publication.
    return {kind:"independent",base:graph,temporary:draft([...graph.wires,input]),output};
  }
  return {kind:"linked",base:graph,draft:draft([
    ...graph.wires.map(w=>sinks.includes(w)?{...w,from_node:move.id,from_pin:geometry}:w),input,
  ]),output};
}

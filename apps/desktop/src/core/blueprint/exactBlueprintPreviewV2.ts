import {readPhysicsSolveReports,type PhysicsSolveReport} from "./physicsSolveReports";
import type {BlueprintTreeRange,BlueprintTreeReceipt} from "../../types/blueprint";
import {exactBlueprintOutputInputPin,exactBlueprintStaticAliasPair,sameExactBlueprintOutput,MAX_EXACT_BLUEPRINT_BODIES} from "./exactBlueprintOutputPins";

type Pin=Readonly<{node:string;port:string;body:string}>;
type Graph=Readonly<{
  nodes:readonly Readonly<{id:string;kind:string;preview?:boolean}>[];
  wires:readonly Readonly<{from_node:string;from_pin:string;to_node:string;to_pin:string}>[];
}>;
type Outcome<T>={ok:true;value:T}|{ok:false;error:{code:string;message:string}};
type Request<G extends Graph>=Readonly<{graph:G;outputs:readonly Pin[];chordTolerance:number}>;
const fail=(code:string,message:string)=>({ok:false,error:{code,message}} as const);
const record=(v:unknown):v is Record<string,unknown>=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const valid=(v:unknown):v is string=>typeof v==="string"&&!!v.trim()&&
  new TextEncoder().encode(v).length<=256&&!/\p{Cc}/u.test(v);
const key=(node:string,port:string)=>JSON.stringify([node,port]);
const ARRAY2D_ALIAS_PAIR:readonly string[]=Object.freeze(["geometry","list"]);
export type ExactBlueprintPreviewDiagnosticV2 = Readonly<{
  node: string;
  port: string;
  body: string;
  message: string;
}>;
export type ExactBlueprintPreviewResultV2<Display> = Readonly<{
  items: readonly Readonly<{node: string; port: string; item?: number; display: Display}>[];
  ready: readonly Readonly<{node:string;port:string;memberCount?:number;aliases?:readonly string[]}>[];
  diagnostics: readonly ExactBlueprintPreviewDiagnosticV2[];
  partial: boolean;
  trees?: readonly BlueprintTreeReceipt[];
  physicsReports?:readonly PhysicsSolveReport[];
}>;

/** Derive terminal, visible body pins from declared Rust catalogue ports, not
 * graph label, viewport object name, or mesh indices. Explicit sink nodes may
 * refer to the actual wired *source* address; the sink never authors a body. */
export function exactBlueprintPreviewRequestV2<G extends Graph>(
  graph:G,declaredBodyPorts:(kind:string)=>readonly string[],chordTolerance:number,
  isExplicitSink:(kind:string)=>boolean=()=>true,
  declaredVisualPorts?:(kind:string)=>readonly string[],
  supportedVisualPorts?:(kind:string)=>readonly string[],
  focus?:Readonly<{node:string;port:string}>,
):Outcome<Request<G>>{
  if(!Number.isFinite(chordTolerance)||chordTolerance<=0)return fail("invalidTolerance","Invalid Blueprint preview tolerance.");
  const nodes=new Map(graph.nodes.map(node=>[node.id,node]));
  if(nodes.size!==graph.nodes.length||graph.nodes.some(node=>!valid(node.id)))
    return fail("invalidGraph","Blueprint has an invalid or duplicate node ID.");
  const connected=new Set<string>(),exposed=new Set<string>();
  for(const wire of graph.wires){
    const to=nodes.get(wire.to_node),from=nodes.get(wire.from_node);
    if(!to||!from)return fail("invalidGraph","Blueprint has a dangling wire.");
    const address=key(wire.from_node,wire.from_pin);
    // Inspecting typed data is not consuming its original viewport preview.
    if(to.kind!=="output.data_panel")connected.add(address);
    const sinkPin=exactBlueprintOutputInputPin(to.kind)??(supportedVisualPorts&&to.kind==="output.curve_preview"?"curve":undefined);
    if(sinkPin&&to.preview!==false&&isExplicitSink(to.kind)&&wire.to_pin===sinkPin)exposed.add(address);
  }
  const isTerminal=(address:string)=>!connected.has(address)||exposed.has(address);
  const outputs:Pin[]=[];
  let hasHiddenOutput=false;
  for(const node of graph.nodes){
    const ports=[...declaredBodyPorts(node.kind),...(supportedVisualPorts?.(node.kind)??[])],seen=new Set<string>();
    for(const port of ports){
      if(!valid(port)||seen.has(port))return fail("invalidCatalog","Invalid Blueprint output port.");
      seen.add(port);
      const aliases=ports.filter(p=>sameExactBlueprintOutput(node.kind,p,port));
      const chosen=aliases.find(p=>exposed.has(key(node.id,p))) ??
        (aliases.some(p=>connected.has(key(node.id,p)))?undefined:aliases[0]);
      if(aliases.length>1&&chosen!==port)continue;
      // The ordered List output always represents Array2D. If both ports
      // are visible, request it once. Only a native evaluated merge=true
      // group receipt may later authorize the geometry port as an alias.
      if(node.kind==="list.array_2d"&&port==="geometry"&&ports.includes("list")&&isTerminal(key(node.id,"list")))continue;
      // Collect Geometry's ordered List is the native output. Its legacy
      // merged display Geometry is not a second authored native body.
      if(node.kind==="list.collect_geometry"&&port==="geometry"&&ports.includes("list")&&
        !exposed.has(key(node.id,"geometry")))continue;
      const address=key(node.id,port);
      // An explicit topology selection remains inspectable when its current
      // native reference output also drives a downstream solid feature.
      const selectionVisual=(node.kind==="brep.select_edges"&&port==="edges"||node.kind==="brep.select_faces"&&port==="faces")
        &&supportedVisualPorts?.(node.kind).includes(port);
      if(!isTerminal(address)&&!selectionVisual)continue;
      if(node.preview===false&&node.kind!=="output.data_panel"){hasHiddenOutput=true;continue;}
      if(focus&&(node.id!==focus.node||port!==focus.port))continue;
      if(outputs.length===MAX_EXACT_BLUEPRINT_BODIES)return fail("outputLimit","Exact Blueprint preview exceeds native body capacity.");
      // Ephemeral request-correlation ID; never use it as an authoring ID.
      outputs.push(Object.freeze({node:node.id,port,body:"blueprint-preview:"+(outputs.length+1)}));
    }
  }
  if(!outputs.length){
    if(focus)return fail("noExactOutputs","The selected Blueprint output is no longer present.");
    // Only use the full visual-pin catalogue to distinguish silence on
    // purpose from a visible terminal which has no native body port.
    const visibleTerminal=declaredVisualPorts&&(
      graph.nodes.some(node=>node.preview!==false&&
        declaredVisualPorts(node.kind).some(port=>isTerminal(key(node.id,port))))||
      graph.wires.some(w=>nodes.get(w.from_node)?.preview!==false&&exposed.has(key(w.from_node,w.from_pin)))
    );
    if(!hasHiddenOutput||visibleTerminal)
      return fail("noExactOutputs","No visible exact Blueprint body outputs. Symbolic, scalar-only, or unsupported graphs do not produce exact preview geometry.");
  }
  return {ok:true,value:Object.freeze({graph,outputs:Object.freeze(outputs),chordTolerance})};
}

export function readExactBlueprintPreviewResultV2<G extends Graph,Display>(
  raw:string,request:Request<G>,project:(body:string,display:unknown)=>Display|undefined,
):Outcome<ExactBlueprintPreviewResultV2<Display>>{
  let reply:unknown;
  try{reply=JSON.parse(raw);}catch{return fail("invalidReply","Invalid exact Blueprint response.");}
  if(record(reply)&&reply.ok===false&&record(reply.error)&&typeof reply.error.code==="string"&&typeof reply.error.message==="string")
    return fail(reply.error.code,reply.error.message);
  if(!record(reply)||reply.ok!==true||!Array.isArray(reply.views))
    return fail("invalidReply","Exact Blueprint response did not account for all outputs.");
  const planned=new Map(request.outputs.map(p=>[p.body,p]));
  const groups=new Map<string,readonly string[]>();
  const aliasPorts=new Map<string,readonly string[]>(),aliasOf=new Map<string,string>();
  const graphKinds=new Map(request.graph.nodes.map(n=>[n.id,n.kind]));
  const trees:BlueprintTreeReceipt[]=[];
  const addresses=new Set<string>();
  if(reply.groups!==undefined){
    if(!Array.isArray(reply.groups))return fail("invalidReply","Invalid exact Blueprint output groups.");
    for(const group of reply.groups){
      if(!record(group)||typeof group.body!=="string"||!planned.has(group.body)||groups.has(group.body)||
        !Array.isArray(group.members)||group.members.length>MAX_EXACT_BLUEPRINT_BODIES)
        return fail("invalidReply","Exact Blueprint response has a foreign or duplicate output group.");
      const pin=planned.get(group.body)!;
      const kind=graphKinds.get(pin.node);
      // Only these native receipts publish evaluated alias groups. Array2D
      // must remain conditional on merge=true; the two Diagrid pairs own
      // different physical members even when both belong to one node.
      const names=kind==="list.array_2d"&&ARRAY2D_ALIAS_PAIR.includes(pin.port)?ARRAY2D_ALIAS_PAIR:
        kind==="nurbs.extrude"||kind==="panel.diagrid_brep"?exactBlueprintStaticAliasPair(kind,pin.port):undefined;
      if(group.aliases!==undefined){
        if(!names||!Array.isArray(group.aliases)||group.aliases.length!==names.length||
            !(group.aliases as unknown[]).every(a=>typeof a==="string"&&names.includes(a))||
            new Set(group.aliases).size!==names.length||group.aliasOf!==undefined)
          return fail("invalidReply","Invalid evaluated Blueprint output aliases.");
        aliasPorts.set(group.body,names);
      }
      if(group.aliasOf!==undefined){
        if(!names||typeof group.aliasOf!=="string"||group.aliasOf===group.body||group.members.length||group.branches!==undefined)
          return fail("invalidReply","Invalid Blueprint alias group.");
        aliasOf.set(group.body,group.aliasOf);
      }
      const members:string[]=[];
      for(const [index,member] of group.members.entries()){
        if(typeof member!=="string"||member!==`${group.body}:item:${index}`||planned.has(member)||addresses.has(member))
          return fail("invalidReply","Exact Blueprint response has a foreign or duplicate group item.");
        addresses.add(member);
        members.push(member);
      }
      if(group.branches!==undefined){
        if(!Array.isArray(group.branches))return fail("invalidReply","Invalid exact Blueprint tree branch list.");
        let start=0;
        const paths=new Set<string>(),branches:BlueprintTreeRange[]=[];
        for(const branch of group.branches){
          if(!record(branch)||!Array.isArray(branch.path)||!branch.path.every((p:unknown)=>
            typeof p==="number"&&Number.isInteger(p)&&p>=-2147483648&&p<=2147483647)||
            branch.start!==start||typeof branch.count!=="number"||!Number.isInteger(branch.count)||
            branch.count<0||branch.count>members.length-start)
            return fail("invalidReply","Invalid exact Blueprint tree branch range.");
          const path=branch.path as number[],key=JSON.stringify(path);
          if(paths.has(key))return fail("invalidReply","Duplicate exact Blueprint tree path.");
          paths.add(key);
          branches.push(Object.freeze({path:Object.freeze([...path]),start,count:branch.count}));
          start+=branch.count;
        }
        if(start!==members.length)return fail("invalidReply","Exact Blueprint tree ranges do not cover all members.");
        const pin=planned.get(group.body)!;
        trees.push(Object.freeze({node:pin.node,port:pin.port,branches:Object.freeze(branches)}));
      }
      groups.set(group.body,members);
    }
    for(const [body,owner] of aliasOf){
      const a=planned.get(body),b=planned.get(owner);
      if(!a||!b||a.node!==b.node||a.port===b.port||!aliasPorts.get(owner)?.includes(a.port)||!groups.has(owner))
        return fail("invalidReply","Foreign Blueprint alias group.");
    }
    const owners=new Set<string>();
    for(const [body,names] of aliasPorts){
      const pin=planned.get(body)!;
      const ownerKey=key(pin.node,names[0]);
      if(owners.has(ownerKey)||request.outputs.some(other=>other.body!==body&&other.node===pin.node&&
        names.includes(other.port)&&aliasOf.get(other.body)!==body))
        return fail("invalidReply","Duplicate native Blueprint alias ownership.");
      owners.add(ownerKey);
    }
  }
  for(const pin of request.outputs)if(!groups.has(pin.body))addresses.add(pin.body);
  const seen=new Map<string,Display>();
  for(const row of reply.views){
    if(!record(row)||typeof row.entityId!=="string"||!addresses.has(row.entityId)||seen.has(row.entityId))
      return fail("invalidReply","Exact Blueprint response has a foreign or duplicate output ID.");
    if(record(row.display)&&row.display.status==="unavailable")
      return fail("displayUnavailable","Rust evaluated the Blueprint output but its exact preview is unavailable.");
    const view=project(row.entityId,row.display);
    if(view===undefined)return fail("invalidReply","Invalid Rust Blueprint display buffer.");
    seen.set(row.entityId,view);
  }
  const diagnostics:ExactBlueprintPreviewDiagnosticV2[]=[];
  const failed=new Set<string>();
  if(reply.partial===true){
    if(!Array.isArray(reply.diagnostics))
      return fail("invalidReply","Exact Blueprint partial response is missing diagnostics.");
    if(!reply.diagnostics.length)
      return fail("invalidReply","Exact Blueprint response did not account for all outputs.");
    for(const row of reply.diagnostics){
      if(!record(row)||typeof row.body!=="string"||typeof row.message!=="string")
        return fail("invalidReply","Exact Blueprint response has an invalid diagnostic.");
      const pin=planned.get(row.body);
      if(!pin||row.node!==pin.node||row.port!==pin.port||failed.has(row.body)||
        groups.has(row.body)||seen.has(row.body))
        return fail("invalidReply","Exact Blueprint diagnostic has a foreign, duplicate or ready output pin.");
      failed.add(row.body);
      diagnostics.push(Object.freeze({node:pin.node,port:pin.port,body:row.body,message:row.message}));
    }
  }else if(reply.partial!==undefined||reply.diagnostics!==undefined){
    return fail("invalidReply","Invalid exact Blueprint partial reply.");
  }
  const items:Array<{node:string;port:string;item?:number;display:Display}>=[];
  const ready:Array<{node:string;port:string;memberCount?:number;aliases?:readonly string[]}>=[];
  for(const {node,port,body} of request.outputs){
    if(failed.has(body)||aliasOf.has(body))continue;
    const members=groups.get(body);
    if(members){
      if(!members.every(id=>seen.has(id)))return fail("invalidReply","Exact Blueprint group did not return every item.");
      for(const [item,id] of members.entries())items.push(Object.freeze({node,port,item,display:seen.get(id)!}));
      if(members.length)ready.push(Object.freeze({node,port,memberCount:members.length,...(aliasPorts.has(body)&&{aliases:aliasPorts.get(body)!})}));
    }else{
      if(!seen.has(body))return fail("invalidReply","Exact Blueprint response did not account for all outputs.");
      items.push(Object.freeze({node,port,display:seen.get(body)!}));
      ready.push(Object.freeze({node,port}));
    }
  }
  const physicsReports=readPhysicsSolveReports(reply.physicsReports,new Set(request.graph.nodes.filter(n=>n.kind==="physics.solve"&&n.preview!==false).map(n=>n.id)));
  return {ok:true,value:Object.freeze({
    ...(physicsReports.length&&{physicsReports:Object.freeze(physicsReports)}),
    items:Object.freeze(items),ready:Object.freeze(ready),diagnostics:Object.freeze(diagnostics),partial:reply.partial===true,
    ...(trees.length&&{trees:Object.freeze(trees)}),
  })};
}

/** Project a stateless exact-evaluation response; callers supply the shared
 * Rust BodyDisplay validator. Never fabricate a committed read/lease. */
export function readExactBlueprintPreviewV2<G extends Graph,Display>(
  raw:string,request:Request<G>,project:(body:string,display:unknown)=>Display|undefined,
):Outcome<readonly Readonly<{node:string;port:string;display:Display}>[]>{
  const result=readExactBlueprintPreviewResultV2(raw,request,project);
  return result.ok?{ok:true,value:result.value.items}:result;
}

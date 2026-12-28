import {exactBlueprintOutputInputPin,sameExactBlueprintOutput} from "./exactBlueprintOutputPins";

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
export type ExactBlueprintPreviewDiagnosticV2 = Readonly<{
  node: string;
  port: string;
  body: string;
  message: string;
}>;
export type ExactBlueprintPreviewResultV2<Display> = Readonly<{
  items: readonly Readonly<{node: string; port: string; display: Display}>[];
  diagnostics: readonly ExactBlueprintPreviewDiagnosticV2[];
  partial: boolean;
}>;

/** Derive terminal, visible body pins from declared Rust catalogue ports, not
 * graph label, viewport object name, or mesh indices. Explicit sink nodes may
 * refer to the actual wired *source* address; the sink never authors a body. */
export function exactBlueprintPreviewRequestV2<G extends Graph>(
  graph:G,declaredBodyPorts:(kind:string)=>readonly string[],chordTolerance:number,
  isExplicitSink:(kind:string)=>boolean=()=>true,
  declaredVisualPorts?:(kind:string)=>readonly string[],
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
    connected.add(address);
    const sinkPin=exactBlueprintOutputInputPin(to.kind);
    if(sinkPin&&to.preview!==false&&isExplicitSink(to.kind)&&wire.to_pin===sinkPin)exposed.add(address);
  }
  const isTerminal=(address:string)=>!connected.has(address)||exposed.has(address);
  const outputs:Pin[]=[];
  let hasHiddenOutput=false;
  for(const node of graph.nodes){
    const ports=declaredBodyPorts(node.kind),seen=new Set<string>();
    const loftAliases=sameExactBlueprintOutput(node.kind,"geometry","brep")
      ? ports.filter(p=>sameExactBlueprintOutput(node.kind,p,"geometry")) : [];
    const loftPort=loftAliases.find(p=>exposed.has(key(node.id,p))) ??
      (loftAliases.some(p=>connected.has(key(node.id,p)))?undefined:loftAliases[0]);
    for(const port of ports){
      if(!valid(port)||seen.has(port))return fail("invalidCatalog","Invalid Blueprint output port.");
      seen.add(port);
      if(loftAliases.includes(port)&&port!==loftPort)continue;
      const address=key(node.id,port);
      if(!isTerminal(address))continue;
      if(node.preview===false){hasHiddenOutput=true;continue;}
      if(outputs.length===256)return fail("outputLimit","Exact Blueprint preview exceeds 256 outputs.");
      // Ephemeral request-correlation ID; never use it as an authoring ID.
      outputs.push(Object.freeze({node:node.id,port,body:"blueprint-preview:"+(outputs.length+1)}));
    }
  }
  if(!outputs.length){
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
  const ids=new Set(request.outputs.map(p=>p.body));
  const seen=new Map<string,Display>();
  for(const row of reply.views){
    if(!record(row)||typeof row.entityId!=="string"||!ids.has(row.entityId)||seen.has(row.entityId))
      return fail("invalidReply","Exact Blueprint response has a foreign or duplicate output ID.");
    if(record(row.display)&&row.display.status==="unavailable")
      return fail("displayUnavailable","Rust evaluated the Blueprint output but its exact preview is unavailable.");
    const view=project(row.entityId,row.display);
    if(view===undefined)return fail("invalidReply","Invalid Rust Blueprint display buffer.");
    seen.set(row.entityId,view);
  }
  const items=request.outputs.flatMap(({node,port,body})=>{
    const display=seen.get(body);
    return display===undefined?[]:[Object.freeze({node,port,display})];
  });
  const diagnostics:ExactBlueprintPreviewDiagnosticV2[]=[];
  if(reply.partial===true){
    if(!Array.isArray(reply.diagnostics))
      return fail("invalidReply","Exact Blueprint partial response is missing diagnostics.");
    const diagnosticBodies=new Set<string>();
    for(const row of reply.diagnostics){
      if(!record(row)||typeof row.node!=="string"||typeof row.port!=="string"||
        typeof row.body!=="string"||typeof row.message!=="string")
        return fail("invalidReply","Exact Blueprint response has an invalid diagnostic.");
      if(!ids.has(row.body)||seen.has(row.body)||diagnosticBodies.has(row.body))
        return fail("invalidReply","Exact Blueprint diagnostic has a foreign or duplicate output ID.");
      diagnosticBodies.add(row.body);
      diagnostics.push(Object.freeze({node:row.node,port:row.port,body:row.body,message:row.message}));
    }
    if(seen.size+diagnosticBodies.size!==ids.size||diagnosticBodies.size===0)
      return fail("invalidReply","Exact Blueprint response did not account for all outputs.");
    const requested=new Map(request.outputs.map(p=>[p.body,p]));
    for(const d of diagnostics){
      const pin=requested.get(d.body)!;
      if(d.node!==pin.node||d.port!==pin.port)
        return fail("invalidReply","Exact Blueprint diagnostic has a foreign output pin.");
    }
    return {ok:true,value:Object.freeze({items:Object.freeze(items),diagnostics:Object.freeze(diagnostics),partial:true})};
  }
  if(reply.partial!==undefined||seen.size!==ids.size)
    return fail("invalidReply","Exact Blueprint response did not account for all outputs.");
  return {ok:true,value:Object.freeze({items:Object.freeze(items),diagnostics:Object.freeze([]),partial:false})};
}

/** Project a stateless exact-evaluation response; callers supply the shared
 * Rust BodyDisplay validator. Never fabricate a committed read/lease. */
export function readExactBlueprintPreviewV2<G extends Graph,Display>(
  raw:string,request:Request<G>,project:(body:string,display:unknown)=>Display|undefined,
):Outcome<readonly Readonly<{node:string;port:string;display:Display}>[]>{
  const result=readExactBlueprintPreviewResultV2(raw,request,project);
  return result.ok?{ok:true,value:result.value.items}:result;
}

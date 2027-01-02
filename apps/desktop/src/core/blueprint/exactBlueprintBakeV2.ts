import {exactBlueprintOutputInputPin,sameExactBlueprintOutput,MAX_EXACT_BLUEPRINT_BODIES} from "./exactBlueprintOutputPins";
import type {ExactDocumentLayerV2} from "../../app/exactDocumentEditV2";

// The transport adapter normalizes its Rust reply into these routing fields.
// Geometry buffers, labels and scalar results never decide bake ownership.
type Pin=Readonly<{node:string;port:string;status:"ready"|"failed";memberCount?:number;aliases?:readonly string[]}>;
export type PublishedExactBlueprintV2<Graph>=Readonly<{
  graph:Graph; evaluationRevision:number; complete:boolean; pins:readonly Pin[];
}>;
type Lease=Readonly<{documentId:string;revision:number}>;
type Address=Pick<Pin,"node"|"port">;
export type ExactBlueprintBakeSelectionV2=Readonly<{kind:"all"}|{kind:"selected";nodeIds:readonly string[]}>;
type Target=Readonly<{kind:"all"}|{kind:"node";node:string}|({kind:"pin"}&Address)|{kind:"pins";pins:readonly Address[]}>;
type RoutedGraph=Readonly<{nodes:readonly Readonly<{id:string;kind:string}>[];
  wires:readonly Readonly<{to_node:string;to_pin:string;from_node:string;from_pin:string}>[]}>;
type Output=Readonly<{node:string;port:string;body:string;item?:number}>;
type AuthoredLayer=Readonly<{id:string;objects:readonly string[];create?:ExactDocumentLayerV2}>;
type Refusal="stale"|"unavailable"|"empty"|"ambiguous"|"limit"|"invalidBodyId";
type Prepared<Graph>={
  kind:"ready";lease:Lease;request:Readonly<{graph:Graph;outputs:readonly Output[];layer?:AuthoredLayer}>;
} | {kind:"rejected";reason:Refusal};

const id=(text:string)=>!!text.trim()&&new TextEncoder().encode(text).length<=256&&!/\p{Cc}/u.test(text);
const revision=(r:number)=>Number.isSafeInteger(r)&&r>=0;
const key=({node,port}:Address)=>JSON.stringify([node,port]);

/** The caller must recheck both live publication and document lease if it awaits
 * after preparation. Use Rust to re-evaluate the exact graph and native-capacity
 * selected ports in one CAS transaction. Never send preview geometry as input. */
export function prepareExactBlueprintBakeV2<Graph>(
  rendered:PublishedExactBlueprintV2<Graph>|null,current:PublishedExactBlueprintV2<Graph>|null,
  target:Target,lease:Lease|undefined,mintBody:(node:string,port:string,item?:number)=>string,
  activeLayer?:Readonly<{id:string;create?:ExactDocumentLayerV2;mintObject:()=>string}>,
):Prepared<Graph>{
  const reject=(reason:Refusal):Prepared<Graph>=>({kind:"rejected",reason});
  if(!rendered||rendered!==current||!revision(rendered.evaluationRevision)||!lease||
     !id(lease.documentId)||!revision(lease.revision))return reject("stale");
  if(!rendered.complete)return reject("unavailable");
  const seen=new Set<string>(), selected:Pin[]=[];
  const requested=new Set(target.kind==="pins"?target.pins.map(key):[]);
  for(const pin of rendered.pins){
    const address=key(pin);
    if(!id(pin.node)||!id(pin.port)||seen.has(address))return reject("ambiguous");
    seen.add(address);
    const addresses=[address,...(pin.aliases??[]).map(port=>key({node:pin.node,port}))];
    const requestedHere=target.kind==="pins"?addresses.map(a=>requested.delete(a)).some(Boolean):false;
    if(target.kind==="all"||(target.kind==="pins"?requestedHere:
      pin.node===target.node&&(target.kind==="node"||pin.port===target.port||pin.aliases?.includes(target.port))))selected.push(pin);
  }
  if(requested.size)return reject("unavailable");
  if(!selected.length)return reject("empty");
  if(target.kind==="node"&&selected.length!==1)return reject("ambiguous");
  if(selected.some(pin=>pin.status!=="ready"))return reject("unavailable");
  const number=selected.reduce((count,pin)=>count+(pin.memberCount??1),0);
  if(!Number.isSafeInteger(number)||number>MAX_EXACT_BLUEPRINT_BODIES||
     selected.some(pin=>pin.memberCount!==undefined&&(!Number.isSafeInteger(pin.memberCount)||pin.memberCount<1)))
    return reject("limit");
  const ids=new Set<string>(),outputs:Output[]=[];
  for(const {node,port,memberCount} of selected){
    for(let i=0;i<(memberCount??1);i++){
      const item=memberCount===undefined?undefined:i;
      const body=mintBody(node,port,item);
      if(!id(body)||ids.has(body))return reject("invalidBodyId");
      ids.add(body);outputs.push(Object.freeze({node,port,body,...(item!==undefined&&{item})}));
    }
  }
  return {kind:"ready",lease:Object.freeze({...lease}),request:Object.freeze({
    graph:rendered.graph,outputs:Object.freeze(outputs),
    ...(activeLayer&&{layer:Object.freeze({id:activeLayer.id,objects:Object.freeze(outputs.map(()=>activeLayer.mintObject())),
      ...(activeLayer.create&&{create:activeLayer.create})})}),
  })};
}


function wiredSources(graph:RoutedGraph,kinds:ReadonlyMap<string,string>,pins:readonly Pin[],node:string):Pin[]|undefined{
  const input=exactBlueprintOutputInputPin(kinds.get(node));
  if(!input)return [];
  // A missing preview receipt does not remove an authored connection.
  const incoming=graph.wires.filter(w=>w.to_node===node&&w.to_pin===input);
  if(incoming.length>1)return;
  const placed=incoming.flatMap(w=>pins.filter(p=>p.node===w.from_node&&(sameExactBlueprintOutput(kinds.get(p.node),p.port,w.from_pin)||p.aliases?.includes(w.from_pin))));
  return [...new Map(placed.map(p=>[key(p),p])).values()];
}

/** Route an output node only through its actual unique authored source pin. */
export function resolveExactBlueprintBakeTargetV2(graph:RoutedGraph,pins:readonly Pin[],node:string):Target|undefined{
  if(pins.some(p=>p.node===node))return {kind:"node",node};
  const sources=wiredSources(graph,new Map(graph.nodes.map(n=>[n.id,n.kind])),pins,node);
  if(sources?.length===1)return {kind:"pin",node:sources[0].node,port:sources[0].port};
}

/** Union the selected native owners, not the whole preview or its mesh IDs. */
export function resolveExactBlueprintBakeSelectionV2(graph:RoutedGraph,pins:readonly Pin[],nodeIds:readonly string[]):Target|undefined{
  const wanted=new Set(nodeIds);
  if(!wanted.size)return;
  const selected=pins.filter(p=>wanted.has(p.node));
  // A selected producer owns all of its published ports, even when it is the
  // only selected node. Keep single-output targeting for a single port/sink.
  if(wanted.size===1&&selected.length<=1)return resolveExactBlueprintBakeTargetV2(graph,pins,nodeIds[0]);
  const kinds=new Map(graph.nodes.map(n=>[n.id,n.kind]));
  const direct=new Set(selected.map(p=>p.node));
  for(const node of wanted){
    if(direct.has(node))continue;
    const sources=wiredSources(graph,kinds,pins,node);
    if(!sources||sources.length>1)return;
    selected.push(...sources);
  }
  if(selected.length)return {kind:"pins",pins:[...new Map(selected.map(({node,port})=>[key({node,port}),{node,port}])).values()]};
}

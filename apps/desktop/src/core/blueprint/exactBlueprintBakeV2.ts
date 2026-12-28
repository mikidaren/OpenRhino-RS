import {exactBlueprintOutputInputPin,sameExactBlueprintOutput} from "./exactBlueprintOutputPins";
import type {ExactDocumentLayerV2} from "../../app/exactDocumentEditV2";

// The transport adapter normalizes its Rust reply into these routing fields.
// Geometry buffers, labels and scalar results never decide bake ownership.
type Pin=Readonly<{node:string;port:string;status:"ready"|"failed";memberCount?:number}>;
export type PublishedExactBlueprintV2<Graph>=Readonly<{
  graph:Graph; evaluationRevision:number; complete:boolean; pins:readonly Pin[];
}>;
type Lease=Readonly<{documentId:string;revision:number}>;
type Target=Readonly<{kind:"all"}|{kind:"node";node:string}|{kind:"pin";node:string;port:string}>;
type Output=Readonly<{node:string;port:string;body:string;item?:number}>;
type AuthoredLayer=Readonly<{id:string;objects:readonly string[];create?:ExactDocumentLayerV2}>;
type Refusal="stale"|"unavailable"|"empty"|"ambiguous"|"limit"|"invalidBodyId";
type Prepared<Graph>={
  kind:"ready";lease:Lease;request:Readonly<{graph:Graph;outputs:readonly Output[];layer?:AuthoredLayer}>;
} | {kind:"rejected";reason:Refusal};

const id=(text:string)=>!!text.trim()&&new TextEncoder().encode(text).length<=256&&!/\p{Cc}/u.test(text);
const revision=(r:number)=>Number.isSafeInteger(r)&&r>=0;
const key=({node,port}:Pick<Pin,"node"|"port">)=>JSON.stringify([node,port]);

/** The caller must recheck both live publication and document lease if it awaits
 * after preparation. Use Rust to re-evaluate the exact graph and 256-or-fewer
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
  for(const pin of rendered.pins){
    if(!id(pin.node)||!id(pin.port)||seen.has(key(pin)))return reject("ambiguous");
    seen.add(key(pin));
    if(target.kind==="all" || (pin.node===target.node&&(target.kind==="node"||pin.port===target.port)))selected.push(pin);
  }
  if(!selected.length)return reject("empty");
  if(target.kind==="node"&&selected.length!==1)return reject("ambiguous");
  if(selected.some(pin=>pin.status!=="ready"))return reject("unavailable");
  const number=selected.reduce((count,pin)=>count+(pin.memberCount??1),0);
  if(!Number.isSafeInteger(number)||number>256||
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


/** Route an output node only through its actual unique authored source pin. */
export function resolveExactBlueprintBakeTargetV2(
  graph:Readonly<{nodes:readonly Readonly<{id:string;kind:string}>[];
    wires:readonly Readonly<{to_node:string;to_pin:string;from_node:string;from_pin:string}>[]}>,
  pins:readonly Pin[], node:string,
):Target|undefined{
  if(pins.some(p=>p.node===node))return {kind:"node",node};
  const kind=graph.nodes.find(n=>n.id===node)?.kind;
  const input=exactBlueprintOutputInputPin(kind);
  if(!input)return;
  const kinds=new Map(graph.nodes.map(n=>[n.id,n.kind]));
  const placed=graph.wires.filter(w=>w.to_node===node&&w.to_pin===input)
    .flatMap(w=>pins.filter(p=>p.node===w.from_node&&
      sameExactBlueprintOutput(kinds.get(p.node),p.port,w.from_pin)));
  const distinct=new Map(placed.map(p=>[key(p),p]));
  if(distinct.size!==1)return;
  const pin=distinct.values().next().value;
  if(pin)return {kind:"pin",node:pin.node,port:pin.port};
}

import {hasAuthoredParameterFormulas} from "./parameterSurface";
type Slider = Readonly<{kind:"Float"|"Int"; value:number}>;
type Graph = Readonly<{
  nodes:readonly Readonly<{id:string;kind:string;params:Readonly<Record<string,unknown>>}>[];
  wires:readonly Readonly<{from_node:string;to_node:string}>[];
  parameterSurface?:unknown;
}>;
type Selector=Readonly<{node:string;port:string;body:string}>;
type Snapshot=Readonly<{shape:string; sliders:ReadonlyMap<string,Slider>}>;
type Previous<T>=Readonly<{snapshot:Snapshot; signature:string; batches:readonly T[]}>;

function slider(kind:string,v:unknown):Slider|undefined {
  if (typeof v!=="object" || v===null || !("kind" in v) || !("value" in v) ||
      Object.keys(v).length!==2 || typeof v.value!=="number") return;
  if (kind==="input.float_slider" && v.kind==="Float" && Number.isFinite(v.value)) {
    return {kind:"Float",value:v.value};
  }
  if (kind==="input.int_slider" && v.kind==="Int" && Number.isSafeInteger(v.value)) {
    return {kind:"Int",value:v.value};
  }
}

function takeSnapshot(graph:Graph):Snapshot {
  const sliders=new Map<string,Slider>();
  // Formula references can connect public parameters without a visual wire.
  // Keep the complete authored slider values in the snapshot for that opt-in
  // case; a different value invalidates retained native batches rather than
  // guessing a second dependency graph in TypeScript.
  if(hasAuthoredParameterFormulas(graph.parameterSurface))return {shape:JSON.stringify(graph),sliders};
  const nodes=graph.nodes.map(node=>{
    const value=slider(node.kind,node.params.value);
    if(!value)return node;
    sliders.set(node.id,value);
    return {...node,params:{...node.params,value:{kind:value.kind}}};
  });
  // Unknown metadata is retained; this is the same JSON authority the native
  // read-only evaluator receives. Shape changes fall back to a normal solve.
  return {shape:JSON.stringify({...graph,nodes}),sliders};
}

function changedDescendants(graph:Graph, previous:Snapshot, next:Snapshot):ReadonlySet<string> {
  const work:string[]=[], dirty=new Set<string>();
  for (const [id,v] of next.sliders) {
    const old=previous.sliders.get(id);
    if (old?.kind!==v.kind || old?.value!==v.value) { dirty.add(id);work.push(id); }
  }
  if (!work.length)return dirty;
  const outgoing=new Map<string,string[]>();
  for(const wire of graph.wires){
    const known=outgoing.get(wire.from_node);
    if(known)known.push(wire.to_node);
    else outgoing.set(wire.from_node,[wire.to_node]);
  }
  for(let i=0;i<work.length;i++){
    for(const id of outgoing.get(work[i])??[]){
      if(dirty.has(id))continue;
      dirty.add(id);work.push(id);
    }
  }
  return dirty;
}

/** One preceding validated read-only evaluation per worker. Whole native
 * chunks retain their internal aliases; no publication, project or Bake state. */
export class PreviewBatchReuse<T> {
  private previous?:Previous<T>;
  private generation=0;
  private readonly maxWeight:number;
  constructor(maxWeight:number){this.maxWeight=maxWeight;}
  reset(){this.previous=undefined;++this.generation;}
  begin(graph:Graph,chunks:readonly (readonly Selector[])[],tolerance:number){
    const previous=this.previous, generation=++this.generation;
    this.previous=undefined;
    const snapshot=takeSnapshot(graph), signature=JSON.stringify([chunks,tolerance]);
    const dirty=previous?.signature===signature&&previous.snapshot.shape===snapshot.shape
      ?changedDescendants(graph,previous.snapshot,snapshot):undefined;
    return {
      reusable:chunks.map((pins,i)=>dirty&&!pins.some(pin=>dirty.has(pin.node))?previous?.batches[i]:undefined),
      commit:(batches:readonly T[]|undefined,weight:number)=>{
        if(generation!==this.generation || !batches || batches.length!==chunks.length ||
          !Number.isSafeInteger(weight) || weight<0 || weight>this.maxWeight || snapshot.shape.length+signature.length>2_000_000) return;
        this.previous={snapshot,signature,batches};
      },
    };
  }
}

import type {ExactDocumentGraphV2} from "./exactDocumentEditV2";
type Change={kind:"set_visibility";id:string;visible:boolean};
/** Only IDs hidden by this command are owned. Parent layers needed for a
 * visible selected root stay visible; other pre-existing hides stay hidden. */
export function planExactLayerIsolationV2(graph:ExactDocumentGraphV2,selection:readonly string[],prior:readonly string[]=[]) {
  const keep=new Set<string>(),layers=new Map(graph.layers.map(l=>[l.id,l]));
  for(const id of selection){
    const row=graph.objects.find(o=>o.entityId===id&&o.owner.kind==="model")??graph.instances.find(o=>o.id===id&&o.owner.kind==="model");
    if(!row)return;
    let layer=layers.get(row.layer);
    while(layer&&!keep.has(layer.id)){keep.add(layer.id);layer=layer.parent?layers.get(layer.parent):undefined;}
  }
  if(!keep.size)return;
  const old=new Set(prior),owned:string[]=[],changes:Change[]=[];
  for(const l of graph.layers){
    const wasVisible=l.visible||old.has(l.id);
    const visible=wasVisible&&keep.has(l.id);
    if(wasVisible&&!visible)owned.push(l.id);
    if(visible!==l.visible)changes.push({kind:"set_visibility",id:l.id,visible});
  }
  return {owned,changes};
}
export function planExactLayerReleaseV2(graph:ExactDocumentGraphV2,owned:readonly string[]):Change[]{
  const ids=new Set(owned);
  return graph.layers.filter(l=>ids.has(l.id)&&!l.visible).map(l=>({kind:"set_visibility",id:l.id,visible:true}));
}

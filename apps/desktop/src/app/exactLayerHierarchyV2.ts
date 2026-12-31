import type {ExactDocumentEditHostV2,ExactDocumentGraphV2,ExactDocumentLayerV2} from "./exactDocumentEditV2";

export type WorkspaceHierarchyRowV2={name:string;color:readonly [number,number,number];visible:boolean;locked:boolean;count:number};
export type LayerHierarchyActionV2={kind:"reparent";name:string;parent:string|null}|{kind:"create";name:string;parent:string;color:readonly [number,number,number]};
type Edit={kind:"create";layer:ExactDocumentLayerV2}|{kind:"reparent";id:string;parent:string|null};
const fold=(name:string)=>name.trim().toLowerCase();

/** The panel is name-addressed; ambiguous imported names are not retargeted. */
export function nativeLayerHierarchyV2(graph:ExactDocumentGraphV2,rows:readonly WorkspaceHierarchyRowV2[]){
  const byId=new Map(graph.layers.map(l=>[l.id,l]));
  const entries=rows.filter(row=>graph.layers.filter(l=>fold(l.name)===fold(row.name)).length<=1&&(row.count===0||graph.layers.some(l=>fold(l.name)===fold(row.name))));
  const eligible=new Set(entries.map(row=>row.name));
  const parents=Object.fromEntries(entries.map(row=>{
    const native=graph.layers.find(l=>fold(l.name)===fold(row.name));
    const parent=native?.parent?byId.get(native.parent)?.name:null;
    return [row.name,parent&&eligible.has(parent)?parent:null];
  }));
  return {parents,eligible};
}

/** Materialize only genuinely empty workspace rows, in the same native transaction. */
export function planLayerHierarchyV2(graph:ExactDocumentGraphV2,rows:readonly WorkspaceHierarchyRowV2[],action:LayerHierarchyActionV2,mint:()=>string):Edit[]|undefined{
  const layers=[...graph.layers],edits:Edit[]=[];
  function make(name:string,color:readonly [number,number,number],parent:string|null,visible=true,locked=false){
    const layer:ExactDocumentLayerV2={id:mint(),name,parent,material:null,color:[...color,0],plot_color:[0,0,0,0],plot_weight_mm:0,expanded:true,visible,locked};
    layers.push(layer);edits.push({kind:"create",layer});return layer;
  }
  function find(name:string){
    const matches=layers.filter(l=>fold(l.name)===fold(name));
    if(matches.length===1)return matches[0];
    if(matches.length)return;
    const row=rows.find(l=>l.name===name&&l.count===0);
    if(row)return make(row.name,row.color,null,row.visible,row.locked);
  }
  if(action.kind==="create"){
    if(!action.name.trim()||rows.some(r=>fold(r.name)===fold(action.name))||layers.some(l=>fold(l.name)===fold(action.name)))return;
    const parent=find(action.parent);if(!parent)return;
    make(action.name.trim(),action.color,parent.id);return edits;
  }
  if(action.name===action.parent)return;
  const layer=find(action.name);if(!layer)return;
  const parent=action.parent===null?null:find(action.parent);
  if(action.parent!==null&&!parent)return;
  const parentId=parent?.id??null;
  if(layer.parent===parentId)return;
  for(let cursor=parent;cursor;cursor=cursor.parent===null?undefined:layers.find(l=>l.id===cursor!.parent)){
    if(cursor.id===layer.id)return;
  }
  edits.push({kind:"reparent",id:layer.id,parent:parentId});return edits;
}

export async function applyLayerHierarchyV2(host:ExactDocumentEditHostV2,rows:readonly WorkspaceHierarchyRowV2[],action:LayerHierarchyActionV2,
    log:(kind:"info"|"result"|"error",message:string)=>void,selectCurrent?:(name:string)=>void){
  const view=host.view(),owner=host.owner(),session=host.session?.(),graph=view?.documentGraph;
  if(!owner||!view||graph?.status!=="ready")return;
  const edits=planLayerHierarchyV2(graph,rows,action,host.mint??(()=>crypto.randomUUID()));
  if(!edits){log("error","Layer hierarchy: choose a different valid parent.");return;}
  const result=await owner.execute({documentId:view.documentId,revision:view.revision},{type:"document_edit",edit:{kind:"layer",edit:edits}});
  if(host.owner()!==owner||host.session?.()!==session)return;
  if(result.kind==="published"){
    if(action.kind==="create")selectCurrent?.(action.name);
    log("result","Updated layer hierarchy. Undo restores the previous hierarchy.");
  }else log("error","Layer hierarchy: "+(result.kind==="rejected"?(result.message??result.code??"Edit rejected."):"Native edit not confirmed."));
}

import type {SceneLight} from "../core/sceneLightModel";
import type {LayerState} from "./types";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {findNativeLayerV2} from "./exactLayerCreationV2";

type Graph=KernelReadProjectionV2["documentGraph"];

export function lightLayerIdentity(name:string,graph:Graph) {
  const row=graph?.status==="ready"?findNativeLayerV2(graph,name):undefined;
  return {layer:row?.name??name,...(row?{layerId:row.id}:{})};
}

/** Respect authored layer identity and inherited masks without touching geometry. */
export function effectiveSceneLight(light:SceneLight,layers:readonly LayerState[],graph:Graph,visible?:(name:string)=>boolean):SceneLight {
  const name=light.layer??"Default";
  const native=graph?.status==="ready"?findNativeLayerV2(graph,light.layerId??name):undefined;
  const shell=layers.find(l=>l.name===(native?.name??name));
  let hidden=!!light.hidden||!!shell?.layerHidden||!!(visible&&!visible(native?.name??name));
  let locked=!!light.locked||!!shell?.layerLocked;
  if(graph?.status==="ready"){
    const byId=new Map(graph.layers.map(l=>[l.id,l]));
    const seen=new Set<string>();
    let row=native;
    while(row&&!seen.has(row.id)){
      seen.add(row.id);hidden||=!row.visible;locked||=row.locked;
      row=row.parent?byId.get(row.parent):undefined;
    }
  }
  return {...light,hidden,locked};
}
export function editableSceneLight(light:SceneLight,layers:readonly LayerState[],graph:Graph) {
  const state=effectiveSceneLight(light,layers,graph);
  return !state.hidden&&!state.locked;
}

export function validSceneLight(next:SceneLight):boolean {
  return [ ...next.position,...next.target,next.intensity,next.distance,next.angleDeg].every(Number.isFinite) &&
    next.intensity>=0&&next.distance>=0&&next.angleDeg>=1&&next.angleDeg<=179&&
    (next.kind==="PointLight"||Math.hypot(...next.position.map((v,i)=>v-next.target[i]))>1e-9)&&
    (next.width===undefined||Number.isFinite(next.width)&&next.width>0)&&
    (next.height===undefined||Number.isFinite(next.height)&&next.height>0);
}

export function replaceSceneLight(rows:readonly SceneLight[],id:string,patch:Partial<SceneLight>):SceneLight[]|undefined {
  const light=rows.find(l=>l.id===id);if(!light)return;
  const next={...light,...patch,id:light.id,kind:light.kind};
  if(!validSceneLight(next))return;
  if(JSON.stringify(light)===JSON.stringify(next))return;
  return rows.map(l=>l.id===id?next:l);
}


export function stageSceneLightRows(current:readonly SceneLight[],next:readonly SceneLight[],editable:(light:SceneLight)=>boolean,layer:ReturnType<typeof lightLayerIdentity>){
  const before=new Map(current.map(l=>[l.id,l])),after=new Map(next.map(l=>[l.id,l]));
  if(after.size!==next.length)return undefined;
  const same=(a:SceneLight|undefined,b:SceneLight|undefined)=>JSON.stringify(a)===JSON.stringify(b);
  if(current.some(l=>!editable(l)&&!same(l,after.get(l.id)))||next.some(l=>!same(l,before.get(l.id))&&!validSceneLight(l)))return undefined;
  if(current.length===next.length&&current.every((l,i)=>same(l,next[i])))return current;
  return next.map(l=>l.layer||before.has(l.id)?l:{...l,...layer});
}

import {useEffect,useState,useSyncExternalStore} from "react";
import {EquirectangularReflectionMapping,type Scene,type DataTexture} from "three";
import {RGBELoader} from "three/examples/jsm/loaders/RGBELoader.js";

const skies = [
  ["kloppenheim_06","Kloppenheim · Daylight","克洛彭海姆 · 日光"],
  ["venice_sunset","Venice · Sunset","威尼斯 · 日落"],
  ["studio_small_08","Studio · Softbox","摄影棚 · 柔光"],
  ["","Original lighting","原有灯光"],
];
const subscribers=new Set<()=>void>();
let state={sky:skies[0][0],visible:true,failed:false};
function update(patch:Partial<typeof state>){
  state={...state,...patch};
  subscribers.forEach(fn=>fn());
}
const subscribe=(fn:()=>void)=>{subscribers.add(fn);return ()=>{subscribers.delete(fn);};};
const snapshot=()=>state;
export const currentEnvironment=()=>({sky:state.sky,visible:state.visible});
const useSky=()=>useSyncExternalStore(subscribe,snapshot,snapshot);

export function restoreEnvironment({sky,visible}:{sky:string;visible:boolean}){
  update({sky,visible,failed:false});
}

export function SkyControls({zh}:{zh:boolean}){
  const {sky,visible,failed}=useSky();
  return <div style={{display:"grid",gap:6,padding:"8px 0",fontSize:12}}>
    <label>HDRI · {zh?"渲染模式":"Rendered"}
      <select style={{width:"100%",marginTop:5,color:"#19202b",background:"#edf1f5",height:27}} value={sky} onChange={e=>update({sky:e.target.value,failed:false})}>
        {skies.map(([id,en,cn])=><option key={id} value={id}>{zh?cn:en}</option>)}
      </select>
    </label>
    {sky&&<label><input type="checkbox" checked={visible} onChange={e=>update({visible:e.target.checked})}/> {zh?"显示天空背景":"Show sky background"}</label>}
    {failed&&<span role="alert">{zh?"天空加载失败，已保留原有灯光。":"Could not load HDRI. Original lighting retained."}</span>}
  </div>;
}

export function useHdri(rendered:boolean){
  const {sky,visible}=useSky();
  const [loaded,set]=useState<{sky:string;map:DataTexture}>();
  useEffect(()=>{
    if(!rendered||!sky)return;
    let disposed=false,texture:DataTexture|undefined;
    new RGBELoader().load(import.meta.env.BASE_URL+"hdri/"+sky+".hdr",map=>{
      if(disposed){map.dispose();return;}
      texture=map;
      map.mapping=EquirectangularReflectionMapping;
      set({sky,map});
      update({failed:false});
    },undefined,()=>{if(!disposed)update({failed:true});});
    return ()=>{disposed=true;texture?.dispose();set(undefined);};
  },[rendered,sky]);
  return {sky,map:rendered&&loaded?.sky===sky?loaded.map:undefined,visible};
}
export function attachSky(scene:Scene,map:DataTexture,visible:boolean){
  const background=scene.background,environment=scene.environment;
  scene.environment=map;
  scene.userData.hdri=true;
  // TOMO3D uses Z up, equirectangular maps use Y up.
  scene.environmentRotation.x=Math.PI/2;
  if(visible){scene.background=map;scene.backgroundRotation.x=Math.PI/2;}
  return ()=>{
    delete scene.userData.hdri;
    if(scene.background===map)scene.background=background;
    if(scene.environment===map)scene.environment=environment;
    scene.environmentRotation.x=scene.backgroundRotation.x=0;
  };
}

import {useEffect,useState,useSyncExternalStore} from "react";
import {EquirectangularReflectionMapping,type Scene,type DataTexture} from "three";
import {RGBELoader} from "three/examples/jsm/loaders/RGBELoader.js";
import {defaultWeather,validWeather,type SkyEnvironment,type WeatherSettings} from "../render/weather";
import {configureWeather,recordedWeatherTexture,useWeatherTexture,weatherForSave} from "../render/weatherTexture";

const skies = [
  ["kloppenheim_06","Kloppenheim · Daylight","克洛彭海姆 · 日光"],
  ["venice_sunset","Venice · Sunset","威尼斯 · 日落"],
  ["studio_small_08","Studio · Softbox","摄影棚 · 柔光"],
  ["","Original lighting","原有灯光"],
];
const subscribers=new Set<()=>void>();
let state={sky:skies[0][0],visible:true,failed:false,weather:defaultWeather};
function update(patch:Partial<typeof state>){
  state={...state,...patch};
  subscribers.forEach(fn=>fn());
}
const subscribe=(fn:()=>void)=>{subscribers.add(fn);return ()=>{subscribers.delete(fn);};};
const snapshot=()=>state;
const environment=(weather:WeatherSettings):SkyEnvironment=>{
  return {sky:state.sky,visible:state.visible,...Object.keys(defaultWeather).some(k=>weather[k as keyof WeatherSettings]!==defaultWeather[k as keyof WeatherSettings])?{weather}:{}};
};
// Animation is a view clock, not a document edit; stable metadata must not
// invalidate an in-flight native save. Named views capture the visible phase.
export const projectEnvironment=()=>environment(state.weather);
export const currentEnvironment=()=>environment(weatherForSave(state.weather));
const useSky=()=>useSyncExternalStore(subscribe,snapshot,snapshot);

export function restoreEnvironment({sky,visible,weather}:SkyEnvironment){
  const next=validWeather(weather)??defaultWeather;
  update({sky,visible,failed:false,weather:next});configureWeather(next,true);
}
export function setHdri({sky,visible}:Pick<SkyEnvironment,"sky"|"visible">){update({sky,visible,failed:false});}
export const useWeatherSettings=()=>useSky().weather;
export function changeWeather(patch:Partial<WeatherSettings>){
  const weather=validWeather({...weatherForSave(state.weather),...patch});if(!weather)return;
  update({weather});configureWeather(weather);
}
export async function loadEnvironmentMap(environment:SkyEnvironment){
  if(environment.weather?.enabled)return recordedWeatherTexture(environment.weather);
  return environment.sky?new RGBELoader().loadAsync(import.meta.env.BASE_URL+"hdri/"+environment.sky+".hdr"):undefined;
}

export function SkyControls({zh}:{zh:boolean}){
  const {sky,visible,failed,weather}=useSky();
  return <div style={{display:"grid",gap:6,padding:"8px 0",fontSize:12}}>
    <label>HDRI · {zh?"渲染模式":"Rendered"}
      <select style={{width:"100%",marginTop:5,color:"#19202b",background:"#edf1f5",height:27}} value={sky} onChange={e=>update({sky:e.target.value,failed:false})}>
        {skies.map(([id,en,cn])=><option key={id} value={id}>{zh?cn:en}</option>)}
      </select>
    </label>
    {(sky||weather.enabled)&&<label><input type="checkbox" checked={visible} onChange={e=>update({visible:e.target.checked})}/> {zh?"显示天空背景":"Show sky background"}</label>}
    {failed&&<span role="alert">{zh?"天空加载失败，已保留原有灯光。":"Could not load HDRI. Original lighting retained."}</span>}
  </div>;
}

export function useHdri(rendered:boolean){
  const {sky,visible,weather}=useSky();
  const generated=useWeatherTexture(rendered&&weather.enabled);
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
  return {sky,map:generated?.map??(rendered&&loaded?.sky===sky?loaded.map:undefined),visible,weatherStatus:generated};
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

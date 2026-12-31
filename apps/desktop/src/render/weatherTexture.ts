import {DataTexture,DataUtils,RGBAFormat,HalfFloatType,EquirectangularReflectionMapping,LinearFilter,LinearSRGBColorSpace} from "three";
import {useEffect,useSyncExternalStore} from "react";
import {advanceWind,buildWeatherRadiance,defaultWeather,type WeatherRadiance,type WeatherSettings} from "./weather";

export function weatherTexture({width,height,pixels}:WeatherRadiance) {
  const half=new Uint16Array(pixels.length);
  for(let i=0;i<pixels.length;i++)half[i]=DataUtils.toHalfFloat(pixels[i]);
  const map=new DataTexture(half,width,height,RGBAFormat,HalfFloatType);
  map.mapping=EquirectangularReflectionMapping;map.colorSpace=LinearSRGBColorSpace;
  // Match RGBELoader's orientation and radiometric input contract in both renderers.
  map.flipY=true;map.minFilter=LinearFilter;map.magFilter=LinearFilter;map.generateMipmaps=false;map.needsUpdate=true;
  return map;
}
/** Named views, design options and still exports replay the recorded phase. */
export const recordedWeatherTexture=(s:WeatherSettings)=>weatherTexture(buildWeatherRadiance(s));
type WeatherFrame={map?:DataTexture; pending:boolean; error?:string};
let config=defaultWeather,version=0,sequence=0,users=0,worker:Worker|undefined,timer:ReturnType<typeof setTimeout>|undefined;
let busy=false,lastTick=0,phase={offsetEastM:0,offsetNorthM:0},shown=phase;
let frame:WeatherFrame={pending:false};
const listeners=new Set<()=>void>(),retired=new Set<DataTexture>(),retireTimers=new Set<ReturnType<typeof setTimeout>>();
const snapshot=()=>frame;
const subscribe=(fn:()=>void)=>{listeners.add(fn);return()=>{listeners.delete(fn);};};
function publish(next:WeatherFrame){
  const old=frame.map;frame=next;listeners.forEach(fn=>fn());
  // React's two active consumers detach the former environment on commit.
  // Keep only short-lived previous textures, then release the GPU resource.
  if(old&&old!==next.map){retired.add(old);const t=setTimeout(()=>{old.dispose();retired.delete(old);retireTimers.delete(t);},700);retireTimers.add(t);}
}
function stop(){
  sequence++;
  if(timer!==undefined)clearTimeout(timer);timer=undefined;
  worker?.terminate();worker=undefined;busy=false;lastTick=0;
  for(const t of retireTimers)clearTimeout(t);retireTimers.clear();
  for(const old of retired)old.dispose();retired.clear();
  frame.map?.dispose();frame={pending:false};listeners.forEach(fn=>fn());
}
function schedule(delay=0){
  if(timer!==undefined)clearTimeout(timer);timer=undefined;
  if(!users||!config.enabled||busy)return;
  timer=setTimeout(tick,delay);
}
function tick(){
  timer=undefined;
  if(!users||!config.enabled||busy)return;
  // No hidden-tab advancement or CPU work. Resume only the visible preview.
  if(typeof document!=="undefined"&&document.hidden){lastTick=0;schedule(500);return;}
  const now=performance.now(),elapsed=lastTick?Math.min(1,(now-lastTick)/1000):0;lastTick=now;
  if(config.animate&&config.windSpeedMps>0)phase=advanceWind({...config,...phase},elapsed);
  busy=true;const id=++sequence,requestVersion=version,settings={...config,...phase};
  publish({map:frame.map,pending:true});
  function complete(result:WeatherRadiance){
    if(id!==sequence)return;
    busy=false;
    if(requestVersion!==version||!users||!config.enabled){schedule();return;}
    shown={offsetEastM:settings.offsetEastM,offsetNorthM:settings.offsetNorthM};
    publish({map:weatherTexture(result),pending:false});
    if(config.animate&&config.windSpeedMps>0)schedule(config.quality==="high"?500:250);
  }
  function failed(message:string){if(id!==sequence)return;busy=false;worker?.terminate();worker=undefined;if(requestVersion!==version){schedule();return;}publish({pending:false,error:message});}
  if(typeof Worker!=="undefined"){
    try {
      worker??=new Worker(new URL("./weather.worker.ts",import.meta.url),{type:"module"});
      worker.onmessage=(e:MessageEvent<WeatherRadiance&{id:number}>)=>{if(e.data.id===id)complete(e.data);};
      worker.onerror=e=>failed(e.message||"Weather renderer failed");
      worker.postMessage({id,settings});
    }catch(e){failed(String(e));}
  }else {
    try{complete(buildWeatherRadiance(settings));}catch(e){failed(String(e));}
  }
}
/** A single producer for both viewpoint consumers; no private window clock. */
export function configureWeather(settings:WeatherSettings){
  config=settings;version++;phase={offsetEastM:settings.offsetEastM,offsetNorthM:settings.offsetNorthM};shown=phase;lastTick=0;
  if(!config.enabled){stop();return;}
  schedule(40);
}
export function weatherForSave(settings:WeatherSettings):WeatherSettings{return {...settings,...shown};}
export function retainWeather(){
  users++;if(users===1){lastTick=0;schedule();}
  let retained=true;return()=>{if(!retained)return;retained=false;users--;if(!users)stop();};
}
export const useWeatherStatus=()=>useSyncExternalStore(subscribe,snapshot,snapshot);
export function useWeatherTexture(active:boolean){
  const value=useSyncExternalStore(subscribe,snapshot,snapshot);
  useEffect(()=>active?retainWeather():undefined,[active]);
  return active?value:undefined;
}

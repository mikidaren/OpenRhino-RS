import {DataTexture,DataUtils,RGBAFormat,HalfFloatType,EquirectangularReflectionMapping,LinearFilter,LinearSRGBColorSpace} from "three";
import {useEffect,useSyncExternalStore} from "react";
import {advanceWind,buildWeatherRadiance,defaultWeather,type WeatherRadiance,type WeatherSettings} from "./weather";

export function weatherTexture({width,height,pixels}:WeatherRadiance) {
  const half=new Uint16Array(pixels.length);
  for(let i=0;i<pixels.length;i++)half[i]=DataUtils.toHalfFloat(pixels[i]);
  const map=new DataTexture(half,width,height,RGBAFormat,HalfFloatType);
  map.mapping=EquirectangularReflectionMapping;map.colorSpace=LinearSRGBColorSpace;
  map.flipY=true;map.minFilter=LinearFilter;map.magFilter=LinearFilter;map.generateMipmaps=false;map.needsUpdate=true;
  return map;
}
/** Named views, design options and still exports replay the recorded phase. */
export const recordedWeatherTexture=(s:WeatherSettings)=>weatherTexture(buildWeatherRadiance(s));
type WeatherFrame={map?:DataTexture; pending:boolean; error?:string};
type WeatherStatus={available:boolean;pending:boolean;error?:string};
let config=defaultWeather,version=0,sequence=0,users=0,worker:Worker|undefined,timer:ReturnType<typeof setTimeout>|undefined;
let busy=false,lastTick:number|undefined,phase={offsetEastM:0,offsetNorthM:0},shown=phase;
let shownSettings:WeatherSettings|undefined;
const emptyFrame:WeatherFrame={pending:false};
let frame:WeatherFrame=emptyFrame,status:WeatherStatus={available:false,pending:false};
const listeners=new Set<()=>void>(),statusListeners=new Set<()=>void>(),retired=new Set<DataTexture>(),retireTimers=new Set<ReturnType<typeof setTimeout>>();
const snapshot=()=>frame;
const subscribe=(fn:()=>void)=>{listeners.add(fn);return()=>{listeners.delete(fn);};};
const subscribeStatus=(fn:()=>void)=>{statusListeners.add(fn);return()=>{statusListeners.delete(fn);};};
const noSubscribe=()=>()=>{};
const inactiveSnapshot=()=>emptyFrame;
const visualKeys=["shape","coverage","density","altitudeM","thicknessM","scaleM","softness","brightness","seed","quality","offsetEastM","offsetNorthM"] as const;
const equalVisual=(a:WeatherSettings,b?:WeatherSettings)=>!!b&&visualKeys.every(k=>a[k]===b[k]);
const animated=(s:WeatherSettings)=>s.animate&&s.windSpeedMps>0&&s.coverage>0&&s.density>0;
/** The exact 3D field is regenerated only at visible motion intervals. The
 * native sky texture is updated independently of the much larger material
 * atlas; the previous sky remains visible between generated frames. */
export function weatherFrameDelay(s:WeatherSettings){
  const min=s.quality==="high"?1500:750;
  const speed=s.windSpeedMps*s.timeScale;
  return Math.max(min,Math.min(6000,s.scaleM*.04/Math.max(speed,.001)*1000));
}
function publish(next:WeatherFrame){
  const old=frame.map;frame=next;listeners.forEach(fn=>fn());
  const s={available:!!next.map,pending:next.pending,error:next.error};
  if(status.available!==s.available||status.pending!==s.pending||status.error!==s.error){status=s;statusListeners.forEach(fn=>fn());}
  if(old&&old!==next.map){retired.add(old);const t=setTimeout(()=>{old.dispose();retired.delete(old);retireTimers.delete(t);},700);retireTimers.add(t);}
}
function stopWork(){
  sequence++;
  if(timer!==undefined)clearTimeout(timer);timer=undefined;
  worker?.terminate();worker=undefined;busy=false;lastTick=undefined;
}
function stop(){
  stopWork();phase=shown;shownSettings=undefined;
  for(const t of retireTimers)clearTimeout(t);retireTimers.clear();
  for(const old of retired)old.dispose();retired.clear();
  frame.map?.dispose();frame=emptyFrame;publish(emptyFrame);
}
function schedule(delay=0){
  if(timer!==undefined)clearTimeout(timer);timer=undefined;
  if(!users||!config.enabled||busy||(typeof document!=="undefined"&&document.hidden))return;
  if(frame.map&&!animated(config)&&equalVisual({...config,...phase},shownSettings))return;
  timer=setTimeout(tick,delay);
}
function visibilityChanged(){
  if(document.hidden){stopWork();phase=shown;if(frame.pending)publish({map:frame.map,pending:false});}
  else {lastTick=undefined;schedule();}
}
function tick(){
  timer=undefined;
  if(!users||!config.enabled||busy||(typeof document!=="undefined"&&document.hidden))return;
  const now=performance.now(),elapsed=lastTick===undefined?0:Math.max(0,(now-lastTick)/1000);lastTick=now;
  if(animated(config))phase=advanceWind({...config,...phase},elapsed);
  const settings={...config,...phase};
  if(frame.map&&equalVisual(settings,shownSettings)){
    if(animated(config))schedule(weatherFrameDelay(config));return;
  }
  busy=true;const id=++sequence,requestVersion=version;
  // Initial loading is useful feedback. Background updates keep the last
  // accepted sky and never repeatedly flash the loading indicator.
  if(!frame.map)publish({pending:true});
  function complete(result:WeatherRadiance){
    if(id!==sequence)return;
    busy=false;
    if(requestVersion!==version||!users||!config.enabled){schedule();return;}
    shown={offsetEastM:settings.offsetEastM,offsetNorthM:settings.offsetNorthM};shownSettings=settings;
    publish({map:weatherTexture(result),pending:false});
    if(animated(config))schedule(weatherFrameDelay(config));
    else {worker?.terminate();worker=undefined;lastTick=undefined;}
  }
  function failed(message:string){if(id!==sequence)return;busy=false;worker?.terminate();worker=undefined;if(requestVersion!==version){schedule();return;}publish({map:frame.map,pending:false,error:message});}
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
/** One producer for the active viewport and TOMO Render consumers. */
export function configureWeather(settings:WeatherSettings,resetPhase=false){
  if(!resetPhase&&Object.keys(defaultWeather).every(k=>settings[k as keyof WeatherSettings]===config[k as keyof WeatherSettings]))return;
  const wasAnimated=animated(config);
  const nextPhase={offsetEastM:settings.offsetEastM,offsetNorthM:settings.offsetNorthM};
  const changed=!equalVisual({...config,...phase},{...settings,...nextPhase});
  config=settings;phase=nextPhase;lastTick=undefined;
  if(!config.enabled){shown=phase;stop();return;}
  if(changed)version++;
  if(wasAnimated&&!animated(config)){stopWork();}
  // With no active consumer the authored phase is the visible/save phase on
  // the next open, rather than a stale map from another project.
  if(!users)shown=phase;
  schedule(changed?40:0);
}
export function weatherForSave(settings:WeatherSettings):WeatherSettings{return {...settings,...shown};}
export function retainWeather(){
  users++;if(users===1){lastTick=undefined;if(typeof document!=="undefined")document.addEventListener("visibilitychange",visibilityChanged);schedule();}
  let retained=true;return()=>{if(!retained)return;retained=false;users--;if(!users){if(typeof document!=="undefined")document.removeEventListener("visibilitychange",visibilityChanged);stop();}};
}
export const weatherStatusSnapshot=()=>status;
export const useWeatherStatus=()=>useSyncExternalStore(subscribeStatus,weatherStatusSnapshot,weatherStatusSnapshot);
export function useWeatherTexture(active:boolean){
  const value=useSyncExternalStore(active?subscribe:noSubscribe,active?snapshot:inactiveSnapshot,inactiveSnapshot);
  useEffect(()=>active?retainWeather():undefined,[active]);
  return active?value:undefined;
}

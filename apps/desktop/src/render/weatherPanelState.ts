export type WeatherPanelMode="clouds"|"wind";
let panel:WeatherPanelMode|null=null;
const listeners=new Set<()=>void>();
export const weatherPanelSnapshot=()=>panel;
export const subscribeWeatherPanel=(fn:()=>void)=>{listeners.add(fn);return()=>{listeners.delete(fn);};};
export function showWeatherPanel(next:WeatherPanelMode|null){panel=next;listeners.forEach(fn=>fn());}
export function runWeatherCommand(raw:string):"Clouds"|"Wind"|undefined {
  const name=raw.trim().replace(/^[!_]+/,"").toLowerCase();
  const mode=name==="clouds"||name==="cloudsettings"?"clouds":name==="wind"||name==="windsettings"?"wind":undefined;
  if(!mode)return;
  showWeatherPanel(panel===mode?null:mode);return mode==="clouds"?"Clouds":"Wind";
}

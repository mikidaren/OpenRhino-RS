import {buildWeatherRadiance,type WeatherSettings} from "./weather";
self.onmessage=(e:MessageEvent<{id:number;settings:WeatherSettings}>)=>{
  const {id,settings}=e.data;const result=buildWeatherRadiance(settings);
  self.postMessage({id,...result},{transfer:[result.pixels.buffer]});
};

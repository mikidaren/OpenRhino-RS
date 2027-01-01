import {useSyncExternalStore} from "react";
import {Cloud,Wind,X} from "lucide-react";
import {cloudPresets,defaultWeather,type WeatherSettings} from "./weather";
import {changeWeather,useWeatherSettings} from "../viewport/hdri";
import {useWeatherStatus} from "./weatherTexture";
import {RenderNumber} from "./RenderNumber";
import {showWeatherPanel,subscribeWeatherPanel,weatherPanelSnapshot,type WeatherPanelMode} from "./weatherPanelState";
import "./weather.css";

type NumberKey={ [K in keyof WeatherSettings]:WeatherSettings[K] extends number?K:never }[keyof WeatherSettings];
export function WeatherControls({zh,mode}:{zh:boolean;mode:WeatherPanelMode}) {
  const w=useWeatherSettings(),status=useWeatherStatus(),t=(cn:string,en:string)=>zh?cn:en;
  const field=(key:NumberKey,cn:string,en:string,min:number,max:number,step:number)=>
    <RenderNumber key={key} zh={zh} label={t(cn,en)} min={min} max={max} step={step} value={w[key]} initial={defaultWeather[key]} change={value=>changeWeather({[key]:key==="seed"?Math.round(value):value})}/>;
  const presetLabels={clear:t("晴空","Clear"),scattered:t("疏散积云","Scattered"),broken:t("多云","Broken clouds"),overcast:t("阴天层云","Overcast"),cirrus:t("高空卷云","High cirrus")};
  return <div className="weather-fields" data-weather-mode={mode}>
    <label className="weather-check"><input type="checkbox" checked={w.enabled} onChange={e=>changeWeather({enabled:e.target.checked})}/>{t("启用程序天空与云","Enable procedural sky & clouds")}</label>
    {w.enabled&&!status.available&&status.pending&&<p role="status">{t("正在生成天空…","Updating sky…")}</p>}
    {w.enabled&&status.error&&<p role="alert">{status.available?t("天空更新失败，保留上一帧。","Sky update failed; previous sky retained."):t("程序化天空失败，保留 HDRI。","Procedural sky failed; HDRI retained.")} {status.error}</p>}
    {mode==="clouds"?<>
      <div className="weather-presets" aria-label={t("云预设","Cloud presets")}>{Object.entries(cloudPresets).map(([id,preset])=><button type="button" key={id} onClick={()=>changeWeather({...preset,enabled:true})}>{presetLabels[id as keyof typeof presetLabels]}</button>)}</div>
      <label className="weather-select">{t("云类型","Cloud type")}<select aria-label={t("云类型","Cloud type")} value={w.shape} onChange={e=>changeWeather({shape:e.target.value as WeatherSettings["shape"]})}><option value="cumulus">{t("积云","Cumulus")}</option><option value="stratus">{t("层云","Stratus")}</option><option value="cirrus">{t("卷云","Cirrus")}</option></select></label>
      {field("coverage","覆盖率 %","Coverage %",0,100,1)}
      {field("density","密度","Density",0,1,.01)}
      {field("altitudeM","云底高度 m","Cloud base altitude m",100,12000,100)}
      {field("thicknessM","垂直厚度 m","Vertical thickness m",50,4000,50)}
      {field("scaleM","水平尺度 m","Horizontal scale m",100,12000,100)}
      {field("softness","柔和度","Softness",0,1,.01)}
      {field("brightness","亮度倍率","Brightness multiplier",.25,2,.05)}
      {field("seed","随机种子","Seed",0,65535,1)}
      <label className="weather-select">{t("天空质量","Sky quality")}<select aria-label={t("天空质量","Sky quality")} value={w.quality} onChange={e=>changeWeather({quality:e.target.value as WeatherSettings["quality"]})}><option value="preview">{t("实时预览","Preview")}</option><option value="high">{t("高清天空","High")}</option></select></label>
    </>:<>
      <p className="weather-note">{t("云层运动使用世界坐标，风向表示吹向哪里；0° 为模型北方 (+Y)，90° 为东方 (+X)。","Cloud travel in world coordinates: 0° toward model north (+Y), 90° toward east (+X).")}</p>
      <svg className="weather-compass" viewBox="0 0 100 100" role="img" aria-label={t("云层移动方向","Cloud travel direction")}><circle cx="50" cy="50" r="34" fill="none" stroke="currentColor" opacity=".4"/><path d="M50 13V87M13 50H87" stroke="currentColor" opacity=".25"/><text x="50" y="11" textAnchor="middle">N</text><text x="91" y="54" textAnchor="middle">E</text><text x="50" y="98" textAnchor="middle">S</text><text x="9" y="54" textAnchor="middle">W</text><g transform={`rotate(${w.windBearingDeg} 50 50)`}><path d="M50 77V22M42 31L50 22L58 31" fill="none" stroke="#5ac8fa" strokeWidth="3" strokeLinecap="round"/></g></svg>
      {field("windSpeedMps","风速 m/s","Wind speed m/s",0,50,.5)}<small>{(w.windSpeedMps*3.6).toFixed(1)} km/h</small>
      {field("windBearingDeg","吹向方位 °","Travel bearing °",0,360,1)}
      <label className="weather-check"><input type="checkbox" checked={w.animate} onChange={e=>changeWeather({animate:e.target.checked})}/>{t("播放云层运动","Animate cloud motion")}</label>
      {field("timeScale","动画时间倍率 ×","Animation time multiplier ×",1,120,1)}
      <button type="button" onClick={()=>changeWeather({offsetEastM:0,offsetNorthM:0,animate:false})}>{t("定格并重置云位置","Freeze and reset cloud position")}</button>
    </>}
    <p className="weather-note">{t("可在渲染显示模式和 TOMO 渲染中查看。关闭程序天空将恢复所选 HDRI。仅影响天空、环境光和反射，不改变太阳几何阴影或植被。","Visible in Rendered mode and TOMO Render. Disable procedural sky to restore the selected HDRI. Affects sky, ambient light and reflections; not solar geometry shadows or vegetation.")}</p>
    <button type="button" onClick={()=>changeWeather(defaultWeather)}>{t("恢复云风默认值","Reset cloud & wind settings")}</button>
  </div>;
}
export function WeatherPanel({zh,shifted=false}:{zh:boolean;shifted?:boolean}){
  const mode=useSyncExternalStore(subscribeWeatherPanel,weatherPanelSnapshot,weatherPanelSnapshot);if(!mode)return null;
  const t=(cn:string,en:string)=>zh?cn:en;
  return <section className="weather-panel" style={{right:shifted?"min(280px,30%)":12}} role="group" aria-label={t("云和风设置","Cloud & wind settings")} data-testid="weather-panel">
    <header>{mode==="clouds"?<Cloud size={15}/>:<Wind size={15}/>}<strong>{t("云和风","Clouds & wind")}</strong><button type="button" aria-label={t("关闭云风面板","Close cloud & wind panel")} onClick={()=>showWeatherPanel(null)}><X size={15}/></button></header>
    <nav><button type="button" aria-pressed={mode==="clouds"} onClick={()=>showWeatherPanel("clouds")}>{t("云","Clouds")}</button><button type="button" aria-pressed={mode==="wind"} onClick={()=>showWeatherPanel("wind")}>{t("风","Wind")}</button></nav>
    <WeatherControls zh={zh} mode={mode}/>
  </section>;
}
export function EmbeddedWeatherControls({zh}:{zh:boolean}){
  return <div className="weather-embedded"><details><summary>{zh?"云设置":"Cloud settings"}</summary><WeatherControls zh={zh} mode="clouds"/></details><details><summary>{zh?"风设置":"Wind settings"}</summary><WeatherControls zh={zh} mode="wind"/></details></div>;
}

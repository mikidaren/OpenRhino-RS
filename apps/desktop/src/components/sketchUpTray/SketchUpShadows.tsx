import {useEffect,useId,useState,type CSSProperties,type KeyboardEvent} from "react";
import {daysInMonth,formatSolarTime,patchSunStudyState,solarPositionForState,type SunStudyState} from "../../rhino/sunStudy";
import type {RhinoOptionsState} from "../../types/blueprint";
import "./SketchUpShadows.css";

type Lighting=Pick<RhinoOptionsState["render"],"sunIntensity"|"ambientIntensity">;
export interface SketchUpShadowsProps {
  state:SunStudyState;
  onChange:(next:SunStudyState)=>void;
  lighting:Lighting;
  onLightingChange:(patch:Partial<Lighting>)=>void;
  language:"en"|"zh-CN";
  /** Clock display offset, not longitude or geolocation. */
  timeZone:number;
  onTimeZoneChange:(minutes:number)=>void;
  sunlightFaces:boolean;
  onSunlightFacesChange:(enabled:boolean)=>void;
}
const DAY=1440;
const clamp=(n:number,lo:number,hi:number)=>Math.min(hi,Math.max(lo,n));
const wrap=(n:number)=>((n%DAY)+DAY)%DAY;
const pad=(n:number)=>String(n).padStart(2,"0");
const offsets=Array.from({length:27},(_,i)=>(i-12)*60).concat([-570,-210,210,270,330,345,390,525,570,630,765,825]);

export const shadowClockMinutes=(solarHour:number,offset:number)=>wrap(Math.round(solarHour*60)+offset);
export const shadowSolarHour=(minutes:number,offset:number)=>wrap(minutes-offset)/60;
export function readShadowTime(text:string){
  const m=/^([01]?\d|2[0-3]):([0-5]\d)$/.exec(text.trim());
  return m ? Number(m[1])*60+Number(m[2]) : null;
}
export function readShadowDate(text:string){
  const m=/^(0?[1-9]|1[0-2])\/(0?[1-9]|[12]\d|3[01])$/.exec(text.trim());
  if(!m)return null;
  const month=Number(m[1]),day=Number(m[2]);
  return day<=daysInMonth(month)?{month,day}:null;
}
export function readShadowPercent(text:string){
  const value=text.trim();
  return /^\d{1,3}$/.test(value)&&Number(value)<=100 ? Number(value):null;
}
const displayClock=(minutes:number)=>`${pad(Math.floor(minutes/60))}:${pad(minutes%60)}`;
function offsetLabel(n:number){
  const a=Math.abs(n);
  return n===0 ? "UTC" : `UTC${n<0?"−":"+"}${pad(Math.floor(a/60))}:${pad(a%60)}`;
}
const pct=(value:number,max:number)=>Math.round(100*clamp(Number.isFinite(value)?value:0,0,max)/max);
type RGB=readonly [number,number,number];
const night:RGB=[82,102,134],dawn:RGB=[218,153,113],noon:RGB=[255,222,152],dusk:RGB=[199,128,106];
const mix=(a:RGB,b:RGB,t:number)=>`rgb(${a.map((n,i)=>Math.round(n+(b[i]!-n)*clamp(t,0,1))).join(" ")})`;
function gradient(sun:ReturnType<typeof solarPositionForState>,offset:number){
  const {sunriseHour:rise,sunsetHour:set,daylightHours}=sun;
  if(daylightHours<=0)return mix(night,night,0);
  return `linear-gradient(90deg,${Array.from({length:49},(_,i)=>{
    const h=shadowSolarHour(i*30,offset);
    const color=h<rise ? mix(night,dawn,(h-rise+1.5)/1.5)
      : h<=12 ? mix(dawn,noon,(h-rise)/Math.max(.01,12-rise))
      : h<=set ? mix(noon,dusk,(h-12)/Math.max(.01,set-12))
      : mix(dusk,night,(h-set)/1.5);
    return `${color} ${(i*100/48).toFixed(2)}%`;
  }).join(",")})`;
}
function Entry({value,label,onEnter,invalid,numeric=false}:{
  value:string;label:string;onEnter:(value:string)=>boolean;invalid:string;numeric?:boolean;
}){
  const [draft,setDraft]=useState(value),[bad,setBad]=useState(false);
  const errorId=useId();
  useEffect(()=>{setDraft(value);setBad(false);},[value]);
  function key(e:KeyboardEvent<HTMLInputElement>){
    if(e.key==="Escape"){e.preventDefault();setDraft(value);setBad(false);}
    if(e.key==="Enter"){e.preventDefault();e.currentTarget.blur();}
  }
  return <span className="su-shadows__entry-wrap">
    <input className="su-shadows__entry" type="text" value={draft}
      aria-label={label} aria-invalid={bad||undefined} aria-describedby={bad?errorId:undefined}
      title={bad?invalid:label} inputMode={numeric?"numeric":"text"}
      onChange={e=>{setDraft(e.target.value);setBad(false);}} onKeyDown={key}
      onBlur={()=>{
        if(draft===value){setBad(false);return;}
        const ok=onEnter(draft);
        setBad(!ok);
        if(ok)setDraft(value);
      }}/>
    <span id={errorId} className="su-shadows__entry-error" aria-live="polite">{bad?invalid:""}</span>
  </span>;
}
function LightRange({name,value,onChange,track,zh}:{
  name:string;value:number;onChange:(next:number)=>void;track:string;zh:boolean;
}){
  return <div className="su-shadows__field su-shadows__field--lights">
    <span className="su-shadows__label">{name}</span>
    <input className="su-shadows__range" type="range" min={0} max={100} value={value}
      style={{"--shadow-track":track} as CSSProperties} aria-label={zh?`${name}滑块`:`${name} slider`}
      aria-valuetext={`${value}%`} onChange={e=>onChange(Number(e.target.value))}/>
    <Entry value={String(value)} label={`${name} (%)`} numeric invalid={zh?"请输入 0–100。":"Enter 0–100."} onEnter={text=>{
      const n=readShadowPercent(text);
      if(n===null)return false;
      onChange(n);return true;
    }}/>
  </div>;
}

export function SketchUpShadows({
  state,onChange,lighting,onLightingChange,language,timeZone,onTimeZoneChange,sunlightFaces,onSunlightFacesChange,
}:SketchUpShadowsProps){
  const zh=language==="zh-CN", t=(a:string,b:string)=>zh?a:b;
  const site=solarPositionForState(state);
  const zone=Number.isFinite(timeZone)?Math.trunc(timeZone):0;
  const clock=shadowClockMinutes(state.solarHour,zone);
  const label=(h:number)=>formatSolarTime(h+zone/60);
  const patch=(change:Partial<SunStudyState>)=>onChange(patchSunStudyState(state,change));
  const clockHelp=t("仅偏移显示时间，不代表已给模型地理定位。跨午夜不会改变模型日期。",
    "Display-clock offset only, not a geolocation setting. Crossing midnight does not change the model date.");

  return <section className="su-shadows" aria-label={t("阴影","Shadows")} onKeyDown={e=>e.stopPropagation()}>
    <div className="su-shadows__top">
      <label className="su-shadows__check">
        <input type="checkbox" checked={state.shadows} onChange={e=>patch({shadows:e.target.checked})}/>{t("显示阴影","Show shadows")}
      </label>
      <label className="su-shadows__zone" title={clockHelp}>
        <span>{t("时区","Time zone")}</span>
        <select aria-label={t("时区","Time zone")} value={zone} onChange={e=>onTimeZoneChange(Number(e.target.value))}>
          {[...new Set([...offsets,zone])].sort((a,b)=>a-b).map(n=><option key={n} value={n}>{offsetLabel(n)}</option>)}
        </select>
      </label>
    </div>
    <p className="su-shadows__help">{clockHelp}</p>
    <div className="su-shadows__field">
      <span className="su-shadows__label">{t("时间","Time")}</span>
      <div className="su-shadows__axis">
        <input className="su-shadows__range" type="range" min={0} max={DAY-1} value={clock}
          aria-label={t("太阳时间滑块","Solar time slider")} aria-valuetext={displayClock(clock)}
          style={{"--shadow-track":gradient(site,zone)} as CSSProperties}
          onChange={e=>patch({solarHour:shadowSolarHour(Number(e.target.value),zone)})}/>
        <div className="su-shadows__ticks su-shadows__ticks--time">
          <span title={label(site.sunriseHour)}>{site.daylightHours>=24?t("极昼","Polar day"):t("日出","Sunrise")}</span>
          <span title={label(12)}>{t("正午","Noon")}</span>
          <span title={label(site.sunsetHour)}>{site.daylightHours<=0?t("极夜","Polar night"):t("日落","Sunset")}</span>
        </div>
      </div>
      <Entry value={displayClock(clock)} label={t("时间 (HH:MM)","Time (HH:MM)")}
        invalid={t("请使用 00:00–23:59。","Use 00:00–23:59.")} onEnter={text=>{
          const minutes=readShadowTime(text);
          if(minutes===null)return false;
          patch({solarHour:shadowSolarHour(minutes,zone)});return true;
        }}/>
    </div>
    <div className="su-shadows__field">
      <span className="su-shadows__label" title={t("模型日期","Model date")}>{t("日期","Date")}</span>
      <div className="su-shadows__axis">
        <input className="su-shadows__range" type="range" min={1} max={12} value={state.month}
          aria-label={t("月份滑块","Month slider")} aria-valuetext={`${pad(state.month)}/${pad(state.day)}`}
          style={{"--shadow-track":"linear-gradient(90deg,#98a9c2,#b8ccce,#d9c5a1,#9aaec9)"} as CSSProperties}
          onChange={e=>patch({month:Number(e.target.value)})}/>
        <div className="su-shadows__ticks su-shadows__ticks--months" aria-hidden="true">
          {Array.from({length:12},(_,i)=><span key={i}>{i+1}</span>)}
        </div>
      </div>
      <Entry value={`${pad(state.month)}/${pad(state.day)}`} label={t("日期 (MM/DD)","Date (MM/DD)")}
        invalid={t("请输入有效的模型日期 MM/DD。","Enter a valid model date (MM/DD).")} onEnter={text=>{
          const next=readShadowDate(text);
          if(!next)return false;
          patch(next);return true;
        }}/>
    </div>
    <div className="su-shadows__lighting">
      <LightRange zh={zh} name={t("亮面","Light level")} value={pct(lighting.sunIntensity,4)}
        track="linear-gradient(90deg,#55585e,#fff)" onChange={value=>onLightingChange({sunIntensity:value*4/100})}/>
      <LightRange zh={zh} name={t("暗面","Dark-side light")} value={pct(lighting.ambientIntensity,2)}
        track="linear-gradient(90deg,#16191d,#bdc1c7)" onChange={value=>onLightingChange({ambientIntensity:value*2/100})}/>
    </div>
    <label className="su-shadows__check su-shadows__check--bottom">
      <input type="checkbox" checked={sunlightFaces} onChange={e=>onSunlightFacesChange(e.target.checked)}/>
      {t("使用阳光参数区分明暗面","Use sun settings to distinguish light and dark faces")}
    </label>
  </section>;
}
export default SketchUpShadows;

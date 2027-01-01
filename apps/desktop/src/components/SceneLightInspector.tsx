import {useState} from "react";
import type {SceneLight} from "../core/sceneLightModel";
import {formatMeasurement,parseModelLength} from "../core/measurement";
import type {RhinoUnitSystem} from "../types/blueprint";
import {parseLightPoint} from "../app/sceneLightCommands";

export function SceneLightInspector({light,unit,zh,update,editable}:{light:SceneLight;unit:RhinoUnitSystem;zh:boolean;update:(patch:Partial<SceneLight>)=>boolean;editable:boolean}){
  const [message,setMessage]=useState("");
  const label=(en:string,cn:string)=>zh?cn:en;
  const report=(ok:boolean)=>setMessage(ok?"":label("No change; check the light value or layer.","未更改，请检查参数或图层。"));
  const apply=(patch:Partial<SceneLight>)=>report(update(patch));
  const text=(name:string,key:string,value:string,write:(value:string)=>void)=><label style={{display:"grid",gap:4,marginBottom:7}}>{name}<input disabled={!editable} key={key+value} defaultValue={value} aria-label={name} onBlur={e=>{if(e.target.value!==value)write(e.target.value);}} onKeyDown={e=>{e.stopPropagation();if(e.key==="Enter")e.currentTarget.blur();}}/></label>;
  const coordinate=(key:"position"|"target",name:string)=>text(name,key,light[key].map(v=>formatMeasurement(v,1,unit)).join(","),v=>{const parsed=parseLightPoint(v,unit);if(parsed)apply({[key]:parsed});else report(false);});
  const value=(key:"intensity"|"angleDeg"|"distance"|"width"|"height",name:string,measurement=false)=>{
    const current=light[key];return text(name,key,current===undefined?"":measurement?formatMeasurement(current,1,unit):String(current),v=>{
      const n=measurement?parseModelLength(v,unit):Number(v);
      if(n===null||!v.trim()||!Number.isFinite(n))report(false);else apply({[key]:n});
    });
  };
  return <section aria-label={label("Light properties","光源属性")} style={{display:"grid",gap:2,paddingBottom:12,borderBottom:"1px solid var(--line)"}} onKeyDown={e=>e.stopPropagation()}>
    <strong>{label("Light properties","光源属性")} · {light.kind}</strong>
    {text(label("Name","名称"),"name",light.name,v=>{if(v.trim())apply({name:v.trim()});else report(false);})}
    {coordinate("position",label("Source position","光源位置"))}
    {light.kind!=="PointLight"&&coordinate("target",label("Target position","目标位置"))}
    {value("intensity",label("Intensity","亮度"))}
    {(light.kind==="PointLight"||light.kind==="Spotlight")&&value("distance",label("Distance","衰减距离"),true)}
    {light.kind==="Spotlight"&&value("angleDeg",label("Cone angle","锥角"))}
    {["LinearLight","RectangularLight"].includes(light.kind)&&<>{value("width",label("Emitter width","发光宽度"),true)}{value("height",label("Emitter height","发光高度"),true)}</>}
    <label>{label("Color","颜色")} <input type="color" disabled={!editable} aria-label={label("Light color","光源颜色")} value={/^#[0-9a-f]{6}$/i.test(light.color)?light.color:"#ffffff"} onChange={e=>apply({color:e.target.value})}/></label>
    <label><input type="checkbox" disabled={!editable} checked={light.enabled} onChange={e=>apply({enabled:e.target.checked})}/>{label("Enabled","开启")}</label>
    {["LinearLight","RectangularLight"].includes(light.kind)?<small>{label("Viewport area lights do not cast shadows.","视口面光源暂不投射阴影。")}</small>:<label><input type="checkbox" disabled={!editable} checked={light.castShadow} onChange={e=>apply({castShadow:e.target.checked})}/>{label("Cast shadows","投射阴影")}</label>}
    {message&&<small role="status">{message}</small>}
  </section>;
}

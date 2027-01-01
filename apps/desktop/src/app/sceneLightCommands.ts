import {createSceneLight,SCENE_LIGHT_KINDS,translateSceneLight,type SceneLight,type SceneLightKind} from "../core/sceneLightModel";
import {parseModelLength} from "../core/measurement";
import type {ParsedCommand} from "../rhino/commands";
import type {LightPlacement} from "../rhino/interactive";
import type {RhinoUnitSystem} from "../types/blueprint";
import type {Pt} from "./types";
import {findOptString} from "./sceneHelpers";
import type {BeginInteractiveCommand,CommandLog} from "./commands/dispatch/commandContracts";

const isLightKind=(name:string):name is SceneLightKind=>SCENE_LIGHT_KINDS.includes(name as SceneLightKind);
const opt=(o:Record<string,string>,k:string)=>findOptString(o,[k]);
export function parseLightPoint(raw:string|undefined,unit:RhinoUnitSystem):Pt|undefined {
  if(raw===undefined)return;
  const bits=raw.split(",").map(v=>parseModelLength(v.trim(),unit));
  return bits.length===3&&bits.every(v=>v!==null)?bits as Pt:undefined;
}
function parseUp(raw:string|undefined):Pt|undefined {
  if(raw===undefined)return;
  const bits=raw.split(",").map(Number);
  return bits.length===3&&bits.every(Number.isFinite)&&Math.hypot(...bits)>0?bits as Pt:undefined;
}
function lightSettings(options:Record<string,string>,units:RhinoUnitSystem):Partial<SceneLight>|undefined {
  const result:Partial<SceneLight>={};
  const name=opt(options,"Name"),color=opt(options,"Color");
  if(name?.trim())result.name=name.trim();
  if(color?.trim())result.color=color.trim();
  for(const key of ["Intensity","Angle"] as const){
    const raw=opt(options,key);if(raw===undefined||!raw.trim())continue;
    const n=Number(raw);if(!Number.isFinite(n)||n<0||key==="Angle"&&(n<1||n>179))return;
    if(key==="Angle")result.angleDeg=n;else result.intensity=n;
  }
  for(const key of ["Distance","Width","Height"] as const){
    const raw=opt(options,key);if(raw===undefined||!raw.trim())continue;
    const n=parseModelLength(raw,units);if(n===null||n<0||key!=="Distance"&&n===0)return;
    if(key==="Distance")result.distance=n;else if(key==="Width")result.width=n;else result.height=n;
  }
  for(const key of ["Enabled","CastShadow"] as const){
    const raw=opt(options,key)?.trim().toLowerCase();if(!raw)continue;
    const yes=["true","1","yes","on"].includes(raw),no=["false","0","no","off"].includes(raw);
    if(!yes&&!no)return;
    if(key==="Enabled") result.enabled=yes;else result.castShadow=yes;
  }
  const up=opt(options,"Up");if(up?.trim()){const axis=parseUp(up);if(!axis)return;result.up=axis;}
  return result;
}
export function lightFromPlacement(geometry:LightPlacement,options:Record<string,string>,unit:RhinoUnitSystem):SceneLight|undefined {
  const settings=lightSettings(options,unit);
  return settings?createSceneLight(geometry.kind,{...settings,...geometry}):undefined;
}
type Ports={
  rows:()=>readonly SceneLight[];selected:()=>string|null;unit:()=>RhinoUnitSystem;
  editable:(light:SceneLight)=>boolean;select:(id:string|null)=>boolean;append:(light:SceneLight)=>boolean|Promise<boolean>;
  commit:(lights:SceneLight[],recoverMasks?:boolean)=>boolean;begin:BeginInteractiveCommand;log:CommandLog;
};
export function routeSceneLightCommand(parsed:ParsedCommand,p:Ports):boolean|Promise<boolean> {
  const name=parsed.spec.name;
  const options=parsed.options;
  if(isLightKind(name)){
    const settings=lightSettings(options,p.unit());
    if(!settings){p.log("error",name+": invalid light parameters.");return true;}
    const positionGiven=parsed.explicitOptions?.has("Position")||/\bPosition\s*=/i.test(parsed.rawArgs)||!parsed.explicitOptions&&parsed.hasExplicitArgs&&!!opt(options,"Position");
    if(!positionGiven&&!parsed.inMacro){p.begin(name,options,[]);return true;}
    const position=parseLightPoint(opt(options,"Position"),p.unit());
    const target=parseLightPoint(opt(options,"Target"),p.unit());
    if(!position||name!=="PointLight"&&(!target||Math.hypot(...position.map((v,i)=>v-target[i]))<=1e-9)){
      p.log("error",name+": specify distinct source and target points.");return true;
    }
    const light=createSceneLight(name,{...settings,position,...(target?{target}:{})});
    const added=p.append(light);
    if(typeof added==="boolean"){if(added)p.log("result",name+": created "+light.name+".");return true;}
    return added.then(ok=>{if(ok)p.log("result",name+": created "+light.name+".");return true;});
  }
  const rows=p.rows(),selected=p.selected(),light=rows.find(l=>l.id===selected);
  if(name==="Lights"){
    p.log("result",rows.length?rows.map(l=>l.name+" ["+l.kind+", "+l.intensity+(l.hidden?", hidden":"")+(l.locked?", locked":"")+((l.hidden||l.locked)?", ID="+l.id:"")+"]").join("; ")+". ShowLights/UnlockLights Name= to restore own hidden/locked lights.":"Lights: no scene lights.");return true;
  }
  if(name==="ShowLights"||name==="UnlockLights"){
    const key=name==="ShowLights"?"hidden":"locked",requested=opt(options,"Name")?.trim().toLowerCase();
    const matching=rows.filter(l=>l[key]&&(!requested||l.id.toLowerCase()===requested||l.name.toLowerCase()===requested));
    if(!matching.length){p.log("info",name+": no matching lights.");return true;}
    // A name may be shared; use the exact ID if the match is ambiguous.
    if(requested&&matching.length>1){p.log("info",name+": multiple lights share that name; use a light ID.");return true;}
    const ids=new Set(matching.map(l=>l.id));
    if(p.commit(rows.map(l=>ids.has(l.id)?{...l,[key]:false}:l),true))p.log("result",name+": restored "+matching.length+" light(s); layer visibility and locks remain unchanged.");
    return true;
  }
  if(name==="SelLight"){
    const editable=rows.filter(p.editable),requested=opt(options,"Name")?.trim().toLowerCase();
    const picked=requested?editable.find(l=>l.name.toLowerCase()===requested||l.id.toLowerCase()===requested)
      :editable[(editable.findIndex(l=>l.id===selected)+1)%editable.length];
    if(picked&&p.select(picked.id))p.log("result","SelLight: selected "+picked.name+".");
    else p.log("info","SelLight: no matching editable light.");
    return true;
  }
  if(name==="ClearLights"){
    const kept=rows.filter(l=>!p.editable(l));
    if(kept.length===rows.length){p.log("info","ClearLights: no editable lights to clear.");return true;}
    if(p.commit(kept)){p.select(null);p.log("result","ClearLights: removed "+(rows.length-kept.length)+" light(s).");}
    return true;
  }
  if(light&&["Delete","Move","Hide","Lock"].includes(name)){
    if(!p.editable(light)){p.log("info",name+": light is hidden or locked.");return true;}
    if(name==="Delete"){if(p.commit(rows.filter(l=>l.id!==light.id)))p.select(null);return true;}
    if(name==="Hide"||name==="Lock"){
      if(p.commit(rows.map(l=>l.id===light.id?{...l,...(name==="Hide"?{hidden:true}:{locked:true})}:l)))p.select(null);
      return true;
    }
    if(!parsed.hasExplicitArgs){p.begin("Move",{},[light.id]);return true;}
    const delta=parseLightPoint(opt(options,"Delta"),p.unit());
    if(!delta)p.log("error","Move: enter three coordinate offsets.");
    else p.commit(rows.map(l=>l.id===light.id?translateSceneLight(l,delta):l));
    return true;
  }
  return false;
}

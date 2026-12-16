import type { RhinoOptionsState } from "../../types/blueprint";

type EnvironmentMode = RhinoOptionsState["render"]["envStyle"];
type Palette = readonly [sky:string, horizon:string, far:string, near:string, sun:string];
export type EnvironmentCollection = "all" | "sky" | "landscape" | "studio" | "mine";

export const ENVIRONMENTS = [
  { id:"clear-coast", en:"Clear coast", zh:"晴朗海岸", collection:"sky", envStyle:"sky", colors:["#3f91c5","#c8e5f3","#678a9d","#2e6594","#fff0ba"], motif:0 },
  { id:"soft-overcast", en:"Soft overcast", zh:"柔和阴天", collection:"sky", envStyle:"overcast", colors:["#6d8196","#d4dde4","#909eaa","#687483","#f3f2ec"], motif:1 },
  { id:"alpine-lake", en:"Alpine lake", zh:"山间湖泊", collection:"landscape", envStyle:"sky", colors:["#527bba","#d0e7f4","#77859d","#305a79","#f8f0c4"], motif:3 },
  { id:"dune-light", en:"Dune light", zh:"沙丘暖光", collection:"landscape", envStyle:"sky", colors:["#514c78","#f3c39a","#c28768","#a95c4b","#ffe4af"], motif:4 },
  { id:"forest-edge", en:"Forest edge", zh:"林地边缘", collection:"landscape", envStyle:"overcast", colors:["#5d7e85","#c2d6c3","#709173","#325d4f","#f5dfab"], motif:5 },
  { id:"snow-field", en:"Snow field", zh:"雪原", collection:"landscape", envStyle:"overcast", colors:["#8ba7c7","#e0eaf1","#bacbd9","#91aec8","#fbf5db"], motif:6 },
  { id:"neutral-studio", en:"Neutral studio", zh:"中性工作室", collection:"studio", envStyle:"studio", colors:["#50596a","#cfd5e0","#a5acb9","#697487","#f8f8f4"], motif:7 },
  { id:"warm-courtyard", en:"Warm courtyard", zh:"暖色庭院", collection:"studio", envStyle:"studio", colors:["#8d9cb2","#eedbcb","#c5a087","#846e66","#fff4dc"], motif:8 },
] as const satisfies readonly {
  id:string; en:string; zh:string; collection:EnvironmentCollection;
  envStyle:EnvironmentMode; colors:Palette; motif:number;
}[];

export type SketchEnvironmentPresetId = "none" | typeof ENVIRONMENTS[number]["id"];
export function isSketchUpEnvironmentPresetId(value:unknown):value is SketchEnvironmentPresetId {
  return value==="none" || ENVIRONMENTS.some(preset=>preset.id===value);
}

export type SketchEnvironmentSettings = Readonly<{
  presetId:SketchEnvironmentPresetId;
  exposure:number;
  sunAzimuthDeg:number;
  /** Optional overrides keep a host's pre-existing viewport settings intact. */
  backgroundTop?:string;
  envStyle?:EnvironmentMode;
}>;

export type SketchEnvironmentBaseline = Readonly<{backgroundTop:string;envStyle:EnvironmentMode}>;
const BASELINE:SketchEnvironmentBaseline = {backgroundTop:"#18202b",envStyle:"sky"};
export const DEFAULT_SKETCH_ENVIRONMENT:SketchEnvironmentSettings = Object.freeze({
  presetId:"none",exposure:1,sunAzimuthDeg:135,
});

function bound(value:number,min:number,max:number,fallback:number) {
  return Number.isFinite(value) ? Math.min(max,Math.max(min,value)) : fallback;
}

export function environmentRenderPatch(settings:SketchEnvironmentSettings) {
  const preset=ENVIRONMENTS.find(item=>item.id===settings.presetId);
  const color=settings.backgroundTop;
  const envStyle=settings.envStyle??preset?.envStyle??BASELINE.envStyle;
  const azimuth=settings.sunAzimuthDeg;
  const sunAzimuthDeg=Number.isFinite(azimuth)
    ? (azimuth>=0 && azimuth<=360 ? azimuth : (azimuth%360+360)%360)
    : DEFAULT_SKETCH_ENVIRONMENT.sunAzimuthDeg;
  return {
    appearance:{viewportBgTop:color && /^#[a-f0-9]{6}$/i.test(color) ? color : preset?.colors[1]??BASELINE.backgroundTop},
    render:{
      envStyle:(envStyle==="sky" || envStyle==="overcast" ? envStyle : "studio") as EnvironmentMode,
      exposure:bound(settings.exposure,0.2,2.5,1),sunAzimuthDeg,
    },
  };
}

export function environmentSettingsFromOptions(options:{
  appearance:RhinoOptionsState["appearance"];
  render:RhinoOptionsState["render"] & {sketchUpEnvironmentPreset?:unknown};
}):SketchEnvironmentSettings {
  const stored=options.render.sketchUpEnvironmentPreset;
  const presetId=isSketchUpEnvironmentPresetId(stored) ? stored : "none";
  return {
    presetId,
    backgroundTop:presetId==="none" ? options.appearance.viewportBgTop : options.render.sketchUpEnvironmentBackground,
    envStyle:presetId==="none" ? options.render.envStyle : options.render.sketchUpEnvironmentLightStyle,
    exposure:options.render.exposure,sunAzimuthDeg:options.render.sunAzimuthDeg,
  };
}

/** A preset changes background and light style, not the explicit slider values. */
export function chooseEnvironment(settings:SketchEnvironmentSettings,presetId:SketchEnvironmentPresetId,
  baseline:SketchEnvironmentBaseline=BASELINE):SketchEnvironmentSettings {
  const {exposure,sunAzimuthDeg}=environmentRenderPatch(settings).render;
  return presetId==="none"
    ? {presetId,exposure,sunAzimuthDeg,backgroundTop:baseline.backgroundTop,envStyle:baseline.envStyle}
    : {presetId,exposure,sunAzimuthDeg};
}

type CollectionHistory = Readonly<{entries:readonly EnvironmentCollection[]; index:number}>;
export const FIRST_COLLECTION:CollectionHistory = Object.freeze({entries:Object.freeze(["all"] as const),index:0});
export function moveEnvironmentCollection(history:CollectionHistory,next:EnvironmentCollection|number):CollectionHistory {
  if(typeof next==="number"){
    const index=history.index+next;
    return index<0 || index>=history.entries.length ? history : {...history,index};
  }
  if(history.entries[history.index]===next) return history;
  const entries=[...history.entries.slice(0,history.index+1),next];
  return {entries,index:entries.length-1};
}

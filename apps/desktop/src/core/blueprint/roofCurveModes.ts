import type {NodeInstance,PinDef} from "../../types/blueprint";

// Keep historical pin IDs (including incoming wires), but render only the
// active mode's authoring inputs. The native Rust resolver uses the same mode
// names/legacy detection; no TS curve construction lives here.
const contracts = {
  "curve.catenary": {web:["from","to","sag","samples"], native:["origin","end","length","count"], legacy:"legacy_sag", nativeMode:"length", modes:["sag","length","legacy_sag"]},
  "curve.parabola": {web:["axis","up","span","height","samples"], native:["origin","length","count"], legacy:"span", nativeMode:"focus", modes:["span","focus"]},
  "curve.hyperbola": {web:["axis","up","a","b","extent","samples"], native:["radius","height","length","count"], legacy:"legacy_axes", nativeMode:"xy", modes:["axes","xy","legacy_axes"]},
} as const;
const contract=(kind:string)=>contracts[kind as keyof typeof contracts];
export const roofCurveModeChoices=(kind:string):readonly string[]=>contract(kind)?.modes??[];
export function roofCurveMode(node:NodeInstance,connected?:ReadonlySet<string>):string{
  const c=contract(node.kind);if(!c)return "";
  const mode=node.params.mode;
  if(mode?.kind==="String")return (c.modes as readonly string[]).includes(mode.value)?mode.value:"";
  const has=(p:string)=>p in node.params||!!connected?.has(p);
  const web=c.web.some(has),native=c.native.some(has);
  return web&&native?"":web?c.legacy:c.nativeMode;
}
export function roofCurveInputs(inputs:readonly PinDef[],node:NodeInstance,connected?:ReadonlySet<string>):readonly PinDef[]{
  const c=contract(node.kind);if(!c||connected?.has("mode"))return inputs;
  const m=roofCurveMode(node,connected);if(!m)return inputs;
  const native=m===c.nativeMode;
  const active:readonly string[]=native?c.native:c.web;
  return inputs.filter(p=>p.id==="mode"||!!connected?.has(p.id)||
    (p.id==="center"&&node.kind!=="curve.catenary")||
    (active.includes(p.id)&&(node.kind==="curve.catenary"||!['samples','count'].includes(p.id))))
    .map(p=>node.kind==="curve.parabola"&&m==="focus"&&p.id==="center"&&!node.params.center
      ? {...p,default_value:{kind:"Vec3",value:{x:0,y:0,z:2}}} : p);
}
export function roofCurveModeLabel(mode:string,zh:boolean):string{
  const labels:Record<string,[string,string]>={sag:["垂度","Sag"],length:["弧长（旧原生）","Arc length"],legacy_sag:["旧网页垂度","Legacy Web sag"],span:["跨度／矢高","Span / rise"],focus:["顶点／焦点","Vertex / focus"],axes:["自定义平面","Oriented axes"],xy:["XY 平面（旧原生）","XY plane"],legacy_axes:["旧网页双曲线","Legacy Web axes"]};
  return labels[mode]?.[zh?0:1]??(zh?"选择模式":"Choose mode");
}

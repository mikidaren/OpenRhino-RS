import type {ReferenceImage} from "./referenceImage";
import {MAX_REFERENCE_ORIGIN_M,MAX_REFERENCE_SIZE_M,MIN_REFERENCE_SIZE_M} from "./referenceImageLimits";

export type XY=readonly [number,number];
export type Pair=readonly [XY,XY];
export type RegionXY=readonly [number,number,number,number];
export type DrawingUnit="mm"|"cm"|"m"|"in"|"ft"|"km"|"mi"|"us-ft";
export const rawUnitMetres:Record<DrawingUnit,number>={mm:.001,cm:.01,m:1,in:.0254,ft:.3048,km:1000,mi:1609.344,"us-ft":1200/3937};
const declaredUnits:Record<string,DrawingUnit>={Millimeters:"mm",Centimeters:"cm",Meters:"m",Inches:"in",Feet:"ft",Kilometers:"km",Miles:"mi",UsSurveyFeet:"us-ft"};
export const declaredDrawingUnit=(value:unknown):DrawingUnit|undefined=>typeof value==="string"&&Object.prototype.hasOwnProperty.call(declaredUnits,value)?declaredUnits[value as keyof typeof declaredUnits]:undefined;
export type DwgFloorBinding={
  sourceSha256:string;sheetId:string;pngSha256:string;rasterSha256:string;nativeReceiptSha256?:string;
  level:string;elevationM:number;sourceUnits:string;nominalUnit:DrawingUnit;
  sourceRegionXY:RegionXY;rasterMapping:RasterSourceMapping;sourceAnchors:Pair;worldAnchorsM:Pair;metresPerSourceUnit:number;
  mappingState:"user_confirmed_nominal"|"manual_modified";measurementVerified:false;
};
export type RasterSourceMapping={pixels_per_source_unit:number;pixel_offset_xy:XY;source_origin_xy:XY;y_direction:"negative"};
const finite=(n:unknown):n is number=>typeof n==="number"&&Number.isFinite(n);
const xy=(v:unknown):v is XY=>Array.isArray(v)&&v.length===2&&v.every(finite);
const pair=(v:unknown):v is Pair=>Array.isArray(v)&&v.length===2&&v.every(xy);
export const sourceRegionXY=(v:unknown):v is RegionXY=>Array.isArray(v)&&v.length===4&&v.every(finite)&&v[2]>v[0]&&v[3]>v[1];
const sha=(s:unknown):s is string=>typeof s==="string"&&/^[0-9a-f]{64}$/.test(s);
export function sourceRasterMapping(v:unknown):RasterSourceMapping|undefined{
  if(!v||typeof v!=="object")return;
  const m=v as Partial<RasterSourceMapping>;
  if(finite(m.pixels_per_source_unit)&&m.pixels_per_source_unit>0&&xy(m.pixel_offset_xy)&&xy(m.source_origin_xy)&&m.y_direction==="negative")return m as RasterSourceMapping;
}
export function sourcePixel(m:RasterSourceMapping,p:XY):XY{
  if(!m||!xy(p))return [NaN,NaN];
  const ppsu=Number.isFinite(m.pixels_per_source_unit)&&m.pixels_per_source_unit>0?m.pixels_per_source_unit:NaN;
  return [m.source_origin_xy[0]+(p[0]-m.pixel_offset_xy[0])/ppsu,m.source_origin_xy[1]-(p[1]-m.pixel_offset_xy[1])/ppsu];
}
export function similarityFromAnchors(source:Pair,target:Pair){
  if(!pair(source)||!pair(target))return;
  const ds:[number,number]=[source[1][0]-source[0][0],source[1][1]-source[0][1]],dt:[number,number]=[target[1][0]-target[0][0],target[1][1]-target[0][1]];
  const span=Math.hypot(...ds),world=Math.hypot(...dt);
  if(!Number.isFinite(span)||!Number.isFinite(world)||span<=0||world<=0)return;
  const scale=world/span,rotation=Math.atan2(dt[1],dt[0])-Math.atan2(ds[1],ds[0]);
  const c=Math.cos(rotation),s=Math.sin(rotation);
  const transform=(p:XY):XY=>{const x=p[0]-source[0][0],y=p[1]-source[0][1];return [target[0][0]+scale*(c*x-s*y),target[0][1]+scale*(s*x+c*y)];};
  return {scale,rotation,transform};
}
export function sanitizeDwgFloorBinding(v:unknown):DwgFloorBinding|undefined{
  if(!v||typeof v!=="object")return;
  const b=v as Partial<DwgFloorBinding>;
  if(!sha(b.sourceSha256)||!sha(b.pngSha256)||!sha(b.rasterSha256)||b.nativeReceiptSha256!==undefined&&!sha(b.nativeReceiptSha256)||typeof b.sheetId!=="string"||!b.sheetId.trim()||typeof b.level!=="string"||!b.level.trim()||typeof b.sourceUnits!=="string"||!b.sourceUnits.trim()||!b.nominalUnit||!Object.prototype.hasOwnProperty.call(rawUnitMetres,b.nominalUnit)||!finite(b.elevationM)||!sourceRegionXY(b.sourceRegionXY)||!sourceRasterMapping(b.rasterMapping)||!pair(b.sourceAnchors)||!pair(b.worldAnchorsM)||!finite(b.metresPerSourceUnit)||b.metresPerSourceUnit<=0||!["user_confirmed_nominal","manual_modified"].includes(b.mappingState??"")||b.measurementVerified!==false)return;
  return {sourceSha256:b.sourceSha256,sheetId:b.sheetId,pngSha256:b.pngSha256,rasterSha256:b.rasterSha256,...(b.nativeReceiptSha256?{nativeReceiptSha256:b.nativeReceiptSha256}:{}),level:b.level,elevationM:b.elevationM,sourceUnits:b.sourceUnits,nominalUnit:b.nominalUnit,sourceRegionXY:b.sourceRegionXY,rasterMapping:b.rasterMapping!,sourceAnchors:b.sourceAnchors,worldAnchorsM:b.worldAnchorsM,metresPerSourceUnit:b.metresPerSourceUnit,mappingState:b.mappingState!,measurementVerified:false};
}
export function placeDwgFloorRaster(image:ReferenceImage,mapping:RasterSourceMapping,binding:Omit<DwgFloorBinding,"metresPerSourceUnit"|"mappingState"|"measurementVerified"|"rasterMapping">):ReferenceImage|undefined{
  if(!image||typeof image!=="object"||!Number.isFinite(image.pixelWidth)||image.pixelWidth<=0||!Number.isFinite(image.pixelHeight)||image.pixelHeight<=0||!sourceRasterMapping(mapping))return;
  const fit=similarityFromAnchors(binding.sourceAnchors,binding.worldAnchorsM);
  if(!fit||!Number.isFinite(binding.elevationM))return;
  const center=fit.transform(sourcePixel(mapping,[image.pixelWidth/2,image.pixelHeight/2]));
  const width=image.pixelWidth/mapping.pixels_per_source_unit*fit.scale,height=image.pixelHeight/mapping.pixels_per_source_unit*fit.scale;
  if(![...center,binding.elevationM].every(n=>Number.isFinite(n)&&Math.abs(n)<=MAX_REFERENCE_ORIGIN_M)||![width,height].every(n=>Number.isFinite(n)&&n>=MIN_REFERENCE_SIZE_M&&n<=MAX_REFERENCE_SIZE_M))return;
  const provenance=sanitizeDwgFloorBinding({...binding,rasterMapping:mapping,metresPerSourceUnit:fit.scale,mappingState:"user_confirmed_nominal",measurementVerified:false});
  if(!provenance)return;
  return {...image,name:binding.level+" · "+image.name,plane:"top",origin:{x:center[0],y:center[1],z:binding.elevationM},width,height,rotationRad:fit.rotation,opacity:.65,visible:true,dwgFloorBinding:provenance};
}

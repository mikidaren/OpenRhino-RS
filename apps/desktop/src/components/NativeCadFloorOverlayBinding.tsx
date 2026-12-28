import {useState} from "react";
import {NativeDwgFloorBinding} from "./NativeDwgFloorBinding";
import type {FloorUnderlayPort} from "../app/useDwgFloorUnderlays";
import type {AppLanguage} from "../i18n";
import {segments,type NativeDwgOverlay} from "../viewport/nativeDwgReferenceOverlay";
import type {DwgReferenceImage,Sheet} from "./NativeDwgReferenceInspector";

type Raster={sheet:Pick<Sheet,"sheet_id"|"sha256"|"width"|"height"|"title_occurrences"|"pixel_mapping"|"region_xy">;image:DwgReferenceImage};
async function rasterize(source:NativeDwgOverlay,layer?:string):Promise<Raster>{
  const [x0,y0,x1,y1]=source.source_bounds_xy,span=Math.max(x1-x0,y1-y0,1);
  const pad=span*.02,k=1536/(span+2*pad),width=Math.max(1,Math.ceil((x1-x0+2*pad)*k)),height=Math.max(1,Math.ceil((y1-y0+2*pad)*k));
  const canvas=document.createElement("canvas");canvas.width=width;canvas.height=height;
  const ctx=canvas.getContext("2d");if(!ctx)throw Error("Drawing raster unavailable");
  const origin:[number,number]=[x0-pad,y1+pad],scale=source.display_scale;
  const pixel=(x:number,y:number)=>[(x/scale+source.raw_origin_xy[0]-origin[0])*k,(origin[1]-y/scale-source.raw_origin_xy[1])*k];
  ctx.lineWidth=1;
  for(const batch of source.groups){
    if(layer!==undefined&&batch.source_layer!==layer)continue;
    const values=segments(batch.positions_f32le_base64,batch.segment_count);
    ctx.strokeStyle=`rgb(${batch.rgb.map(v=>Math.min(v,190)).join(",")})`;
    ctx.beginPath();for(let i=0;i<values.length;i+=6){const a=pixel(values[i],values[i+1]),b=pixel(values[i+3],values[i+4]);ctx.moveTo(a[0],a[1]);ctx.lineTo(b[0],b[1]);}ctx.stroke();
  }
  const pngBase64=canvas.toDataURL("image/png").split(",")[1],bytes=Uint8Array.from(atob(pngBase64),c=>c.charCodeAt(0));
  const sha256=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",bytes)),x=>x.toString(16).padStart(2,"0")).join("");
  const layerTag=layer===undefined?"":":"+Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",new TextEncoder().encode(layer))),x=>x.toString(16).padStart(2,"0")).join("");
  const sheetId=(source.source_kind==="dxf"?"native-dxf-linework":"native-dwg-linework")+layerTag,setId=source.attachment_id;
  return {sheet:{sheet_id:sheetId,sha256,width,height,region_xy:[origin[0],origin[1]-height/k,origin[0]+width/k,origin[1]],pixel_mapping:{pixels_per_source_unit:k,pixel_offset_xy:[0,0],source_origin_xy:origin,y_direction:"negative"}},image:{setId,sheetId,sha256,pngBase64}};
}
export function NativeCadFloorOverlayBinding({source,sourceName,layer,port,language}:{source:NativeDwgOverlay;sourceName?:string;layer?:string;port:FloorUnderlayPort;language:AppLanguage}){
  const [data,setData]=useState<Raster>(),[error,setError]=useState(""),[busy,setBusy]=useState(false);
  const zh=language==="zh-CN";
  return <div>{layer&&<small>{zh?"来源图层":"Source layer"}: {layer}</small>}<button type="button" disabled={busy} onClick={()=>{setBusy(true);setError("");void rasterize(source,layer).then(setData,e=>setError(String(e))).finally(()=>setBusy(false));}}>{zh?"准备源图线条底图（非测量）":"Prepare source linework underlay (not measured)"}</button>
    {error&&<small role="alert">{error}</small>}{data&&<NativeDwgFloorBinding displayName={[sourceName??source.source_kind?.toUpperCase()??"CAD",layer??(zh?"全部图层":"All layers")].join(" · ")} set={{source_sha256:source.source_sha256,source_units:source.source_units,resolved_units:source.source_units}} sheet={data.sheet} image={data.image} port={port} disabled={busy} language={language}/>}
  </div>;
}

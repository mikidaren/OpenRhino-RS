import {Box3,BufferAttribute,BufferGeometry,Color,Group,LineBasicMaterial,LineSegments,Vector3,SRGBColorSpace} from "three";
import {referenceStrokeContrast} from "../cad/referenceStrokeContrast";

export type RawDrawingBounds=[number,number,number,number];
export type NativeDwgSourceLayer={layer:string;exact_curve_count:number;display_only_or_unsupported_count:number};
export type NativeDwgOverlay={schema:"tomoai.native-dwg-reference-overlay/1";attachment_id:string;source_kind?:"dwg"|"dxf";source_sha256:string;source_units:string;physical_scale_verified:false;unitless_display_only:boolean;display_scale:number;source_bounds_xy:RawDrawingBounds;raw_origin_xy:[number,number];projection:"native_visible_source_xy";groups:{source_layer:string;rgb:[number,number,number];segment_count:number;positions_f32le_base64:string}[];segment_count:number;native_display_curve_count:number;native_display_mesh_count:number;source_layer_count:number;source_block_definition_count:number;decoded_annotation_count:number;text_glyphs_rendered:false;source_layers?:NativeDwgSourceLayer[];parser_warnings?:string[];max_editable_copy_curves?:number;source_unchanged:true;provider_calls:0;project_writes:0};
export type NativeDwgRegion={sourceSha256:string;region:RawDrawingBounds;label:string;receiptSha256?:string;origin?:"owner"|"native_preparation"|"tool_result";relatedRegions?:RawDrawingBounds[];eventSequence?:number;receiptId?:number};
export type NativeDwgOverlayView={source:NativeDwgOverlay;shown:boolean;selectedLayer?:string;region?:NativeDwgRegion;progress?:{origin:"native_preparation"|"tool_result";label:string;key:string;eventSequence?:number;receiptId?:number}};

export function validateDwgOverlay(value:NativeDwgOverlay,id:string,pin:string,kind?:string):NativeDwgOverlay {
  if((kind==="dxf"&&value.source_kind!=="dxf")||(kind==="dwg"&&value.source_kind!==undefined&&value.source_kind!=="dwg")||value.schema!=="tomoai.native-dwg-reference-overlay/1"||value.attachment_id!==id||value.source_sha256!==pin||value.projection!=="native_visible_source_xy"||value.source_unchanged!==true||value.provider_calls!==0||value.project_writes!==0||value.physical_scale_verified!==false||!Number.isFinite(value.display_scale)||value.display_scale<=0||!value.source_bounds_xy.every(Number.isFinite)||!value.raw_origin_xy.every(Number.isFinite)||!value.groups.length||value.groups.reduce((n,g)=>n+g.segment_count,0)!==value.segment_count)throw Error("Native drawing display receipt differs");
  return value;
}
const xy=(r:NativeDwgOverlay,p:[number,number])=>new Vector3((p[0]-r.raw_origin_xy[0])*r.display_scale,(p[1]-r.raw_origin_xy[1])*r.display_scale,0);
function geometry(data:Float32Array) {const g=new BufferGeometry();g.setAttribute("position",new BufferAttribute(data,3));return g;}
function nonpickable(g:BufferGeometry,m:LineBasicMaterial){const line=new LineSegments(g,m);line.raycast=()=>{};line.renderOrder=4;return line;}
export function segments(encoded:string,count:number):Float32Array {
  const decoded=atob(encoded);if(decoded.length!==count*24)throw Error("Native segment payload length differs");
  const bytes=Uint8Array.from(decoded,c=>c.charCodeAt(0));const values=new Float32Array(bytes.buffer);if(!values.every(Number.isFinite))throw Error("Invalid native linework coordinates");return values;
}
/** Native-sampled read-only drawing sibling; GPU points are display only. */
export function buildNativeDwgOverlay(ref:NativeDwgOverlay){
  const group=new Group();group.name="TOMOAI native DWG reference (read-only)";group.position.set(ref.raw_origin_xy[0]*ref.display_scale,ref.raw_origin_xy[1]*ref.display_scale,0);
  for(const batch of ref.groups){
    const original=new Color().setRGB(batch.rgb[0]/255,batch.rgb[1]/255,batch.rgb[2]/255,SRGBColorSpace);
    const material=new LineBasicMaterial({color:original,depthTest:false,toneMapped:false});
    const line=nonpickable(geometry(segments(batch.positions_f32le_base64,batch.segment_count)),material);line.name=batch.source_layer;
    const neutral=Math.max(...batch.rgb)-Math.min(...batch.rgb)<=12;
    if(neutral)line.onBeforeRender=(_renderer,scene)=>{const background=scene.background;material.color.copy(background instanceof Color?referenceStrokeContrast(original,background,true):original);};
    group.add(line);
  }
  const b=ref.source_bounds_xy,bounds=new Box3(xy(ref,[b[0],b[1]]).add(group.position),xy(ref,[b[2],b[3]]).add(group.position));
  let highlight:LineSegments|undefined;
  const disposeLine=(line:LineSegments)=>{line.removeFromParent();line.geometry.dispose();(line.material as LineBasicMaterial).dispose();};
  return {group,bounds,setLayer(layer:string|undefined){
    for(const line of group.children)if(line!==highlight)line.visible=!layer||line.name===layer;
  },setRegion(region:NativeDwgRegion|undefined){
    if(highlight){disposeLine(highlight);highlight=undefined;}
    if(!region||region.sourceSha256!==ref.source_sha256||!region.region.every(Number.isFinite))return;
    const regions=[region.region,...(region.relatedRegions??[])].filter(r=>r.every(Number.isFinite)&&r[2]>r[0]&&r[3]>r[1]);
    const pts=new Float32Array(regions.flatMap(([x0,y0,x1,y1])=>{const corners:[[number,number],[number,number],[number,number],[number,number]]=[[x0,y0],[x1,y0],[x1,y1],[x0,y1]];return corners.flatMap((p,i)=>[...xy(ref,p).toArray(),...xy(ref,corners[(i+1)%4]).toArray()]);}));
    if(!pts.length)return;
    highlight=nonpickable(geometry(pts),new LineBasicMaterial({color:0x00b8f0,depthTest:false,transparent:true,opacity:1,toneMapped:false}));highlight.renderOrder=8;highlight.name="Actual selected source region";group.add(highlight);
  },dispose(){for(const line of [...group.children] as LineSegments[])disposeLine(line);group.removeFromParent();}};
}
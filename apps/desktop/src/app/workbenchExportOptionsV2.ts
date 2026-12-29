type View="top"|"bottom"|"front"|"back"|"left"|"right";
type Options={format:"dxf";geometry:"model";ids?:readonly string[];selectedOnly?:boolean}|{format:"3dm";version:7|8}|{format:"svg"|"dxf";view:View};
const views:ReadonlySet<string>=new Set(["top","bottom","front","back","left","right"]);
const names=new Set(["ExportDXF","ExportCAD","ExportNative3DM","Export3DM","Make2D","Make2DSVG","Make2DDXF"]);
export const isWorkbenchExportV2=(name:string)=>names.has(name);
/** Parse options only. The export dialog and Rust session own paths, bytes and visibility. */
export function parseWorkbenchExportV2(name:string,raw:string):Options|undefined{
  if(!names.has(name)||raw.length>160)return;
  if(name==="ExportDXF"||name==="ExportCAD"){
    const trimmed=raw.trim();
    if(!trimmed)return {format:"dxf",geometry:"model"};
    const m=/^selectedonly\s*=\s*(yes|no|true|false|1|0)$/i.exec(trimmed);
    if(m&&name==="ExportDXF")return {format:"dxf",geometry:"model",selectedOnly:/^(yes|true|1)$/i.test(m[1]!)};
    return;
  }
  const fields=new Map<string,string>();
  if(raw.trim())for(const token of raw.trim().split(/\s+/)){
    const match=/^(version|format|view)=([a-z0-9]+)$/i.exec(token);if(!match)return;
    const key=match[1]!.toLowerCase();if(fields.has(key))return;
    fields.set(key,match[2]!.toLowerCase());
  }
  if(name==="ExportNative3DM"||name==="Export3DM"){
    if([...fields.keys()].some(k=>k!=="version"))return;
    const v=fields.get("version")??"8";
    return v==="7"||v==="8"?{format:"3dm",version:v==="7"?7:8}:undefined;
  }
  if(fields.has("version")||(name!=="Make2D"&&fields.has("format")))return;
  const format=name==="Make2DSVG"?"svg":name==="Make2DDXF"?"dxf":fields.get("format")??"svg";
  const view=fields.get("view")??"top";
  if((format!=="svg"&&format!=="dxf")||!views.has(view))return;
  return {format,view:view as View};
}

/** The visible label is a render snapshot; dispatch must read the owner again
 * on click so an old menu cannot send a replacement document to the wrong exporter. */
export function workbenchStepExportV2(locked:()=>boolean, exact:()=>void, ordinary:()=>void) {
  return {exact:locked(), run:()=>locked() ? exact() : ordinary()};
}

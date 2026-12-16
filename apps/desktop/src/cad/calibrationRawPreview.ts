import type { MeasurementUnit } from "../core/measurement";
import { decodeDxfImport } from "./decodeDxfImport";

export type SourceTag = Readonly<{id:string;sha256:string}>;
export type RawCadCalibrationEndpoint=Readonly<{
  space:"dxf-model-wcs-raw"; source:SourceTag; position:readonly [number,number,number];
  entityPath:readonly number[]; endpoint:0|1;
}>;
export type LengthBasis="drawing-dimension"|"site-measurement"|"verified-specification";
export type CalibrationDraftSummary=Readonly<{rawLength:number;knownMetres:number}>;
export type PreviewCalibrationRequest=Readonly<{
  source:SourceTag; endpoints:readonly [RawCadCalibrationEndpoint,RawCadCalibrationEndpoint];
  known:Readonly<{value:number;unit:MeasurementUnit;confirmedByUser:true;basis:LengthBasis;reference:string}>;
  mode:Readonly<{kind:"preserve-source-origin"}>;
}>;
export type StagePreviewCalibration=(input:PreviewCalibrationRequest)=>{ok:false;reason:string}|{ok:true;metresPerRawUnit:number;evidence:CalibrationDraftSummary};

const BYTES=4*1024*1024, MAX_LINES=12_000;
export const LINES_PER_PAGE=1200, SIZE={width:800,height:440};
type P=RawCadCalibrationEndpoint["position"];
type Field={code:number;value:string};
type Line={record:number;layer:string;start:P;end:P};
export type PreviewSource={name:string;source:SourceTag;lines:readonly Line[]};
function refuse():never{throw Error("Cannot prove original model-space LINE endpoints.");}
function value(fields:Field[],code:number,required=false){
  const matches=fields.filter(item=>item.code===code);
  if(matches.length>1 || (required && !matches.length)) return refuse();
  return matches[0]?.value;
}
function number(x:string|undefined){
  return x && /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/i.test(x) ? Number(x) : NaN;
}

/** Raw ENTITIES ordinals include skipped records. Require original coordinate
 * fields; do not use parser defaults, entity projections or display points. */
export function scanRawLines(text:string, requireOnlyLines=false):readonly Line[]{
  const rows=text.replace(/^\uFEFF/,"").split(/\r\n|\n|\r/);
  let i=0,section="",type="",record=0,eof=false,fields:Field[]=[];
  const lines:Line[]=[], header:Field[]=[],seen=new Set<string>();
  function next(){
    if(i+1>=rows.length || !/^\d{1,4}$/.test(rows[i]!.trim())) return refuse();
    return {code:Number(rows[i++]!.trim()),value:rows[i++]!.trim()};
  }
  function finish(){
    if(type==="LINE"){
      try {
        const paper=value(fields,67),layout=value(fields,410),visible=value(fields,60),thickness=value(fields,39);
        const dir=[value(fields,210),value(fields,220),value(fields,230)];
        const normal=dir.every(n=>n===undefined) || (dir[0]==="0" && dir[1]==="0" && dir[2]==="1");
        if((paper===undefined || paper==="0") && (layout===undefined || /^model$/i.test(layout)) &&
           (visible===undefined || visible==="0") && normal &&
           (!requireOnlyLines || thickness===undefined || number(thickness)===0)){
          const point=(x:number,y:number,z:number):P=>[number(value(fields,x,true)),number(value(fields,y,true)),number(value(fields,z,true))];
          const start=point(10,20,30),end=point(11,21,31),layer=value(fields,8,true);
          if(layer && layer.length<=100 && !/[\x00-\x1f]/.test(layer) && start.every(Number.isFinite) &&
            end.every(Number.isFinite) && start[2]===end[2] && start.some((n,k)=>n!==end[k]))
            lines.push({record,layer,start,end});
        }
      } catch { /* malformed or conflicting coordinates are not selectable */ }
    }
    fields=[];type="";
  }
  while(i+1<rows.length){
    const field=next(),tag=field.value.toUpperCase();
    if(field.code===0){
      if(section==="ENTITIES") finish();
      if(tag==="EOF"){if(section) return refuse();eof=true;break;}
      if(tag==="SECTION"){
        if(section) return refuse();
        const name=next();
        section=name.value.toUpperCase();
        if(name.code!==2 || !section || seen.has(section)) return refuse();
        seen.add(section);continue;
      }
      if(tag==="ENDSEC"){if(!section) return refuse();section="";continue;}
      if(section==="ENTITIES"){if(++record>25_000) return refuse();type=tag;}
    } else if(section==="ENTITIES" && type==="LINE") fields.push(field);
    if(section==="HEADER" && field.code!==999) header.push(field);
  }
  const units=header.flatMap((field,j)=>field.code===9 && field.value.toUpperCase()==="$INSUNITS" ? [header[j+1]] : []);
  if(!eof || rows.slice(i).some(row=>row.trim()) || !seen.has("ENTITIES") || !lines.length ||
    lines.length>MAX_LINES || (requireOnlyLines && lines.length!==record) ||
    units.length>1 || (units.length===1 &&
      (units[0]?.code!==70 || units[0]?.value!=="0"))) return refuse();
  return lines;
}

export async function readCalibrationSource(file:File, minimumLines=2, requireOnlyLines=false):Promise<PreviewSource>{
  if(!/\.dxf$/i.test(file.name) || file.size>BYTES || !crypto.subtle) return refuse();
  const buffer=await file.arrayBuffer();
  const lines=scanRawLines(decodeDxfImport(new Uint8Array(buffer)),requireOnlyLines);
  if(lines.length<minimumLines) return refuse();
  const sha256=Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256",buffer)),
    x=>x.toString(16).padStart(2,"0")).join("");
  return {name:file.name.replace(/[\x00-\x1f\x7f]/g,"").slice(0,160),
    source:{id:"proof-"+crypto.randomUUID(),sha256},lines};
}

export function parseKnownPreviewLength(text:string){
  const m=/^(\d+(?:\.\d+)?|\.\d+)\s*(mm|cm|m|ft|in|毫米|厘米|米|英尺|英寸)$/i.exec(text.trim());
  if(!m) return null;
  const units:Record<string,MeasurementUnit>={毫米:"mm",厘米:"cm",米:"m",英尺:"ft",英寸:"in"};
  const n=Number(m[1]),label=m[2]!.toLowerCase();
  return Number.isFinite(n)&&n>0 ? {value:n,unit:units[label]??label as MeasurementUnit} : null;
}

/** Fit the bounded page for display. Search all source endpoints on click,
 * so paging cannot hide an overlapping endpoint and mint fake uniqueness. */
export function topCalibrationView(file:PreviewSource,page:number){
  const lines=file.lines.slice(page*LINES_PER_PAGE,(page+1)*LINES_PER_PAGE);
  if(!lines.length || page<0 || !Number.isSafeInteger(page)) return null;
  const visible=new Set(lines.map(line=>line.record));
  let minX=Infinity,maxX=-Infinity,minY=Infinity,maxY=-Infinity;
  for(const line of lines) for(const [x,y] of [line.start,line.end]){
    minX=Math.min(minX,x);maxX=Math.max(maxX,x);minY=Math.min(minY,y);maxY=Math.max(maxY,y);
  }
  const dx=maxX-minX,dy=maxY-minY;
  const k=Math.min(dx ? 736/dx : Infinity,dy ? 376/dy : Infinity);
  if(!Number.isFinite(k)||k<=0) return null;
  const project=(p:P)=>[40+(p[0]-minX)*k,400-(p[1]-minY)*k] as const;
  return {lines,project,pick(x:number,y:number,radius=9){
    if(!Number.isFinite(x)||!Number.isFinite(y)) return {ok:false as const,reason:"none"};
    let hit:RawCadCalibrationEndpoint|undefined;
    for(const line of file.lines) for(const endpoint of [0,1] as const){
      const position=endpoint===0 ? line.start : line.end;
      const [px,py]=project(position);
      if(!Number.isFinite(px)||!Number.isFinite(py)||Math.hypot(px-x,py-y)>radius) continue;
      if(hit) return {ok:false as const,reason:"ambiguity"};
      hit={space:"dxf-model-wcs-raw",source:file.source,position,entityPath:[line.record],endpoint};
    }
    if(!hit) return {ok:false as const,reason:"none"};
    if(!visible.has(hit.entityPath[0]!)) return {ok:false as const,reason:"off-page"};
    return {ok:true as const,endpoint:hit};
  }};
}

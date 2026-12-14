import { parseDxfText } from "./tomoCad";

type Point = { x:number; y:number; z:number };
type Vertex = Omit<Point,"z"> & { bulge:number; startWidth?:number; endWidth?:number };
type Entity = {
  type:string; layer:string; isInPaperSpace?:boolean; isVisible:boolean; thickness?:number;
  startPoint?:Point; endPoint?:Point; extrusionDirection:Point; constantWidth?:number;
  vertices?:Vertex[]; numberOfVertices?:number; elevation?:number; flag:number;
};
type Layer = {name:string; off:boolean; locked:boolean; frozen:boolean};
export interface LocalConverter {
  wasmInstance: {
    FS: { writeFile:(path:string,bytes:Uint8Array)=>void; unlink:(path:string)=>void };
    dwg_read_file:(path:string)=>{error:number;data:number};
    dwg_free:(ptr:number)=>void;
  };
  convertEx:(ptr:number)=>{
    stats:{unknownEntityCount:number;invalidMeshCount:number};
    database:{header:{INSUNITS?:number};entities:Entity[];tables:{LAYER:{entries:Layer[]}}};
  };
  dwg_write_dxf:(file:ArrayBuffer)=>Uint8Array|null;
}

export class DwgLineError extends Error {}

function check(ok:unknown, reason="Inconsistent DWG conversion"): asserts ok {
  if (!ok) throw new DwgLineError(reason);
}

// dwg_write_dxf alone overwrites noncritical read errors in 0.9.11. Inspect
// the read status and source model separately in this disposable worker.
function inspect(reader:LocalConverter, bytes:ArrayBuffer) {
  const m=reader.wasmInstance;
  m.FS.writeFile("source.dwg",new Uint8Array(bytes));
  try {
    const {error,data}=m.dwg_read_file("source.dwg");
    check(error===0 && data,"DWG read failed or returned warnings");
    try { return reader.convertEx(data); } finally { m.dwg_free(data); }
  } finally { m.FS.unlink("source.dwg"); }
}

export function convertDwgLines(reader:LocalConverter, bytes:ArrayBuffer) {
  const {stats,database:{header,entities,tables}}=inspect(reader,bytes);
  check(stats.unknownEntityCount===0 && stats.invalidMeshCount===0 && entities.length && entities.length<=20000,
    "Empty, unsupported or oversized DWG model");
  check(header.INSUNITS===4 || header.INSUNITS===1,"DWG lines require declared millimetres or inches");
  check(entities.every(e=>!e.isInPaperSpace && e.isVisible && !e.thickness &&
    (e.type==="LINE" || e.type==="LWPOLYLINE")),"Only model-space LINE and straight LWPOLYLINE are supported");
  const dx=reader.dwg_write_dxf(bytes);
  check(dx && dx.length && dx.length<=4*1024*1024,"No usable DXF within 4 MiB");
  const text=new TextDecoder("utf-8",{fatal:true}).decode(dx);
  check(/(?:^|\n)\s*0\s*\r?\nEOF\s*$/.test(text));
  const doc=parseDxfText(text);
  check(doc.acadVersion==="AC1032" && doc.insunits===header.INSUNITS && doc.bounds.valid &&
    !doc.skippedPaperSpace && !doc.warnings.length && doc.entities.length===entities.length);
  const layers=new Map(doc.layers.map(l=>[l.name,l]));
  for(const l of tables.LAYER.entries) {
    const d=layers.get(l.name);
    check(d && d.visible===!l.off && d.frozen===l.frozen && d.locked===l.locked);
  }
  // Require one-for-one order and coordinates; reject partial translations.
  for(const [i,src] of entities.entries()) {
    const e=doc.entities[i];
    check(e.kind===src.type && e.layer===src.layer && !e.lwPlane && layers.has(e.layer));
    const poly=e.kind==="LWPOLYLINE";
    const n=src.extrusionDirection;
    check(n.x===0 && n.y===0 && (n.z===1 || (poly && n.z===0)));
    if(poly) check(src.vertices?.length && src.vertices.length===src.numberOfVertices &&
      !src.constantWidth && src.vertices.every(v=>!v.bulge && !v.startWidth && !v.endWidth) &&
      e.closed===!!(src.flag&512) && e.vertices?.every(v=>v.bulge===0));
    const expected=poly ? src.vertices!.map(v=>[v.x,v.y,src.elevation!]) :
      [src.startPoint!,src.endPoint!].map(p=>[p.x,p.y,p.z]);
    const points=poly ? e.vertices!.map(v=>v.p) : [e.start!,e.end!];
    check(points.length>=2 && points.length===expected.length && points.every((p,j)=>
      p.every((c,k)=>Number.isFinite(c) && Math.abs(c-expected[j][k])<=1e-8)) &&
      points.some(p=>p.some((c,k)=>c!==points[0][k])));
  }
  return doc;
}

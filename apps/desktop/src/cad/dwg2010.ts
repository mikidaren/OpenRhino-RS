import type { LocalConverter } from "./dwgLineCheck";
import { parseDxfText } from "./tomoCad";

type Converter = Pick<LocalConverter,"wasmInstance"|"dwg_write_dxf">;

// A partial, editable reference, never a certificate that all source objects
// survived. The 0.9.12 DXF writer does not preserve the native read status.
export function convertDwg2010(reader:Converter, bytes:ArrayBuffer) {
  if (bytes.byteLength<128 || bytes.byteLength>2*1024*1024 ||
      new TextDecoder().decode(new Uint8Array(bytes,0,6))!=="AC1024") throw Error("Invalid DWG");
  const m=reader.wasmInstance;
  m.FS.writeFile("source.dwg",new Uint8Array(bytes));
  let readStatus:0|4;
  try {
    const {error,data}=m.dwg_read_file("source.dwg");
    // Only UNHANDLEDCLASS alone is allowed alongside ordinary geometry.
    // On a hard error discard the entire single-use worker and its heap.
    if (!data || (error!==0 && error!==4)) throw Error("Invalid DWG");
    readStatus=error;
    m.dwg_free(data);
  } finally { m.FS.unlink("source.dwg"); }
  const dx=reader.dwg_write_dxf(bytes);
  if (!dx?.length || dx.length>16*1024*1024) throw Error("Invalid DWG translation");
  const text=new TextDecoder("utf-8",{fatal:true}).decode(dx);
  if (!/(?:^|\n)[ \t]*0[ \t]*\r?\nEOF\s*$/.test(text)) throw Error("Incomplete DWG translation");
  const doc=parseDxfText(text,false,readStatus);
  if (doc.acadVersion!=="AC1024" || !doc.bounds.valid || !doc.entities.length || doc.entities.length>50000)
    throw Error("No usable DWG model");
  return doc;
}

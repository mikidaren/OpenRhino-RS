import { decodeGbkEvidence, requireGbkHeader, requireUtf8FormatWithAnsiTag } from "./gbkEvidence";

export const DXF_ENCODING_ERROR = "DXF_ENCODING_UNSUPPORTED";

export function dxfEncodingGuidance(zh: boolean): string {
  return zh
    ? "无法确认 DXF 的文字编码，未导入图元。请在原 CAD 软件中另存为 2007 或更新版本的 UTF-8 DXF 后重试。"
    : "DXF text encoding could not be confirmed. Nothing was imported. Save a UTF-8 DXF (2007 or newer) from the source CAD application and try again.";
}

// Group codes and encoding declarations are ASCII in both encodings. Scan
// only a bounded, complete HEADER, preserving group-code/value parity.
function readEncodingHeader(bytes: Uint8Array) {
  const lines = new TextDecoder("iso-8859-1").decode(bytes.subarray(0, 256 * 1024)).split(/\r\n|\n|\r/);
  const header: {code:number;value:string}[] = [];
  let mode = "", count = 0;
  for (let i=0; i+1<lines.length; i+=2) {
    const raw = lines[i].trim();
    if (!/^\d+$/.test(raw)) break;
    const code = Number(raw);
    const value = lines[i+1].trim().toUpperCase();
    if (code === 0 && value === "SECTION" && lines[i+2]?.trim() === "2") {
      mode = lines[i+3]?.trim().toUpperCase() ?? "";
      i+=2;
      if (mode === "HEADER" && ++count > 1) throw Error(DXF_ENCODING_ERROR);
      if (count && mode === "ENTITIES") break;
    } else if (code === 0 && value === "ENDSEC") {
      if (mode === "HEADER") mode = "DONE";
      else if (mode) mode = "";
    } else if (mode === "HEADER" && code !== 999) header.push({code,value});
  }
  return mode === "HEADER" ? [] : header;
}

export function decodeDxfImport(bytes: Uint8Array): string {
  if (!bytes) throw Error(DXF_ENCODING_ERROR);
  let utf8: string | undefined;
  try { utf8 = new TextDecoder("utf-8", {fatal:true}).decode(bytes); }
  catch { /* Legacy decoding requires explicit format evidence below. */ }
  if (utf8 !== undefined && !/[^\x00-\x7f]/.test(utf8)) return utf8;
  const utf8Bom = bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf;
  if (utf8Bom) {
    if (utf8 === undefined) throw Error(DXF_ENCODING_ERROR);
    return utf8;
  }
  const header = readEncodingHeader(bytes);
  const pages = header.flatMap((field,i) => field.code === 9 && field.value === "$DWGCODEPAGE" ? [header[i+1]] : []);
  const page = pages.length === 1 && pages[0]?.code === 3 ? pages[0].value : "";
  if (page === "ANSI_936") {
    let legacy = false;
    try { requireGbkHeader(header); legacy = true; }
    catch { /* A modern ANSI tag is handled below as UTF-8 metadata. */ }
    if (legacy) {
      try { return decodeGbkEvidence(bytes); }
      catch { throw Error(DXF_ENCODING_ERROR); }
    }
  }
  try {
    if (utf8 !== undefined) {
      if (pages.length && !/^(UTF-?8|ANSI_65001)$/.test(page)) requireUtf8FormatWithAnsiTag(header);
      return utf8;
    }
    throw Error(DXF_ENCODING_ERROR);
  } catch {
    throw Error(DXF_ENCODING_ERROR);
  }
}

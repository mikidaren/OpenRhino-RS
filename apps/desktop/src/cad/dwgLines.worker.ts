import { convertDwgLines, DwgLineError, type LocalConverter } from "./dwgLineCheck";

// Single-use, explicitly provisioned local build. Do not add a CDN fallback.
async function prepare() {
  if (import.meta.env.VITE_COMMUNITY_DWG_LINES !== "1" || !/^https?:$/.test(self.location.protocol))
    throw Error("DWG pilot disabled");
  const dir = new URL("./dwg-lines-0.9.11/",self.location.href);
  const entry = new URL("dist/libredwg-web.js",dir);
  const { LibreDwg } = await import(/* @vite-ignore */ entry.href);
  const reader:LocalConverter = await LibreDwg.create(new URL("wasm",dir).href);
  self.onmessage = ({data}:MessageEvent<ArrayBuffer>) => {
    self.onmessage = null;
    try { self.postMessage({doc:convertDwgLines(reader,data)}); }
    catch(e) { self.postMessage({error:e instanceof DwgLineError ? e.message : "DWG conversion failed"}); }
  };
  self.postMessage({ready:true});
}
prepare().catch(()=>self.postMessage({error:"Local DWG assets unavailable"}));

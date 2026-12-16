import { convertDwg2010 } from "./dwg2010";

// Private opt-in build only. No network conversion or bundled decoder.
async function prepare() {
  if (import.meta.env.VITE_COMMUNITY_DWG_2010 !== "1" || !/^https?:$/.test(self.location.protocol))
    throw Error("DWG pilot disabled");
  const dir = new URL("./dwg-2010-0.9.12/",self.location.href);
  const entry = new URL("dist/libredwg-web.js",dir);
  const { LibreDwg } = await import(/* @vite-ignore */ entry.href);
  const reader = await LibreDwg.create(new URL("wasm",dir).href);
  self.onmessage = ({data}:MessageEvent<ArrayBuffer>) => {
    self.onmessage = null;
    try { self.postMessage({doc:convertDwg2010(reader,data)}); }
    catch { self.postMessage({error:"DWG conversion failed"}); }
  };
  self.postMessage({ready:true});
}
prepare().catch(()=>self.postMessage({error:"Local DWG assets unavailable"}));

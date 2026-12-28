import fs from "node:fs";
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";
const [dir,out]=process.argv.slice(2),w=await import(pathToFileURL(dir+"/prism.js").href);
await w.default({module_or_path:fs.readFileSync(dir+"/prism_bg.wasm")});
let rev=0;
const send=(op,extra={})=>{
  const reply=JSON.parse(w.session_command_v2(JSON.stringify({protocolVersion:2,documentId:"pack4-subd-fixture",op,...(op==="open"?{}:{expectedRevision:rev}),...extra})));
  assert(reply.ok,JSON.stringify({op,error:reply.error}));rev=reply.revision;return reply.result;
};
const xyz=([x,y,z])=>({x,y,z});
const line=(id,start,end)=>({type:"line",id,start:xyz(start),end:xyz(end)});
const source=[
  line("revolve-profile",[9,4,0],[10,4,3]),
  line("loft-first",[-8,5,0],[-4,5,0]),
  line("loft-second",[-8,8,2],[-4,8,2]),
  line("pipe-a",[0,7,0],[2,9,1]),
  line("pipe-b",[2,9,1],[4,7,2]),
  line("pipe-c",[2,9,1],[2,12,0]),
  line("view-marker",[-10,-7,0],[12,-7,0]), // extent witness, never a modeling operand
];
send("open");for(const command of source)send("execute",{command});
fs.writeFileSync(out,JSON.stringify({kernelRevision:rev,kernelCheckpoint:send("checkpoint").archive}));

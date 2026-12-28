import fs from "node:fs";
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";
const [dir,out]=process.argv.slice(2),w=await import(pathToFileURL(dir+"/prism.js").href);
await w.default({module_or_path:fs.readFileSync(dir+"/prism_bg.wasm")});
let rev=0;
const request=(op,extra={})=>{
  const reply=JSON.parse(w.session_command_v2(JSON.stringify({documentId:"pack3-control-fixture",protocolVersion:2,op,...(op==="open"?{}:{expectedRevision:rev}),...extra})));
  assert(reply.ok,JSON.stringify({op,error:reply.error}));rev=reply.revision;return reply.result;
};
const xyz=(x,y,z)=>({x,y,z});
const curve={type:"nurbs_curve",id:"rational-elevated",degree:3,knots:[0,0,0,0,1,1,1,1],
  controls:[[-5,0,2,1],[-3,2,2.5,.75],[-1,-1,3,1.25],[0,0,2,1]],closed:false};
const surface={type:"extra_surface_op",output_prefix:"rational-panel",op:{op:"srf_pt_grid",u_count:4,v_count:4,degree_u:3,degree_v:3,
  points:Array.from({length:16},(_,i)=>{const u=Math.floor(i/4)/3,v=i%4/3;return xyz(2+3*u,-1+3*v,1+u*v*.8);})}};
request("open");for(const command of [curve,surface])request("execute",{command});
const archive=request("checkpoint").archive;
fs.writeFileSync(out,JSON.stringify({kernelRevision:rev,kernelCheckpoint:archive}));

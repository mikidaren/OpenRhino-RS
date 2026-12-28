import fs from "node:fs";
import assert from "node:assert/strict";
import {pathToFileURL} from "node:url";
const [dir,out]=process.argv.slice(2),w=await import(pathToFileURL(dir+"/prism.js").href);
await w.default({module_or_path:fs.readFileSync(dir+"/prism_bg.wasm")});
let rev=0;
const request=(op,extra={})=>{
  const reply=JSON.parse(w.session_command_v2(JSON.stringify({documentId:"wave5-browser-fixture",protocolVersion:2,op,...(op==="open"?{}:{expectedRevision:rev}),...extra})));
  assert(reply.ok,JSON.stringify({op,extra,error:reply.error}));rev=reply.revision;return reply.result;
};
const xyz=(x,y,z)=>({x,y,z});
const frame=(x,y,z)=>({origin:xyz(x,y,z),x_axis:xyz(1,0,0),y_axis:xyz(0,1,0),normal:xyz(0,0,1)});
const commands=[
  ...[
    ["match-a",0,0,0,0],["match-b",2.34,0,0.2,0.38],
    ["merge-a",-6,0,0,0],["merge-b",-4,0,0,0.42]
  ].map(([output_prefix,x0,y0,z0,rise])=>({type:"extra_surface_op",output_prefix,op:{op:"srf_pt_grid",u_count:4,v_count:4,degree_u:3,degree_v:3,
    points:Array.from({length:16},(_,i)=>{const u=Math.floor(i/4)/3,v=i%4/3;return xyz(x0+2*u,y0+3*v,z0+rise*u*u);})}})),
  {type:"box",id:"move-target",placement:frame(-4,-4,0),width:2,depth:2,height:2},
  {type:"box",id:"move-boundary",placement:frame(0,-4,0),width:2,depth:2,height:4},
];
request("open");for(const command of commands)request("execute",{command});
const archive=request("checkpoint").archive;
fs.writeFileSync(out,JSON.stringify({kernelRevision:rev,kernelCheckpoint:archive}));

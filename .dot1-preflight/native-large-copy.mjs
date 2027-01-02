import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {createHash} from "node:crypto";
import {pathToFileURL} from "node:url";
const [genArg,outArg,sideArg="64",mode="warm"]=process.argv.slice(2);
const gen=path.resolve(genArg),out=path.resolve(outArg),side=Number(sideArg),N=side*side;
const {initSync,session_command_v2}=await import(pathToFileURL(path.join(gen,"prism.js")));
const wasm=fs.readFileSync(path.join(gen,"prism_bg.wasm"));
const t=performance.now();initSync({module:wasm});console.log(JSON.stringify({phase:"wasm-init",ms:performance.now()-t,wasmSHA:createHash("sha256").update(wasm).digest("hex"),N,mode}));
fs.mkdirSync(out,{recursive:true});
const measurements=[];
const compact=process.env.TOMO_COMPACT_COPY==="1";
const tag=mode+(compact?"-compact":"");
const point=(x,y,z)=>({x,y,z}), v=(x,y,z)=>({kind:"Vec3",value:point(x,y,z)}), I=value=>({kind:"Int",value}), F=value=>({kind:"Float",value});
function send(doc,op,extra={},label=op,strict=true){
 const req={protocolVersion:2,documentId:doc,op,...extra};
 const a=performance.now(),input=JSON.stringify(req),b=performance.now(),raw=session_command_v2(input),c=performance.now(),r=JSON.parse(raw),d=performance.now();
 const result=r.result??{}, status=r.ok===true;
 const record={phase:label,ok:r.ok,rev:r.revision,serializeMs:b-a,wasmMs:c-b,parseMs:d-c,inputBytes:Buffer.byteLength(input),outputBytes:Buffer.byteLength(raw),error:r.error,views:result.views?.length,changed:result.changedViews?.length,created:result.reply?.output?.change?.upserted?.length,topologyCreated:result.reply?.output?.change?.topology?.created?.length,archiveBytes:result.archive?.length,keys:Object.keys(result)};
 measurements.push(record);console.log(JSON.stringify(record));fs.writeFileSync(path.join(out,tag+"-metrics.json"),JSON.stringify(measurements,null,2));
 if(strict&&!status)throw Error(JSON.stringify(record));
 return r;
}
const wire=(a,p,b,q)=>({id:a+"."+p+">"+b+"."+q,from_node:a,from_pin:p,to_node:b,to_pin:q});
const graph={version:"1",name:"Synthetic native Copy " + N,description:"Exact boxes only baseline",nodes:[
 {id:"stock",kind:"solid.box",position:[0,0],params:{center:v(0,0,.5),width:F(1),depth:F(1),height:F(1)}},
 {id:"seed",kind:"list.array_2d",position:[280,0],params:{count_x:I(side),count_y:I(side),step_x:F(2),step_y:F(2),step_z:F(0)}}
],wires:[wire("stock","geometry","seed","geometry")]};
const id=i=>`stock-${String(i).padStart(5,"0")}`;
const produced=Array.from({length:N},(_,i)=>({node:"seed",port:"list",item:i,body:id(i)}));
const doc="copy-"+side+"-"+mode;
if(mode==="cold"){
 const archive=fs.readFileSync(path.join(out,"baseline.kernel.json"),"utf8");
 assert.equal(send(doc,"stage_open",{archive},"cold-open").revision,1);
}else{
 send(doc,"open");
 assert.equal(send(doc,"bake_blueprint_exact",{expectedRevision:0,blueprint:{graph,outputs:produced}},"seed-bake").revision,1);
 const cp=send(doc,"checkpoint",{expectedRevision:1},"seed-checkpoint").result.archive;
 fs.writeFileSync(path.join(out,"baseline.kernel.json"),cp);
 if(mode==="seed")process.exit(0);
}
const baseline=send(doc,"read",{expectedRevision:1,chordTolerance:.005},"baseline-display");
assert.equal(baseline.result.views.length,N);
const copies=produced.map(x=>({source:{kind:"entity",id:x.body},destination:{kind:"entity",entity_id:"copy-"+x.body}}));
const command={type:"copy_batch",copies,transform:{kind:"move",world_displacement:point(side*2+3,0,0)}};
fs.writeFileSync(path.join(out,"native-copy-request.json"),JSON.stringify({op:"execute",expectedRevision:1,command}));
const committed=send(doc,"execute",{expectedRevision:1,command,...(compact?{copyReceiptId:"scale-copy-1"}:{})},"copy-execute");
assert.equal(committed.revision,2);
assert.equal(committed.result.reply.output.change.upserted.length,N);
const result=send(doc,"read",{expectedRevision:2,baseRevision:1,chordTolerance:.005,baseChordTolerance:.005},"copy-delta-read");
const change=result.result;
if(change.views) assert.equal(change.views.length,change.baseRevision===undefined?2*N:N);
if(compact){
 assert.equal(committed.result.copyReceipt.topology,"on_demand");
 assert.equal(committed.result.reply.output.change.topology,undefined);
 const recovered=send(doc,"read_copy_receipt",{expectedRevision:2,copyReceiptId:"scale-copy-1"},"copy-exact-recovery").result;
 assert.deepEqual(recovered.reply,committed.result.reply);
 const fullReceipt=send(doc,"read_copy_receipt",{expectedRevision:2,copyReceiptId:"scale-copy-1",includeTopology:true},"copy-lazy-lineage").result;
 assert.equal(fullReceipt.reply.output.change.topology.created.length,58*N);
 assert.deepEqual(fullReceipt.reply.output.change.upserted,committed.result.reply.output.change.upserted);
}
const full=send(doc,"read",{expectedRevision:2,chordTolerance:.005},"copy-full-control",false);
if(full.ok) assert.equal(full.result.views.length,2*N);
const checkpoint=send(doc,"checkpoint",{expectedRevision:2},"copied-checkpoint",false);
if(checkpoint.ok)fs.writeFileSync(path.join(out,"copied-"+tag+".kernel.json"),checkpoint.result.archive);
assert.equal(send(doc,"execute",{expectedRevision:2,command:{type:"undo"}},"atomic-undo").revision,3);
const undone=send(doc,"read",{expectedRevision:3,chordTolerance:.005},"undo-display");
assert.equal(undone.result.views.length,N);
assert.equal(send(doc,"execute",{expectedRevision:3,command:{type:"redo"}},"atomic-redo").revision,4);
const restored=send(doc,"read",{expectedRevision:4,baseRevision:2,chordTolerance:.005,baseChordTolerance:.005},"redo-exact-delta");
assert(restored.ok);
console.log("PASS all",N,2*N);

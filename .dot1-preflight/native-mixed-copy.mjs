import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import {pathToFileURL} from "node:url";
const [genArg,outArg,narg='4096',mode='warm']=process.argv.slice(2);
const gen=path.resolve(genArg),out=path.resolve(outArg),N=Number(narg),compact=process.env.TOMO_COMPACT_COPY==='1';
const {initSync,session_command_v2}=await import(pathToFileURL(path.join(gen,'prism.js')));
initSync({module:fs.readFileSync(path.join(gen,'prism_bg.wasm'))});
fs.mkdirSync(out,{recursive:true});
const ms=[],p=(x,y,z)=>({x,y,z}),uid=n=>'00000000-0000-4000-8000-'+n.toString(16).padStart(12,'0');
const doc='native-mixed-'+mode, A=uid(10), occurrence=uid(15), dstOccurrence=uid(16);
const frame=origin=>({origin,x_axis:p(1,0,0),y_axis:p(0,1,0),normal:p(0,0,1)});
const docEdit=(kind,edit)=>({type:'document_edit',edit:{kind,edit}});
const pass=(op,fields={},label=op)=>{
 const t=performance.now(),input=JSON.stringify({protocolVersion:2,documentId:doc,op,...fields}),a=performance.now();
 const raw=session_command_v2(input),b=performance.now(),result=JSON.parse(raw),c=performance.now();
 const data={label,wasmMs:b-a,serializeMs:a-t,parseMs:c-b,outputBytes:Buffer.byteLength(raw),revision:result.revision,ok:result.ok,error:result.error};
 console.log(JSON.stringify(data));ms.push(data);fs.writeFileSync(path.join(out,`mixed-${mode}${compact?'-compact':''}.json`),JSON.stringify(ms,null,2));
 assert(result.ok===true,JSON.stringify(data));return result;
};
const exec=(rev,command,label,extra={})=>pass('execute',{expectedRevision:rev,command,...extra},label);
const point=(i)=>p((i%64)*3,(i>>>6)*3,0);
const geom=(i,id=i===0?'member-box':i===1?'member-line':'root-'+i)=>{
 const q=point(i), width=1;const f=frame(q);
 switch(i%4){
  case 0:return {type:'box',id,placement:f,width,depth:1,height:1+i%3};
  case 1:return {type:'line',id,start:q,end:p(q.x+1,q.y+.25,1)};
  case 2:return {type:'planar_srf',id,profile:{frame:f,holes:[],outer:[[[0,0],[1,0]],[[1,0],[1,1]],[[1,1],[0,1]],[[0,1],[0,0]]].map(([start,end])=>({kind:'line',start,end}))}};
  default:return {type:'point',id,point:q};
 }
};
// Two definition members are authored source, not interactive model roots.
// The 4096 selections include a real linked occurrence and a mixed group.
const entries=Array.from({length:N+1},(_,i)=>({object_id:uid(100+i),geometry:geom(i)}));
const roots=entries.slice(2), memberIds=entries.slice(0,2).map(o=>o.object_id), definition=uid(14);
const m=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
let revision=4;
if(mode==='cold'){
 const archive=fs.readFileSync(path.join(out,'mixed-baseline.kernel.json'),'utf8');
 assert.equal(pass('stage_open',{archive},'cold-stage').revision,revision);
}else{
 pass('open');
 exec(0,docEdit('initialize',{id:A,name:'Native mixed validation',parent:null,material:null,color:[155,155,155,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}),'init-layer');
 exec(1,docEdit('create_on_layer_batch',{layer:A,objects:entries}),'authored-mixed-native-roots');
 exec(2,docEdit('block',{operation:'define_with_initial_instance',definition:{id:definition,name:'Exact box and line module',description:'',url:'',url_tag:'',units:0,metres_per_unit:1,custom_unit_name:'',members:memberIds},model_objects:memberIds,instance:{id:occurrence,name:'Native Block',owner:{kind:'model'},mode:'normal',definition,layer:A,material:null,material_source:'layer',native_transform:m,metre_transform:m}}),'block-definition-occurrence');
 exec(3,docEdit('group',{op:'group',id:uid(17),name:'Mixed native group',members:[occurrence,...roots.slice(0,4).map(o=>o.object_id)]}),'group');
 fs.writeFileSync(path.join(out,'mixed-baseline.kernel.json'),pass('checkpoint',{expectedRevision:revision},'checkpoint-base').result.archive);
 if(mode==='seed')process.exit(0);
}
const cp=roots.map((x,i)=>({source:{kind:'entity',id:x.geometry.id},destination:{kind:'entity',entity_id:'copy-'+x.geometry.id,object_id:uid(100000+i)}}));
cp.push({source:{kind:'instance',id:occurrence},destination:{kind:'instance',instance_id:dstOccurrence}});
const command={type:'copy_batch',copies:cp,transform:{kind:'move',world_displacement:p(200.15,7.23,2.5)}};
assert.equal(command.copies.length,N);
const wr=exec(revision,command,'actual-mixed-copy',compact?{copyReceiptId:'mixed-copy-scale'}:{});
assert.equal(wr.revision,revision+1);
const summary=wr.result.reply.output.change;
assert.equal(summary.upserted.length,N-1);assert.equal(summary.document_upserted.length,N);
assert.deepEqual(summary.upserted,cp.slice(0,-1).map(p=>p.destination.entity_id));
const d=pass('read',{expectedRevision:++revision,baseRevision:revision-1,chordTolerance:.005,baseChordTolerance:.005},'mixed-copy-display-delta').result;
assert.equal(d.views.length,d.baseRevision===undefined?2*(N-1):N-1);
assert.equal(d.documentGraph.groups.length,2);assert.equal(d.documentGraph.instances.length,2);
assert.equal(d.documentGraph.objects.length,2*N);assert.equal(d.documentGraph.definitionViews.length,2);
const expected=roots.map(o=>o.geometry.type).reduce((s,t)=>(s[t]=(s[t]??0)+1,s),{});
assert(d.views.every(x=>x.display.status==='ready'));
console.log('MIXED SOURCE KINDS',JSON.stringify(expected),'plus 1 Block and a mixed Group');
const after=pass('checkpoint',{expectedRevision:revision},'mixed-saved');
fs.writeFileSync(path.join(out,`mixed-copied-${mode}${compact?'-compact':''}.kernel.json`),after.result.archive);
exec(revision,{type:'undo'},'atomic-one-undo');revision++;
const restored=pass('read_display_index',{expectedRevision:revision},'undo-exact-index').result;
assert.equal(restored.roots.length,N-1);
assert.equal(restored.documentGraph.instances.length,1);assert.equal(restored.documentGraph.groups.length,1);
exec(revision,{type:'redo'},'atomic-one-redo');revision++;
const redone=pass('read_display_index',{expectedRevision:revision},'redo-exact-index').result;
assert.equal(redone.roots.length,2*(N-1));
assert.equal(redone.documentGraph.instances.length,2);assert.equal(redone.documentGraph.groups.length,2);
assert(redone.roots.map(x=>x.entityId).includes(summary.upserted[0]));
console.log('PASS MIXED',N,2*N);

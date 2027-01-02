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
const subdEntity="native-audit-cage_1", subdObject=uid(9000);
const displacedSubDEntry=roots.pop();
assert(displacedSubDEntry,"need a genuine mixed scene");
entries.pop(); // replace one conventional root with an actual native SubD
const cagePlacement={origin:p(-3.15,2.23,1.2),x_axis:p(Math.sqrt(3)/2,.5,0),y_axis:p(-.5,Math.sqrt(3)/2,0),normal:p(0,0,1)};
roots.push({object_id:subdObject,geometry:{id:subdEntity,type:"native_subd"}});
let revision=5;
if(mode==='cold'){
 const archive=fs.readFileSync(path.join(out,'mixed-baseline.kernel.json'),'utf8');
 assert.equal(pass('stage_open',{archive},'cold-stage').revision,revision);
}else{
 pass('open');
 exec(0,docEdit('initialize',{id:A,name:'Native mixed validation',parent:null,material:null,color:[155,155,155,0],plot_color:[0,0,0,0],plot_weight_mm:0,visible:true,locked:false,expanded:true}),'init-layer');
 exec(1,docEdit('create_on_layer_batch',{layer:A,objects:entries}),'authored-mixed-native-roots');
 exec(2,docEdit('block',{operation:'define_with_initial_instance',definition:{id:definition,name:'Exact box and line module',description:'',url:'',url_tag:'',units:0,metres_per_unit:1,custom_unit_name:'',members:memberIds},model_objects:memberIds,instance:{id:occurrence,name:'Native Block',owner:{kind:'model'},mode:'normal',definition,layer:A,material:null,material_source:'layer',native_transform:m,metre_transform:m}}),'block-definition-occurrence');
 exec(3,{type:"extra_subd_op",layer:A,object_ids:[subdObject],output_prefix:"native-audit-cage",
  op:{op:"box",placement:cagePlacement,width:2.2,depth:1.7,height:3.1,x_count:1,y_count:1,z_count:1,flat:false}},"native-rotated-subd");
 exec(4,docEdit('group',{op:'group',id:uid(17),name:'Mixed native group',members:[occurrence,...roots.slice(0,4).map(o=>o.object_id),subdObject]}),'group');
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
const copyCage=d.views.find(x=>x.entityId==="copy-"+subdEntity)?.display;
assert.equal(copyCage?.bodyClass,"subd");
assert.equal(copyCage.subdCage.faceCount,6);
assert(copyCage.triangleFaceIds.length>6&&copyCage.edgeSegmentIds.length>6);
if(compact){
 const lease=pass("read_copy_receipt",{expectedRevision:revision,copyReceiptId:"mixed-copy-scale",includeTopology:true},"mixed-native-lazy-lineage").result.reply;
 assert(lease.output.change.topology.created.some(ref=>ref.body==="copy-"+subdEntity),"lazy lineage must retain actual SubD topology");
}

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

if(process.env.TOMO_SUBD_BATCH_AUDIT!=="1")process.exit(0);
const selection=cp.map(row=>row.source);
const directCage=(id)=>pass('read',{expectedRevision:revision,entityId:id,chordTolerance:.02},'native-subd-entity-witness').result.views[0].display;
const nativeCage=directCage(subdEntity), reference=nativeCage.subdCage;
assert.equal(nativeCage.bodyClass,'subd');assert.equal(reference.faceCount,6);
let prior=nativeCage.placement;
for(const [name,transform] of [
 ["move",{kind:"move",world_displacement:p(7.37,-.15,.23)}],
 ["rotate",{kind:"rotate_angle",world_pivot:p(0,0,0),world_axis:p(0,0,1),radians:Math.PI/6}],
 ["scale",{kind:"scale",world_pivot:p(0,0,0),factors:p(1.2,1.2,1.2)}],
]){
 const r=exec(revision,{type:"transform_batch",targets:selection,transform},name+'-all-mixed-roots');
 assert.equal(r.revision,++revision);
 const up=r.result.reply.output.change.upserted;
 assert.equal(up.length,N-1);assert(up.includes(subdEntity));assert(!up.includes('copy-'+subdEntity));
 const cage=directCage(subdEntity);assert.equal(cage.bodyClass,'subd');assert.equal(cage.subdCage.faceCount,6);
 assert.notDeepEqual(cage.placement,prior);prior=cage.placement;
}
const outs=cp.map((row,i)=>row.destination.kind==="instance"?{kind:"instance",instance_id:uid(190001)}:
 {kind:"entity",entity_id:"array-"+row.source.id,object_id:uid(200000+i)});
const arr=exec(revision,{type:"array_batch",targets:selection,pattern:{kind:"translations",world_displacements:[p(400.5,0,1)]},outputs:outs},"array-one-mixed-station");
assert.equal(arr.revision,++revision);assert.equal(directCage("array-"+subdEntity).bodyClass,'subd');
const del=exec(revision,{type:"remove_batch",targets:selection},"remove-mixed-roots");
assert.equal(del.revision,++revision);
const remaining=pass("read_display_index",{expectedRevision:revision},"all-surviving-origins").result;
assert(!remaining.roots.some(row=>row.entityId===subdEntity));
assert(remaining.roots.some(row=>row.entityId==="copy-"+subdEntity));
assert(remaining.roots.some(row=>row.entityId==="array-"+subdEntity));
const final=pass("checkpoint",{expectedRevision:revision},"native-mixed-batch-final-checkpoint");
fs.writeFileSync(path.join(out,"mixed-with-subd-final.kernel.json"),final.result.archive);
exec(revision,{type:"undo"},"atomic-delete-undo");revision++;
assert.equal(directCage(subdEntity).bodyClass,'subd');
exec(revision,{type:"redo"},"atomic-delete-redo");revision++;
const back=pass("read_display_index",{expectedRevision:revision},"verified-delete-redo").result;
assert.deepEqual(back.roots,remaining.roots);
console.log("PASS NATIVE SUBD MIXED MATRIX",N);
const coldId=doc+"-cold-reopened";
const coldCall=(op,fields={})=>{
 const start=performance.now();
 const result=JSON.parse(session_command_v2(JSON.stringify({protocolVersion:2,documentId:coldId,op,...fields})));
 console.log(JSON.stringify({phase:"cold-"+op,ms:performance.now()-start,ok:result.ok,revision:result.revision,error:result.error}));
 assert.equal(result.ok,true);
 return result;
};
const coldRev=final.revision;
assert.equal(coldCall("stage_open",{archive:final.result.archive}).revision,coldRev);
const coldRead=coldCall("read_display_index",{expectedRevision:coldRev}).result;
assert.deepEqual(coldRead.roots,remaining.roots);
assert.deepEqual(coldRead.documentGraph,remaining.documentGraph);
coldCall("execute",{expectedRevision:coldRev,command:{type:"undo"}});
const coldCage=coldCall("read",{expectedRevision:coldRev+1,entityId:subdEntity,chordTolerance:.02}).result.views[0].display;
assert.equal(coldCage.bodyClass,"subd");
assert.equal(coldCage.subdCage.faceCount,6);
coldCall("execute",{expectedRevision:coldRev+1,command:{type:"redo"}});
assert.deepEqual(coldCall("read_display_index",{expectedRevision:coldRev+2}).result.roots,remaining.roots);
console.log("PASS NATIVE SUBD COLD AND ONE HISTORICAL UNDO/REDO",N);

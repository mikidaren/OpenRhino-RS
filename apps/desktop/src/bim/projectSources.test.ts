import {expect,it,vi} from "vitest";
import {appendIfcProjectSource,ifcSourceSha,installIfcProjectSources,projectIfcSources,type CertifiedIfcSource} from "./projectSources";
import {decodeKernelSessionProjectV2,prepareKernelSessionDownloadV2,stageColdKernelV2,stageManagedKernelV2} from "../app/kernelSessionProjectHostV2";
const original={documentId:"source",revision:3}, cold={documentId:"cold",revision:3};
const checkpoint='{"schema":"tomo.session-history/4","revision":3}';
const metadata=()=>({name:"IFC floors"});
const makeId=(n:number)=>`10000000-0000-4000-a000-${String(n).padStart(12,"0")}`;
const reply=(lease:typeof cold,result:unknown)=>JSON.stringify({protocolVersion:2,ok:true,...lease,result});
async function attachment(n:number):Promise<CertifiedIfcSource>{
  const sourceUtf8=`ISO-10303-21;\nHEADER;\n/* native transport fixture ${n} */\nEND-ISO-10303-21;`;
  const sha256=await ifcSourceSha(new TextEncoder().encode(sourceUtf8));
  return {attachment:{schema:"tomo3d.ifc-source/1",sourceUtf8,sha256,originalSha256:sha256,rootIds:[makeId(n)],importedRevision:n},lint:{status:"valid",count:0,issues:[]}};
}
function native(portLease=cold){
  return vi.fn(async(input:string)=>{
    const r=JSON.parse(input);
    if(r.op==="checkpoint")return reply(original,{op:"checkpoint",archive:checkpoint});
    if(r.op==="stage_open")return reply(portLease,{op:"stage_open"});
    if(r.op==="read")return reply(portLease,{op:"read",undoDepth:2,redoDepth:1,views:[]});
    if(r.op==="close")return reply(portLease,{op:"close"});
    if(r.op==="export_exact"){
      const source=atob(r.export.bytesBase64),n=source.includes("fixture 1")?1:2;
      expect(r).toMatchObject({documentId:portLease.documentId,expectedRevision:portLease.revision,export:{format:"prepare_import",sourceFormat:"ifc"}});
      return reply(portLease,{op:"export_exact",format:"prepare_import",command:{type:"import_exchange_document",graph:{objects:[{id:makeId(n),owner:{kind:"model"}}],instances:[]}},lint:{status:"valid",count:0,issues:[]}});
    }
    throw Error(`unexpected mutation: ${r.op}`);
  });
}
it("persists two native source bindings exactly once, cold verifies and reinstalls for the new owner without mutation",async()=>{
  const owner={}, next={}, one=await attachment(1), two=await attachment(2), send=native();
  appendIfcProjectSource(owner,one);appendIfcProjectSource(owner,two);appendIfcProjectSource(owner,one);
  expect(projectIfcSources(owner)).toHaveLength(2);
  const save=await prepareKernelSessionDownloadV2(send,original,metadata,()=>true,undefined,()=>projectIfcSources(owner));
  expect(JSON.parse(save.text).ifcSources).toEqual([one.attachment,two.attachment]);
  const candidate=await stageColdKernelV2(save.text,send,{documentId:cold.documentId,chordTolerance:.001,current:()=>true});
  expect(candidate.projection).toMatchObject({undoDepth:2,redoDepth:1,revision:3});
  expect(candidate.ifcSources).toEqual([one,two]);
  installIfcProjectSources(next,candidate.ifcSources!);
  expect(projectIfcSources(next)).toEqual([one,two]);
  expect(projectIfcSources({})).toHaveLength(0);
  expect(send.mock.calls.map(([raw])=>JSON.parse(raw).op)).toEqual(["checkpoint","stage_open","read","export_exact","export_exact"]);
  const resave=await prepareKernelSessionDownloadV2(send,original,metadata,()=>true,undefined,()=>projectIfcSources(next));
  expect(JSON.parse(resave.text).ifcSources).toEqual(JSON.parse(save.text).ifcSources);
});
it("normal projects have no attachment field; corrupt hash/mapping cannot adopt a staged document",async()=>{
  const entry=await attachment(1),send=native();
  const ordinary=await prepareKernelSessionDownloadV2(send,original,metadata,()=>true);
  expect(JSON.parse(ordinary.text)).not.toHaveProperty("ifcSources");
  const project=JSON.parse(ordinary.text);
  project.ifcSources=[{...entry.attachment,sourceUtf8:entry.attachment.sourceUtf8+"altered"}];
  await expect(stageColdKernelV2(JSON.stringify(project),send,{documentId:cold.documentId,chordTolerance:.001,current:()=>true})).rejects.toThrow(/source changed/i);
  expect(JSON.parse(send.mock.calls[send.mock.calls.length-1]![0]).op).toBe("close");
  project.ifcSources=[{...entry.attachment,rootIds:[makeId(2)]}];
  await expect(stageColdKernelV2(JSON.stringify(project),send,{documentId:cold.documentId,chordTolerance:.001,current:()=>true})).rejects.toThrow(/native mapping/i);
  project.ifcSources=[entry.attachment,entry.attachment];
  expect(decodeKernelSessionProjectV2(JSON.stringify(project))).toMatchObject({kind:"error"});
});
it("managed cold stage validates separate attachments without enlarging ordinary metadata",async()=>{
  const entry=await attachment(1),send=native();
  const ordinary=JSON.parse((await prepareKernelSessionDownloadV2(send,original,metadata,()=>true)).text);
  const ready=await stageManagedKernelV2("library-uuid",send,{documentId:cold.documentId,chordTolerance:.001,current:()=>true},async()=>({revision:3,
    metadataJson:JSON.stringify(ordinary.projectMetadata),ifcSourcesJson:JSON.stringify([entry.attachment])}));
  expect(ready.ifcSources).toEqual([entry]);
  expect(ready.projectMetadata).not.toHaveProperty("ifcSources");
});

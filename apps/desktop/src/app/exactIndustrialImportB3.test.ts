import {expect,it,vi} from "vitest";
import {projectIfcSources} from "../bim/projectSources";
import {importIndustrialFileB3} from "./exactIndustrialImportB3";
function fixture(){
  let lease={documentId:"d",revision:4};
  const command={type:"import_exchange_document",graph:{objects:[{id:"00000000-0000-4000-8000-000000000001",owner:{kind:"model"}}],instances:[]},entities:[{kind:"body"}]};
  const send=vi.fn(async(input:string)=>({kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,...lease,result:{op:"export_exact",format:"prepare_import",command}})}));
  let published=false;const execute=vi.fn(async()=>{published=true;return {kind:"published",revision:5};});const owner={client:{send},controller:{execute}};
  const operation={active:()=>owner,current:()=>lease,ensure:async()=>owner,readProjection:()=>({revision:published?5:4,documentGraph:{status:"ready",...(published?command.graph:{objects:[],instances:[]})}})} as never;
  return {send,execute,operation,owner,command,report:vi.fn(),revise:()=>{lease={...lease,revision:5};}};
}
it.each(["3dm","step","ifc","skp"] as const)("imports native %s once through a read-only preparer and one atomic execute",async format=>{
  const f=fixture(),bytes=format==="ifc"?new TextEncoder().encode("IFC source"):new Uint8Array([0,255,42,19]);
  await importIndustrialFileB3(f.operation,format,new File([bytes],"building."+format),()=>true,()=>true,f.report);
  expect(JSON.parse(f.send.mock.calls[0]![0])).toEqual({protocolVersion:2,op:"export_exact",documentId:"d",expectedRevision:4,export:{format:"prepare_import",sourceFormat:format,bytesBase64:format==="ifc"?"SUZDIHNvdXJjZQ==":"AP8qEw=="}});
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},f.command);
  expect(f.report).toHaveBeenCalledWith("result",expect.stringContaining("native document published"));
  expect(projectIfcSources(f.owner)).toHaveLength(format==="ifc"?1:0);
});
it("discards preparation if native revision changes before response",async()=>{
  const f=fixture();f.send.mockImplementationOnce(async()=>{f.revise();return {kind:"reply",output:""};});
  await importIndustrialFileB3(f.operation,"ifc",new File([new Uint8Array([1,2,3])],"house.ifc"),()=>true,()=>true,f.report);
  expect(f.execute).not.toHaveBeenCalled();
});

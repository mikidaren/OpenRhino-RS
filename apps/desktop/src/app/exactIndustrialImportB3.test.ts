import {expect,it,vi} from "vitest";
import {importIndustrialFileB3} from "./exactIndustrialImportB3";
function fixture(){
  let lease={documentId:"d",revision:4};
  const command={type:"import_exchange_document",graph:{},entities:[{kind:"body"}]};
  const send=vi.fn(async(input:string)=>({kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,...lease,result:{op:"export_exact",format:"prepare_import",command}})}));
  const execute=vi.fn(async()=>({kind:"published"}));const owner={client:{send},controller:{execute}};
  const operation={active:()=>owner,current:()=>lease,ensure:async()=>owner} as never;
  return {send,execute,operation,command,report:vi.fn(),revise:()=>{lease={...lease,revision:5};}};
}
it.each(["3dm","step","ifc","skp"] as const)("imports native %s once through a read-only preparer and one atomic execute",async format=>{
  const f=fixture(),bytes=new Uint8Array([0,255,42,19]);
  await importIndustrialFileB3(f.operation,format,new File([bytes],"building."+format),()=>true,()=>true,f.report);
  expect(JSON.parse(f.send.mock.calls[0]![0])).toEqual({protocolVersion:2,op:"export_exact",documentId:"d",expectedRevision:4,export:{format:"prepare_import",sourceFormat:format,bytesBase64:"AP8qEw=="}});
  expect(f.execute).toHaveBeenCalledTimes(1);
  expect(f.execute).toHaveBeenCalledWith({documentId:"d",revision:4},f.command);
  expect(f.report).toHaveBeenCalledWith("result",expect.stringContaining("native document published"));
});
it("discards preparation if native revision changes before response",async()=>{
  const f=fixture();f.send.mockImplementationOnce(async()=>{f.revise();return {kind:"reply",output:""};});
  await importIndustrialFileB3(f.operation,"ifc",new File([new Uint8Array([1,2,3])],"house.ifc"),()=>true,()=>true,f.report);
  expect(f.execute).not.toHaveBeenCalled();
});

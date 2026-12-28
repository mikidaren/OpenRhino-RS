import {describe,expect,it,vi} from "vitest";
import {exportExactExchangeV2,deliverExactExchangeFile,type ExactExportOptionsV2} from "./exactExchangeV2";
import type {KernelSessionV2TransportReceipt} from "../api/kernelSessionV2";

const {readFileSync}=await vi.importActual<{readFileSync(path:URL):Uint8Array}>("node:fs");
const admitted=new Uint8Array(readFileSync(new URL("../../proofs/fixtures/exact-export-admitted-mm.3dm",import.meta.url)));
const fixture=(format:ExactExportOptionsV2["format"])=>format==="3dm"?admitted:
  new TextEncoder().encode(format==="step"||format==="ifc"?"ISO-10303-21;\nHEADER;\nENDSEC;\nEND-ISO-10303-21;":format==="skp"?"SketchUp Model fixture":format==="svg"?'<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0L2 2"/></svg>':
    "0\nSECTION\n2\nHEADER\n0\nENDSEC\n0\nEOF\n");
const options: readonly ExactExportOptionsV2[]=[{format:"3dm",version:8},{format:"svg",view:"top"},{format:"dxf",view:"front",sourceBody:"solid-a"},{format:"dxf",geometry:"model",ids:["point-a","line-b"]},{format:"step",schema:"ap242",ids:["a","b"],unit:"mm"},{format:"ifc",unit:"ft"},{format:"skp",unit:"m"}];
function packet(format:ExactExportOptionsV2["format"],bytes=fixture(format)){
  return {protocolVersion:2,op:"export_exact",documentId:"original",revision:4,ok:true,
    result:{op:"export_exact",format,byteLength:bytes.byteLength,bytesBase64:btoa(Array.from(bytes,n=>String.fromCharCode(n)).join(""))}};
}
function setup(reply:unknown){
  let id="original",rev=4,ready=true;
  const send=vi.fn(async(_input:string):Promise<KernelSessionV2TransportReceipt>=>({kind:"reply",output:JSON.stringify(reply)}));
  const owner={documentId:id,controller:{canSave:()=>ready},client:{send}};
  const scope={active:()=>owner,current:()=>({documentId:id,revision:rev})},save=vi.fn();
  return {send,scope,save,update:(revision:number,documentId=id)=>{rev=revision;id=documentId;},busy:()=>{ready=false;}};
}
describe("exact export download boundary",()=>{
  it.each(options)("delivers the matching $format kernel bytes from the pinned document",async(opt)=>{
    const bytes=fixture(opt.format),{send,scope,save}=setup(packet(opt.format,bytes));
    const result=await exportExactExchangeV2(scope,opt,"temporary/project",save);
    expect(result).toEqual({ok:true,filename:"project."+opt.format,delivery:"downloadRequested"});
    expect(JSON.parse(send.mock.calls[0][0])).toEqual({protocolVersion:2,op:"export_exact",documentId:"original",expectedRevision:4,export:opt});
    expect(save).toHaveBeenCalledTimes(1);
    expect(save.mock.calls[0][1]).toEqual(bytes);
    expect(save.mock.calls[0][2]).toBe({"3dm":"application/octet-stream",svg:"image/svg+xml",dxf:"application/dxf",step:"application/step",ifc:"application/x-step",skp:"application/octet-stream"}[opt.format]);
  });
  it("delivers only the matching native PDF file signature and uses application/pdf",async()=>{
    const bytes=new TextEncoder().encode("%PDF-1.5\n1 0 obj\n<< >>\nendobj\n%%EOF\n");
    const result={op:"export_exact",format:"pdf",byteLength:bytes.length,bytesBase64:btoa(String.fromCharCode(...bytes))};
    const save=vi.fn();
    expect(await deliverExactExchangeFile(result,{format:"pdf"},"native-drawing",()=>true,save)).toEqual({ok:true,filename:"native-drawing.pdf",delivery:"downloadRequested"});
    expect(save).toHaveBeenCalledWith("native-drawing.pdf",bytes,"application/pdf");
    expect(await deliverExactExchangeFile({...packet("svg").result,format:"pdf"},{format:"pdf"},"native-drawing",()=>true,save)).toMatchObject({ok:false,code:"invalidExportReply"});
    expect(save).toHaveBeenCalledTimes(1);
  });
  it("requires the explicit native geometry-only projection receipt before delivery",async()=>{
    const opt={format:"step",schema:"ap242",assembly:"geometry",unit:"mm"} as const;
    const p=packet("step");
    const projection={linksPreserved:false,rootInstances:2,linkedDefinitions:1,occurrenceLeaves:4,
      exportedOccurrenceLeaves:4,exportedLooseObjects:24};
    const a=setup(p);
    expect(await exportExactExchangeV2(a.scope,opt,"building",a.save)).toMatchObject({ok:false,code:"invalidExportReply"});
    expect(a.save).not.toHaveBeenCalled();
    const b=setup({...p,result:{...p.result,assemblyProjection:projection}});
    expect(await exportExactExchangeV2(b.scope,opt,"building",b.save)).toMatchObject({
      ok:true,filename:"building.step",assemblyProjection:projection});
    expect(b.save).toHaveBeenCalledTimes(1);
  });
  it("does not even dispatch when a live edit or preview is pending",async()=>{
    const {scope,send,save,busy}=setup(packet("dxf"));busy();
    expect(await exportExactExchangeV2(scope,options[2],"a",save)).toMatchObject({ok:false,code:"documentNotReady"});
    expect(send).not.toHaveBeenCalled();expect(save).not.toHaveBeenCalled();
  });
  it.each([[5,"original"],[4,"replacement"]] as const)("discards late bytes on document/revision drift",async(rev,id)=>{
    const {scope,save,update}=setup(packet("svg"));
    const pending=exportExactExchangeV2(scope,options[1],"a",save);update(rev,id);
    expect(await pending).toMatchObject({ok:false,code:"staleRevision"});expect(save).not.toHaveBeenCalled();
  });
  it("surfaces the Rust refusal without starting a fallback download",async()=>{
    const {scope,save}=setup({protocolVersion:2,documentId:"original",revision:4,ok:false,
      error:{code:"exportRejected",message:"no native-compatible document graph"}});
    expect(await exportExactExchangeV2(scope,options[0],"a",save)).toEqual({ok:false,code:"exportRejected",message:"no native-compatible document graph"});
    expect(save).not.toHaveBeenCalled();
  });
  it.each(["wrongFormat","invalidLength","malformedBase64","wrongMimeMagic","mismatchedVersion","staleReply"])("rejects %s",async(mode)=>{
    const p=packet("3dm");
    if(mode==="wrongFormat")p.result.format="svg";
    if(mode==="invalidLength")p.result.byteLength=33*1024*1024;
    if(mode==="malformedBase64")p.result.bytesBase64=p.result.bytesBase64.replace(/^./,"!");
    if(mode==="wrongMimeMagic")Object.assign(p.result,packet("svg").result,{format:"3dm"});
    if(mode==="staleReply")p.revision=5;
    const {scope,save}=setup(p);
    expect(await exportExactExchangeV2(scope,mode==="mismatchedVersion"?{format:"3dm",version:7}:options[0],"a",save)).toMatchObject({ok:false,code:"invalidExportReply"});expect(save).not.toHaveBeenCalled();
  });
});

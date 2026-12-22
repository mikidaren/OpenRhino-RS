import {describe,it,expect,vi} from "vitest";
import {createKernelSessionV2Client} from "./kernelSessionV2";
const doc="da92d9a9-26ca-4087-af32-e61af88090cb",slot="d8175f3c-864f-4580-ad40-0af78eeff93c";
const req=(op:string,revision?:number)=>JSON.stringify({protocolVersion:2,op,documentId:doc,expectedRevision:revision});
describe("native library receipt joins only its own V2 transport",()=>{
  it("does not use native IPC for web, a path, or save against a missing document",async()=>{
    const invokeLibrary=vi.fn(),web=createKernelSessionV2Client({native:false,invokeLibrary});
    await expect(web.stageManaged(slot,doc)).rejects.toThrow();
    const native=createKernelSessionV2Client({native:true,invokeLibrary});
    await expect(native.stageManaged("/tmp/example",doc)).rejects.toThrow();
    await expect(native.saveManaged(doc,0,"{}")).rejects.toThrow();
    expect(invokeLibrary).not.toHaveBeenCalled();
  });
  it("reads at the exact revision of the stage and rejects other documents or reply IDs",async()=>{
    const invokeLibrary=vi.fn(async()=>({projectId:slot,documentId:doc,revision:7,metadataJson:"{}"}));
    const invokeNative=vi.fn(async(_cmd:string,{request}:{request:string})=>{const q=JSON.parse(request);
      return JSON.stringify({protocolVersion:2,ok:true,documentId:doc,revision:7,result:{op:q.op}});});
    const client=createKernelSessionV2Client({native:true,invokeLibrary,invokeNative});
    expect((await client.send(req("read",7))).kind).toBe("transportError");
    expect(await client.stageManaged(slot,doc)).toMatchObject({revision:7,metadataJson:"{}"});
    expect(await client.send(req("read",6))).toMatchObject({code:"staleRevision"});
    expect((await client.send(req("read",7))).kind).toBe("reply");
    await expect(client.stageManaged(slot,doc)).rejects.toThrow();
    expect((await client.send(req("close",7))).kind).toBe("reply");
    expect((await client.send(req("read",7))).kind).toBe("transportError");
    const other=createKernelSessionV2Client({native:true,invokeNative,invokeLibrary:vi.fn(async()=>({documentId:slot,projectId:slot,revision:7,metadataJson:"{}"}))});
    await expect(other.stageManaged(slot,doc)).rejects.toThrow();
    expect((await other.send(req("read",7))).kind).toBe("transportError");
  });
});

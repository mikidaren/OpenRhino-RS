import {describe,expect,it,vi} from "vitest";
import {createKernelSessionV2Client} from "./kernelSessionV2";

function deferred<T>(){
  let resolve!:(x:T)=>void;
  const promise=new Promise<T>(done=>resolve=done);return {promise,resolve};
}
const request=(op:string,n=0,id="model")=>JSON.stringify({protocolVersion:2,op,documentId:id,
  ...(op==="open"?{}:{expectedRevision:n}),...(op==="inspect_mass_properties"?{entityId:"box"}:op==="export_exact"?{format:"svg"}:{})});
const reply=(op:string,n=0,id="model")=>JSON.stringify({protocolVersion:2,ok:true,documentId:id,revision:n,
  result:{op,...(op==="execute"?{reply:{base_revision:n-1,revision:n}}:{})}});
function host(){
  const invoke=vi.fn(async(_cmd:string,{request:input}:{request:string})=>{
    const {op,documentId,expectedRevision}=JSON.parse(input);return reply(op,expectedRevision??0,documentId);
  });
  return {invoke,client:createKernelSessionV2Client({native:true,invokeNative:invoke})};
}
describe("passive inspector transport does not take over authoring",()=>{
  it("allows an immediate edit; a late read reply cannot undo the acknowledged revision",async()=>{
    const {client,invoke}=host();await client.send(request("open"));
    const wait=deferred<string>();invoke.mockImplementationOnce(()=>wait.promise);
    const mass=client.send(request("inspect_mass_properties"));
    invoke.mockResolvedValueOnce(reply("execute",1));
    expect((await client.send(request("execute"))).kind).toBe("reply");
    wait.resolve(reply("inspect_mass_properties"));await mass;
    expect((await client.send(request("read",1))).kind).toBe("reply");
    expect(await client.send(request("read",0))).toMatchObject({code:"staleRevision"});
  });
  it("does not unlock an edit or quarantine it if an outstanding passive query fails",async()=>{
    const {client,invoke}=host();await client.send(request("open"));
    const readWait=deferred<string>(),editWait=deferred<string>();
    invoke.mockImplementationOnce(()=>readWait.promise).mockImplementationOnce(()=>editWait.promise);
    const read=client.send(request("inspect_mass_properties")),edit=client.send(request("execute"));
    readWait.resolve("broken");expect(await read).toMatchObject({code:"staleRevision",uncertain:false});
    expect(await client.send(request("read"))).toMatchObject({code:"busy"});
    editWait.resolve(reply("execute",1));expect((await edit).kind).toBe("reply");
    expect((await client.send(request("read",1))).kind).toBe("reply");
  });
  it("a passive read does not resurrect a closed document or contaminate the next one",async()=>{
    const {client,invoke}=host();await client.send(request("open"));const wait=deferred<string>();
    invoke.mockImplementationOnce(()=>wait.promise);const mass=client.send(request("inspect_mass_properties"));
    expect((await client.send(request("close"))).kind).toBe("reply");
    expect((await client.send(request("open",0,"new"))).kind).toBe("reply");
    wait.resolve(reply("inspect_mass_properties"));await mass;
    expect(await client.send(request("read",0,"model"))).toMatchObject({code:"documentQuarantined"});
    expect((await client.send(request("read",0,"new"))).kind).toBe("reply");
  });
});

describe("performing or abandoning an immutable exact export",()=>{
  const exported=(revision:number,id="model")=>JSON.stringify({protocolVersion:2,ok:true,documentId:id,revision,
    result:{op:"export_exact",format:"svg",byteLength:6,bytesBase64:"PHN2Zy8+"}});
  it("returns exact bytes at the selected revision",async()=>{
    const {client,invoke}=host();await client.send(request("open"));
    const wait=deferred<string>();invoke.mockImplementationOnce(()=>wait.promise);
    const exportFile=client.send(request("export_exact"));
    const output=exported(0)+"  ";
    wait.resolve(output);expect(await exportFile).toEqual({kind:"reply",output});
    invoke.mockResolvedValueOnce(reply("execute",1));
    expect((await client.send(request("execute"))).kind).toBe("reply");
  });
  it.each(["broken JSON",exported(1),exported(0,"another")])("ignores an invalid receipt without quarantining an authoring edit (%s)",async output=>{
    const {client,invoke}=host();await client.send(request("open"));
    invoke.mockResolvedValueOnce(output);expect(await client.send(request("export_exact"))).toMatchObject({
      code:"invalidReply",uncertain:false});
    invoke.mockResolvedValueOnce(reply("execute",1));
    expect((await client.send(request("execute"))).kind).toBe("reply");
    expect((await client.send(request("read",1))).kind).toBe("reply");
  });
  it("times out without quarantining authoring and cannot accept a late old-revision file",async()=>{
    vi.useFakeTimers();
    try{
      const {client,invoke}=host();await client.send(request("open"));
      const wait=deferred<string>();invoke.mockImplementationOnce(()=>wait.promise);
      const exportFile=client.send(request("export_exact"));
      await vi.advanceTimersByTimeAsync(30_000);
      expect(await exportFile).toMatchObject({code:"timedOut",uncertain:false});
      invoke.mockResolvedValueOnce(reply("execute",1));
      expect((await client.send(request("execute"))).kind).toBe("reply");
      wait.resolve(exported(0));await wait.promise;
      expect((await client.send(request("read",1))).kind).toBe("reply");
      expect(await client.send(request("export_exact",0))).toMatchObject({code:"staleRevision"});
    }finally{vi.useRealTimers();}
  });
  it("dispatches the old close on New and rejects the old export's otherwise valid reply",async()=>{
    const {client,invoke}=host();await client.send(request("open"));
    const wait=deferred<string>();invoke.mockImplementationOnce(()=>wait.promise);
    const exportFile=client.send(request("export_exact"));

    // The App's New retires the old document with this close, before any
    // export result. A transport-only busy failure leaked the Rust registry.
    expect((await client.send(request("close"))).kind).toBe("reply");
    expect(invoke).toHaveBeenCalledWith("kernel_session_command_v2",{request:request("close")});
    expect((await client.send(request("open",0,"new"))).kind).toBe("reply");

    wait.resolve(exported(0));expect(await exportFile).toMatchObject({code:"staleRevision",uncertain:false});
    expect((await client.send(request("read",0,"new"))).kind).toBe("reply");
  });
  it.each(["in flight","acknowledged"])("drops an otherwise valid export if a subsequent edit is %s",async when=>{
    const {client,invoke}=host();await client.send(request("open"));
    const file=deferred<string>(),edit=deferred<string>();
    invoke.mockImplementationOnce(()=>file.promise).mockImplementationOnce(()=>edit.promise);
    const exportedFile=client.send(request("export_exact")),edited=client.send(request("execute"));
    if(when==="acknowledged"){edit.resolve(reply("execute",1));await edited;}
    file.resolve(exported(0));expect(await exportedFile).toMatchObject({code:"staleRevision",uncertain:false});
    if(when==="in flight")edit.resolve(reply("execute",1));
    expect((await edited).kind).toBe("reply");
    expect((await client.send(request("read",1))).kind).toBe("reply");
  });
  it("suppresses a cancelled export's late response without quarantining the model",async()=>{
    const {client,invoke}=host();await client.send(request("open"));
    const wait=deferred<string>(),abort=new AbortController();invoke.mockImplementationOnce(()=>wait.promise);
    const exportFile=client.send(request("export_exact"),abort.signal);
    abort.abort();expect(await exportFile).toMatchObject({code:"cancelled",uncertain:false});
    expect((await client.send(request("close"))).kind).toBe("reply");
    wait.resolve(exported(0));await wait.promise;
    expect(await client.send(request("read"))).toMatchObject({code:"documentQuarantined"});
    expect((await client.send(request("open",0,"new"))).kind).toBe("reply");
  });
});

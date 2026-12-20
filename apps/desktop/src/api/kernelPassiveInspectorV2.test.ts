import {describe,expect,it,vi} from "vitest";
import {createKernelSessionV2Client} from "./kernelSessionV2";

function deferred<T>(){
  let resolve!:(x:T)=>void;
  const promise=new Promise<T>(done=>resolve=done);return {promise,resolve};
}
const request=(op:string,n=0,id="model")=>JSON.stringify({protocolVersion:2,op,documentId:id,
  ...(op==="open"?{}:{expectedRevision:n}),...(op==="inspect_mass_properties"?{entityId:"box"}:{})});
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
    readWait.resolve("broken");expect(await read).toMatchObject({code:"invalidReply",uncertain:false});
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

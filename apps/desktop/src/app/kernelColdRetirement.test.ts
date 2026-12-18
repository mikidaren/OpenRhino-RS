import {expect,it,vi} from "vitest";
import type {KernelSessionCheckpoint,KernelSessionReply} from "../api/kernelSession";
import sample from "../core/kernelSessionProjectWitness.json";
import {retireColdKernel,stageColdKernel} from "./kernelSessionProjectHost";

const ipc=vi.hoisted(()=>({dispatch:(input:string):string=>{throw Error("Unexpected Rust request: "+input);}}));
vi.mock("@tauri-apps/api/core",()=>({invoke:(name:string,args:{request:string})=>{
  if(name!=="kernel_session_command")throw Error("Unexpected IPC command");
  return Promise.resolve(ipc.dispatch(args.request));
}}));

type Wire={op:string;documentId:string;expectedRevision?:number;checkpoint?:KernelSessionCheckpoint};
const saved=sample as unknown as KernelSessionCheckpoint;

// Default unit mode uses the three receipts needed for a portable test. The
// identical assertions can also drive generated v1 Rust WASM over the IPC seam.
function fixtureWire():((input:string)=>string) {
  let state:KernelSessionCheckpoint|undefined,lastClosed=-1;
  return input=>{
    const q=JSON.parse(input) as Wire;
    const reply=(revision:number,bodies:unknown[],checkpoint?:KernelSessionCheckpoint)=>JSON.stringify(
      {protocolVersion:1,documentId:saved.documentId,ok:true,revision,bodies,...(checkpoint?{checkpoint}:{})});
    if(q.documentId!==saved.documentId)throw Error("Wrong fixture owner");
    if(q.op==="open"&&!state&&q.checkpoint)
      state={...q.checkpoint,revision:Math.max(q.checkpoint.revision,lastClosed+1)};
    else if(q.op==="close"&&state&&q.expectedRevision===state.revision){
      lastClosed=state.revision;state=undefined;
      return reply(lastClosed,[]);
    }else if(q.op!=="checkpoint"||!state)throw Error("Unexpected fixture operation: "+q.op);
    const bodies=state.bodies.map(body=>({body,display:{positions:[],normals:[],indices:[],edges:[],
      triangleFaceIds:[],edgeSegmentIds:[],volume:0}}));
    return reply(state.revision,bodies,q.op==="checkpoint"?state:undefined);
  };
}

async function dispatch() {
  const env=(globalThis as {process?:{env:Record<string,string|undefined>}}).process?.env;
  const wasm=env?.TOMO_COLD_RETRY_WASM;
  const glue=env?.TOMO_COLD_RETRY_GLUE;
  if(!wasm&&!glue)return fixtureWire();
  if(!wasm||!glue)throw Error("Missing exact Rust WASM/glue pair.");
  // Only the opt-in proof uses Node's fs. The desktop TypeScript target does
  // not require Node typings or a different library target for this test.
  const fsSpecifier:string="node:fs";
  const {readFileSync}=await import(/* @vite-ignore */fsSpecifier) as {
    readFileSync(path:string):Uint8Array;
    readFileSync(path:string,encoding:"base64"):string;
  };
  const specifier="data:text/javascript;base64,"+readFileSync(glue,"base64");
  const mod=await import(/* @vite-ignore */specifier) as {
    initSync(input:{module:Uint8Array}):void;session_command(input:string):string;
  };
  mod.initSync({module:readFileSync(wasm)});
  return mod.session_command;
}

it("reopens an expired cold stage in the same runtime without rebasing the saved checkpoint",async()=>{
  const send=await dispatch(),requests:Wire[]=[],receipts:KernelSessionReply[]=[];
  let rejectHistory=false;
  const savedBytes=JSON.stringify(saved);
  ipc.dispatch=input=>{
    const q=JSON.parse(input) as Wire;
    const raw=send(input),reply=JSON.parse(raw) as KernelSessionReply;
    requests.push(q);receipts.push(reply);
    if(rejectHistory&&q.op==="checkpoint"&&reply.ok&&reply.checkpoint)
      return JSON.stringify({...reply,checkpoint:{...reply.checkpoint,redo:[]}});
    return raw;
  };
  vi.stubGlobal("window",{__TAURI_INTERNALS__:{}});
  try {
    const expired=await stageColdKernel(saved);
    expect(expired.reply.revision).toBe(saved.revision);
    retireColdKernel(expired);
    await expired.carrier.retire(); // drain the exact stale stage's Close

    const reopened=await stageColdKernel(saved);
    expect(reopened.reply.documentId).toBe(saved.documentId);
    expect(reopened.reply.revision).toBe(saved.revision+1);
    expect(reopened.reply.bodies.map(body=>body.body)).toEqual(saved.bodies);
    const confirmed=receipts[receipts.length-1];
    expect(confirmed?.ok&&confirmed.checkpoint).toEqual({...saved,revision:saved.revision+1});
    expect(requests.slice(0,4).map(q=>q.op+":"+(q.expectedRevision??""))).toEqual([
      "open:","close:"+saved.revision,"open:","checkpoint:",
    ]);
    expect(JSON.stringify(saved)).toBe(savedBytes);
    await reopened.carrier.retire();

    // Equal live body/display and valid IDs are not enough: a mismatched
    // dormant history frame must prevent adoption and close the staged owner.
    rejectHistory=true;
    await expect(stageColdKernel(saved)).rejects.toThrow(/checkpoint/);
    await vi.waitFor(()=>expect(requests[requests.length-1]).toMatchObject({
      op:"close",documentId:saved.documentId,expectedRevision:saved.revision+2,
    }));
    expect(JSON.stringify(saved)).toBe(savedBytes);
  } finally {vi.unstubAllGlobals();}
});

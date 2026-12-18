import {expect,it} from "vitest";
import {DocumentStore} from "../app/documentStore";
import {createExactAppSessionV2,executeExactAppCommandV2} from "../app/exactAppSessionV2";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
function rig(onDistance?:()=>Promise<void>){
  const store=new DocumentStore<null>("mm"),calls:{op:string;expectedRevision?:number;command?:unknown}[]=[];
  let revision=0,submissions=0;
  const operation=createExactAppSessionV2(store,false,()=>({async send(input){
    const q=JSON.parse(input);calls.push(q);
    const base=revision;
    let kind:unknown;
    if(q.command?.type==="box") {revision++;kind={kind:"edited"};}
    if(q.command?.type==="distance") {submissions++;await onDistance?.();kind={kind:"distance",metres:5};}
    const views=revision?[{entityId:"test-box",display:{kind:"body",status:"ready",placement,
      positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
      edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face-a"],edgeSegmentIds:["edge-a"]}}]:[];
    const result=q.op==="read"?{op:q.op,undoDepth:revision,redoDepth:0,views}:q.op==="execute"
      ?{op:q.op,reply:{base_revision:base,revision,output:kind}}:{op:q.op};
    return {kind:"reply",output:JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision,result})};
  },dispose(){}}),()=>"measure-doc");
  const notes:[string,string][]=[];
  const dispatch=(raw:string,authorized?:()=>boolean)=>executeExactAppCommandV2(operation,()=>true,"Distance",raw,"mm",
    undefined,undefined,"Distance fixture",(level,text)=>notes.push([level,text]),authorized);
  const boot=async()=>{
    const owner=await operation.ensure(()=>true);
    expect(owner).toBeDefined();
    expect((await owner!.controller.execute(operation.current()!,{type:"box"})).kind).toBe("published");
  };
  return {store,operation,calls,notes,dispatch,boot,submissions:()=>submissions};
}
const named="To=3m,4000mm,0 From=0,0,0";

it("routes direct world Distance to Rust once with no selection, write, read refresh, or history change",async()=>{
  const h=rig();await h.boot();
  const before=h.calls.length, view=h.store.getKernelReadProjectionV2();
  expect(await h.dispatch(named)).toBe(true);
  expect(h.notes).toEqual([["result","Exact Distance: 5000 mm."]]);
  expect(h.calls.slice(before)).toEqual([{protocolVersion:2,documentId:"measure-doc",op:"execute",expectedRevision:1,
    command:{type:"distance",start:{x:0,y:0,z:0},end:{x:3,y:4,z:0}}}]);
  expect(h.operation.current()?.revision).toBe(1);
  expect(h.store.getKernelReadProjectionV2()).toBe(view);
  expect(view).toMatchObject({undoDepth:1,redoDepth:0});
  expect(h.store.getSnapshot().sceneMeshes).toHaveLength(0);
});

it("keeps legacy flow for ordinary docs but does not make unsupported picks in an exact document",async()=>{
  const h=rig();
  expect(await h.dispatch(named)).toBe(false);
  expect(await h.dispatch("")).toBe(false);
  expect(h.calls).toEqual([]);
  await h.boot();const before=h.calls.length;
  expect(await h.dispatch("")).toBe(true);
  expect(await h.dispatch("From=1,0,0 To=3,4")).toBe(true);
  expect(await h.dispatch("From=1,0,0 To=3,4,0 CS=CPlane")).toBe(true);
  expect(h.calls).toHaveLength(before);
  expect(h.notes).toHaveLength(3);
  for(const [level,text] of h.notes){
    expect(level).toBe("error");
    expect(text).toContain("From=x,y,z To=x,y,z");
    expect(text).toContain("world");
  }
});

it("drops a delayed distance when caller authorization changes without publishing an edit",async()=>{
  let release!:()=>void,entered!:()=>void;
  const pending=new Promise<void>(resolve=>{release=resolve;});
  const launched=new Promise<void>(resolve=>{entered=resolve;});
  const h=rig(()=>{entered();return pending;});await h.boot();
  let allowed=true;
  const dispatch=h.dispatch(named,()=>allowed);
  try {
    expect(await Promise.race([launched.then(()=>"entered"), dispatch.then(()=>"returned")])).toBe("entered");
    allowed=false;
  }finally {release();}
  expect(await dispatch).toBe(true);
  expect(h.notes).toEqual([["info","Distance: document changed; measure again."]]);
  expect(h.submissions()).toBe(1);
  expect(h.operation.current()?.revision).toBe(1);
  expect(h.store.getKernelReadProjectionV2()).toMatchObject({undoDepth:1,redoDepth:0});
});

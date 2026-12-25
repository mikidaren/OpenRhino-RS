import {expect,it,vi} from "vitest";
import {captureExactPlanAuthorityV2} from "./exactPlanAuthorityV2";

// Synthetic authority-contract cases only. No modeled geometry, transport,
// ordinary UI receipt, or production binding is represented by these fixtures.
const make=(cold=false)=>{
  const session={},epoch={},lease={documentId:"model",revision:4};
  function newOwner(rev=4){
    let phase="ready",revision=rev,writable=true;
    return {session,documentId:lease.documentId,controller:{state:()=>({phase,revision}),canSave:()=>writable},
      binding:{current:()=>({documentId:"model",revision})},state:(p:string,r:number,w=true)=>{phase=p;revision=r;writable=w;}};
  }
  const owner=newOwner();
  type State={session:object;planeVersion:number;selectionVersion:number;blankEpoch?:object;
    owner?:typeof owner;projection?:typeof lease;lease?:typeof lease};
  let s:State={session,planeVersion:2,selectionVersion:3,...(cold?{blankEpoch:epoch}:{owner,projection:{...lease},lease})};
  return {ticket:()=>captureExactPlanAuthorityV2(()=>s),s:()=>s,set:(delta:Partial<State>)=>{s={...s,...delta};},newOwner,owner};
};
it("pins the accepted owner and Rust CAS through one confirmation",async()=>{
  const f=make(),t=f.ticket()!,submit=vi.fn(async()=>true);
  expect(await t.run(submit)).toBe(true);expect(await t.run(submit)).toBeUndefined();
  expect(submit).toHaveBeenCalledWith(f.owner,{documentId:"model",revision:4},expect.any(Function));
  expect(submit).toHaveBeenCalledTimes(1);
});
it.each(["native edit","same revision different owner","project switch","selection away/back","plane away/back",
  "projection replaced","lease missing","controller unreadable","lease disagrees with Rust"] as const)(
  "rejects %s before a write is dispatched",async fault=>{
    const f=make(),t=f.ticket()!,submit=vi.fn();
    switch(fault){
      case "native edit":f.owner.state("ready",5);f.set({lease:{documentId:"model",revision:5},projection:{documentId:"model",revision:5}});break;
      case "same revision different owner":f.set({owner:f.newOwner()});break;
      case "project switch":f.set({session:{}});break;
      case "selection away/back":f.set({selectionVersion:5});break;
      case "plane away/back":f.set({planeVersion:4});break;
      case "projection replaced":f.set({projection:{...f.s().projection!}});break;
      case "lease missing":f.set({lease:undefined});break;
      case "controller unreadable":f.owner.state("quarantined",4,false);break;
      case "lease disagrees with Rust":f.owner.state("ready",5);break;
    }
    expect(await t.run(submit)).toBeUndefined();expect(submit).not.toHaveBeenCalled();
  });
it("does not mint authority for an unverified blank or an already unreadable owner",()=>{
  const f=make(true);f.set({blankEpoch:undefined});expect(f.ticket()).toBeUndefined();
  f.set({owner:f.owner});expect(f.ticket()).toBeUndefined();
});
it("admits only its own fresh open and the actual acknowledged r0",async()=>{
  const f=make(true),t=f.ticket()!,submit=vi.fn(async()=>true),o=f.newOwner(0);
  expect(await t.run(submit,async claim=>{
    o.state("new",0);expect(claim(o)).toBe(true);o.state("ready",0);
    f.set({blankEpoch:undefined,owner:o,lease:{documentId:"model",revision:0},projection:{documentId:"model",revision:0}});
  })).toBe(true);
  expect(submit).toHaveBeenCalledWith(o,{documentId:"model",revision:0},expect.any(Function));
});
it.each(["no fresh opener","other command opened r0","already occupied","A→B→vacant","late owner replacement",
  "missing r0 read","r0 advanced","cancel during open","two claims"] as const)("rejects cold race: %s",async fault=>{
  const f=make(true),t=f.ticket()!,submit=vi.fn(),o=f.newOwner(0);o.state("new",0);
  const publish=(owner:typeof o,revision:number)=>{owner.state("ready",revision);
    f.set({blankEpoch:undefined,owner,lease:{documentId:"model",revision},projection:{documentId:"model",revision}});};
  if(fault==="already occupied")publish(o,0);
  if(fault==="A→B→vacant")f.set({blankEpoch:{}});
  await t.run(submit,fault==="no fresh opener"?undefined:async claim=>{
    if(fault==="other command opened r0"){publish(o,0);return;}
    if(!claim(o))return;
    if(fault==="cancel during open")t.cancel();
    if(fault==="two claims")expect(claim(o)).toBe(false);
    publish(fault==="late owner replacement"?f.newOwner(0):o,fault==="r0 advanced"?1:0);
    if(fault==="missing r0 read")f.set({projection:undefined});
  });
  expect(submit).not.toHaveBeenCalled();
});
it("a caller waiting before its native send can recheck cancellation",async()=>{
  const f=make(),ticket=f.ticket()!,dispatch=vi.fn();
  await ticket.run(async(_o,_l,current)=>{await Promise.resolve();ticket.cancel();if(current())dispatch();});
  expect(dispatch).not.toHaveBeenCalled();
});

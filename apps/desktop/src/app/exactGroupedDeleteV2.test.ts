import { describe, expect, it } from "vitest";
import { createExactAuthoringV2, type ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelSessionV2TransportReceipt } from "../api/kernelSessionV2";

function fixture() {
  let revision=0, held=false, view:ExactAuthoringLeaseV2|undefined;
  let failId:string|undefined, failMode:"refused"|"unknown"="refused";
  const entities=new Set<string>(), undo:SpaceEdit[]=[], redo:SpaceEdit[]=[];
  type SpaceEdit={ids:string[];create:boolean};
  const put=(edit:SpaceEdit,reverse=false)=>edit.ids.forEach(id=>edit.create!==reverse?entities.add(id):entities.delete(id));
  const publications:{revision:number;ids:string[]}[]=[], requests:{op:string;expectedRevision:number;command?:{type:string;id?:string;targets?:{kind:"entity";id:string}[]}}[]=[];
  const controller=createExactAuthoringV2<{revision:number;ids:string[]}>({
    documentId:"doc",chordTolerance:0.001,
    client:{async send(input):Promise<KernelSessionV2TransportReceipt>{
      const r=JSON.parse(input) as typeof requests[number];
      requests.push(r);
      if(r.op!=="open")expect(r.expectedRevision).toBe(revision);
      const reply=(result:unknown):KernelSessionV2TransportReceipt=>({kind:"reply",output:JSON.stringify({
        documentId:"doc", protocolVersion:2, revision, ok:true, result,
      })});
      if(r.op!=="execute")return reply({op:r.op,undoDepth:undo.length,redoDepth:redo.length,
        views:[...entities].map(entityId=>({entityId}))});
      expect(held).toBe(true); // commands are below the real Store authoring barrier
      const c=r.command!;
      if(c.type==="remove_batch"&&c.targets?.some(t=>t.id===failId)){
        if(failMode==="unknown")return {kind:"transportError",code:"timedOut",uncertain:true};
        return {kind:"reply",output:JSON.stringify({documentId:"doc",protocolVersion:2,revision,ok:false,error:{code:"missingEntity",message:"Selected root is no longer available.\nNo edit published."}})};
      }
      let edit:SpaceEdit;
      if(c.type==="undo"){edit=undo.pop()!;redo.push(edit);put(edit,true);}
      else if(c.type==="redo"){edit=redo.pop()!;undo.push(edit);put(edit);}
      else {
        edit={ids:c.targets?.map(t=>t.id)??[c.id!],create:c.type==="line"};
        expect(edit.ids.every(id=>entities.has(id)===!edit.create)).toBe(true);
        undo.push(edit);redo.length=0;put(edit);
      }
      const base_revision=revision++;
      return reply({op:r.op,reply:{base_revision,revision,output:{kind:"edited",change:{
        upserted:edit.ids.filter(id=>entities.has(id)),removed:edit.ids.filter(id=>!entities.has(id)),
      }}}});
    }},
    project:(raw,lease)=>({revision:lease.revision,ids:(raw as {result:{views:{entityId:string}[]}}).result.views.map(row=>row.entityId).sort()}),
    publish:(scene,lease)=>{publications.push(scene); view=lease;return true;},
    leaseOwner:{current:()=>view,holdAuthoring:()=>{if(held)return false;held=true;return true;},releaseAuthoring:()=>{held=false;}},
  });
  const execute=(type:string,id?:string)=>controller.execute(view!,{type,...(id?{id}:{})});
  const remove=(...ids:string[])=>controller.execute(view!,{type:"remove_batch",targets:ids.map(id=>({kind:"entity",id}))});
  const fail=(id:string,mode:typeof failMode)=>{failId=id;failMode=mode;};
  return {controller,execute,remove,requests,publications,entities,fail};
}

describe("native atomic exact Delete",()=>{
  it("publishes all selected deletions together and moves them as one Undo/Redo action",async()=>{
    const f=fixture();
    await f.controller.open();
    await f.execute("line","a");await f.execute("line","b");await f.execute("line","unselected");
    const before=f.requests.length, published=f.publications.length;
    const removing=f.remove("a","b");
    expect(await f.execute("line","intruder")).toMatchObject({kind:"rejected",code:"busy"});
    expect(await removing).toMatchObject({kind:"published",revision:4});
    expect(f.requests.slice(before).map(r=>[r.op,r.expectedRevision,r.command])).toEqual([
      ["execute",3,{type:"remove_batch",targets:[{kind:"entity",id:"a"},{kind:"entity",id:"b"}]}],["read",4,undefined],
    ]);
    expect(f.publications.slice(published)).toEqual([{revision:4,ids:["unselected"]}]);
    expect(await f.execute("undo")).toMatchObject({kind:"published",revision:5});
    expect(f.publications[f.publications.length-1]?.ids).toEqual(["a","b","unselected"]);
    expect(await f.execute("redo")).toMatchObject({kind:"published",revision:6});
    expect(f.publications[f.publications.length-1]?.ids).toEqual(["unselected"]);
  });

  it("drops a previously undone native batch when new edits fork native history",async()=>{
    const f=fixture();
    await f.controller.open();await f.execute("line","a");await f.execute("line","b");
    await f.remove("a","b");await f.execute("undo");
    await f.execute("line","c");await f.execute("line","d");
    await f.execute("undo");
    expect(f.publications[f.publications.length-1]?.ids).toEqual(["a","b","c"]);
  });

  it("keeps the old scene and history available on a definitive refusal of the native batch",async()=>{
    const f=fixture();
    await f.controller.open();await f.execute("line","a");await f.execute("line","b");
    f.fail("a","refused");
    expect(await f.remove("a","b")).toEqual({kind:"rejected",code:"missingEntity",message:"Selected root is no longer available. No edit published."});
    expect(f.publications[f.publications.length-1]?.ids).toEqual(["a","b"]);
    expect(f.controller.canSave()).toBe(true);
  });

  it("does not expose or attempt to undo a deletion with an unknown native receipt",async()=>{
    const f=fixture();
    await f.controller.open();await f.execute("line","a");await f.execute("line","b");
    f.fail("b","unknown");
    expect(await f.remove("a","b")).toMatchObject({kind:"quarantined",write:"unknown"});
    expect(f.publications[f.publications.length-1]?.ids).toEqual(["a","b"]);
    expect(f.requests[f.requests.length-1]?.command).toEqual({type:"remove_batch",targets:[{kind:"entity",id:"a"},{kind:"entity",id:"b"}]});
    expect(f.controller.canSave()).toBe(false);
  });
});

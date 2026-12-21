import {describe,expect,it,vi} from "vitest";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {planExactDocumentEditV2,runExactDocumentEditV2} from "./exactDocumentEditV2";

const view={documentId:"d",revision:8,caches:[{bodyId:"body"}],curveCaches:[{entityId:"curve"}]} as unknown as KernelReadProjectionV2;
const mint=()=>{let i=0;return ()=>"00000000-0000-0000-0000-"+String(++i).padStart(12,"0");};
describe("native exact document edit setup",()=>{
  it("plans real native attachment rows for mixed picked entities and no private topology edits",()=>{
    const p=planExactDocumentEditV2(view,["curve","body"],["Architectural"],mint())!;
    expect(p.setup.map(e=>e.kind)).toEqual(["initialize","layer","attach"]);
    expect(p.graph.objects.map(o=>[o.id,o.entityId])).toEqual([[p.objectIds[0],"curve"],[p.objectIds[1],"body"]]);
    expect(p.setup[p.setup.length-1]?.edit).toEqual(p.objectIds.map((id,i)=>({
      id, name:"",owner:{kind:"model"},mode:"normal",layer:p.graph.layers[0].id,
      material:null,material_source:"layer",geometry:{kind:"session_entity",id:["curve","body"][i]},
    })));
    expect(planExactDocumentEditV2(view,["missing"],[],mint())).toBeUndefined();
  });
  it("never writes initialization when the command itself fails preflight or a target lacks a current read",async()=>{
    const send=vi.fn();
    const host={view:()=>view,owner:()=>({execute:send}),mint:mint()};
    const prepare=()=>({error:"two items required"});
    expect(await runExactDocumentEditV2(host,view,["body"],[],prepare)).toEqual({kind:"rejected",message:"two items required"});
    expect(await runExactDocumentEditV2(host,{...view},["body"],[],prepare)).toMatchObject({kind:"rejected"});
    expect(send).not.toHaveBeenCalled();
  });
  it("uses the published revision for each setup and for one final command",async()=>{
    let current=view;
    const targetIds=["curve","body"], plan=planExactDocumentEditV2(view,targetIds,[],mint())!;
    const send=vi.fn(async (lease:{revision:number},command:{edit:{kind:string}})=>{
      expect(lease.revision).toBe(current.revision);
      current={...current,revision:current.revision+1,documentGraph:command.edit.kind==="initialize"
        ?{...plan.graph,objects:[]}:plan.graph};
      return {kind:"published" as const,revision:current.revision};
    });
    const owner={execute:send};
    const result=await runExactDocumentEditV2({view:()=>current,owner:()=>owner,mint:mint()},view,targetIds,[],ctx=>({
      edit:{kind:"remove",edit:ctx.objectIds},
    }));
    expect(result).toEqual({kind:"published",revision:11});
    expect(send.mock.calls.map(([l,cmd])=>[l.revision,cmd.edit.kind])).toEqual([[8,"initialize"],[9,"attach"],[10,"remove"]]);
  });
  it("stops when the active document changes between setup packets",async()=>{
    let owner: {execute:(...args:never[])=>unknown};
    const send=vi.fn(async ()=>{owner={execute:vi.fn()};return {kind:"published" as const,revision:9};});
    owner={execute:send};
    const result=await runExactDocumentEditV2({view:()=>view,owner:()=>owner as {execute:typeof send},mint:mint()},
      view,["body"],[],c=>({edit:{kind:"remove",edit:c.objectIds}}));
    expect(result.kind).toBe("rejected");
    expect(send).toHaveBeenCalledTimes(1);
    expect(owner.execute).not.toHaveBeenCalled();
  });
});

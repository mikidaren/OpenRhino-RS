import {describe,expect,it,vi} from "vitest";
import {prepareExactGroupEditV2} from "./exactGroupEditV2";
import {planExactBlockDefinitionV2} from "./exactBlockDocumentV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import {applyExactLayerPanelActionV2,planExactDocumentEditV2,runExactDocumentEditV2} from "./exactDocumentEditV2";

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
  it("creates Block from loose or partially bound roots with one native edit, never setup history or fallback",async()=>{
    const allocate=mint();
    const plan=planExactDocumentEditV2(view,["curve","body"],[],allocate)!;
    const authored={...view,documentGraph:plan.graph};
    const partial={...authored,documentGraph:{...plan.graph,objects:plan.graph.objects.slice(0,1)}};
    const send=vi.fn(async()=>({kind:"published" as const,revision:9}));
    const owner={execute:send};
    const prepare=(ctx:Pick<typeof plan,"graph"|"objectIds">)=>planExactBlockDefinitionV2(ctx.graph,ctx.objectIds,allocate(),allocate(),"Native Block","Default",[1,0,0]);
    for(const [start,ids] of [[view,["curve","body"]],[partial,["body"]]] as const){
      send.mockClear();
      const host={view:()=>start,owner:()=>owner,mint:allocate};
      const result=await runExactDocumentEditV2(host,start,["curve","body"],[],prepare,"forbid");
      expect(result).toEqual({kind:"published",revision:9});
      expect(send).toHaveBeenCalledTimes(1);
      expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
        kind:"bind_and_block",edit:{initialize:start===view?expect.objectContaining({name:"Default"}):undefined,
          attachments:ids.map(id=>expect.objectContaining({geometry:{kind:"session_entity",id}})),
          block:{operation:"define_at_base_with_initial_instance",definition:expect.objectContaining({name:"Native Block",members:expect.any(Array)}),
            model_objects:expect.any(Array),instance:expect.objectContaining({mode:"normal"})}},
      }});
    }
    send.mockClear();const host={view:()=>authored,owner:()=>owner,mint:allocate};
    // An extra missing-layer setup and unrelated block operations still refuse.
    expect(await runExactDocumentEditV2(host,authored,["curve","body"],["Missing layer"],prepare,"forbid")).toMatchObject({kind:"rejected"});
    expect(send).not.toHaveBeenCalled();
    expect(await runExactDocumentEditV2(host,authored,["curve","body"],[],prepare,"forbid")).toEqual({kind:"published",revision:9});
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{kind:"block",edit:expect.objectContaining({operation:"define_at_base_with_initial_instance"})}});
    const failed=vi.fn(async()=>({kind:"rejected" as const,code:"staleRevision"}));
    const failedOwner={execute:failed};
    expect(await runExactDocumentEditV2({view:()=>view,owner:()=>failedOwner,mint:allocate},view,["curve","body"],[],prepare,"forbid")).toEqual({kind:"rejected",code:"staleRevision"});
    expect(failed).toHaveBeenCalledTimes(1);
    expect(await runExactDocumentEditV2({view:()=>view,owner:()=>failedOwner,mint:allocate},view,["curve"],[],
      ()=>({edit:{kind:"block",edit:{operation:"insert"}}}),"forbid")).toMatchObject({kind:"rejected"});
    expect(failed).toHaveBeenCalledTimes(1);
  });
  it.each(["hidden","locked"] as const)("publishes first %s selection with one binding CAS",async mode=>{
    const planned=planExactDocumentEditV2(view,["curve"],[],mint())!;
    const send=vi.fn(async()=>({kind:"published" as const,revision:9}));
    const owner={execute:send};
    const prepare=({objectIds}:Pick<typeof planned,"objectIds">)=>({edit:{kind:"properties" as const,
      edit:objectIds.map(target=>mode==="hidden"?{type:"set_visibility",target,visible:false}
        :{type:"set_locked",target,locked:true})}});
    const host={view:()=>view,owner:()=>owner,mint:mint()};
    expect(await runExactDocumentEditV2(host,view,["curve"],[],prepare)).toEqual({kind:"published",revision:9});
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
      kind:"bind_and_set_mode",edit:{initialize:planned.setup[0]?.edit,attachments:planned.setup[1]?.edit,
        targets:planned.objectIds,mode},
    }});
  });
  it("does not retry setup after an atomic mode rejection",async()=>{
    const graph=planExactDocumentEditV2(view,["body"],[],mint())!.graph;
    const start={...view,documentGraph:graph};
    const send=vi.fn(async()=>({kind:"rejected" as const,message:"Native property target disappeared."}));
    const owner={execute:send};
    const ctx={view:()=>start,owner:()=>owner,mint:()=> "00000000-0000-0000-0000-000000000033"};
    const result=await runExactDocumentEditV2(ctx,start,["curve"],[],({objectIds})=>({
      edit:{kind:"properties",edit:[{type:"set_visibility",target:objectIds[0],visible:false}]},
    }));
    expect(result).toEqual({kind:"rejected",message:"Native property target disappeared."});
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
      kind:"bind_and_set_mode",edit:{
        initialize:undefined,attachments:[expect.objectContaining({geometry:{kind:"session_entity",id:"curve"}})],
        targets:["00000000-0000-0000-0000-000000000033"],mode:"hidden",
      },
    }});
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

const layer=(id:string,name:string,parent:string|null=null)=>({id,name,parent,material:null,color:[10,20,30,44] as const,plot_color:[1,2,3,4] as const,plot_weight_mm:0.5,expanded:false,visible:true,locked:false});
const nativeLayerFixture=()=>{
  const base=planExactDocumentEditV2(view,[],[],mint())!.graph;
  const layers=[layer('default','Default'),layer('native','Native'),layer('empty','Empty'),layer('child','Child','native')];
  let current={...view,documentGraph:{...base,layers}} as unknown as KernelReadProjectionV2;
  const send=vi.fn(async()=>({kind:'published' as const,revision:current.revision+1}));
  const owner={execute:send}, log=vi.fn();
  const host={view:()=>current,owner:()=>owner};
  return {host,send,log,current,replace: (v:KernelReadProjectionV2)=>{current=v;}};
};
it('routes native color by the actual layer ID while retaining all other appearance fields',async()=>{
  const {host,send,log}=nativeLayerFixture();
  expect(applyExactLayerPanelActionV2(host,{kind:'color',name:'Native',color:[255,120,12]},log)).toBe(true);
  await vi.waitFor(()=>expect(send).toHaveBeenCalledWith({documentId:'d',revision:8},{type:'document_edit',edit:{kind:'layer',edit:[{kind:'set_appearance',id:'native',color:[255,120,12,44],plot_color:[1,2,3,4],plot_weight_mm:0.5,expanded:false}]}}));
  expect(send).toHaveBeenCalledTimes(1);
});
it('deletes only the empty noncurrent native layer with one command; protected names never send a command',async()=>{
  const a=nativeLayerFixture();
  expect(applyExactLayerPanelActionV2(a.host,{kind:'delete',name:'Empty',activeLayer:'Native',legacyLayer:false},a.log)).toBe(true);
  await vi.waitFor(()=>expect(a.send).toHaveBeenCalledWith({documentId:'d',revision:8},{type:'document_edit',edit:{kind:'layer',edit:[{kind:'delete',id:'empty'}]}}));
  expect(a.send).toHaveBeenCalledTimes(1);
  for(const action of [
    {kind:'delete',name:'Native',activeLayer:'Empty',legacyLayer:false},
    {kind:'delete',name:'Default',activeLayer:'Native',legacyLayer:false},
    {kind:'delete',name:'Empty',activeLayer:'Empty',legacyLayer:false},
    {kind:'delete',name:'Empty',activeLayer:'Native',legacyLayer:true},
    {kind:'delete',name:'NoSuch',activeLayer:'Native',legacyLayer:false},
  ] as const){
    const b=nativeLayerFixture();expect(applyExactLayerPanelActionV2(b.host,action,b.log)).toBe(true);
    await vi.waitFor(()=>expect(b.log).toHaveBeenCalledWith('error',expect.stringMatching(/^Layer:/)));
    expect(b.send).not.toHaveBeenCalled();
  }
});

it('does not delete an object-occupied layer or a layer referenced by a Block occurrence',async()=>{
  for(const field of ['objects','instances'] as const){
    const f=nativeLayerFixture();
    const graph=f.current.documentGraph!;
    if(graph.status!=='ready')throw Error('fixture');
    f.replace({...f.current,documentGraph:{...graph,[field]:[{id:'occupied',owner:{kind:'model'},entityId:'body',layer:'empty'}]}} as unknown as KernelReadProjectionV2);
    expect(applyExactLayerPanelActionV2(f.host,{kind:'delete',name:'Empty',activeLayer:'Native',legacyLayer:false},f.log)).toBe(true);
    await vi.waitFor(()=>expect(f.log).toHaveBeenCalledWith('error',expect.stringContaining('referenced objects/instances')));
    expect(f.send).not.toHaveBeenCalled();
  }
});
it('consumes native action without a legacy fallback when read graph or owner cannot prove the edit',async()=>{
  const f=nativeLayerFixture(),color={kind:'color' as const,name:'Empty',color:[1,2,3] as const};
  expect(applyExactLayerPanelActionV2({...f.host,owner:()=>undefined},color,f.log)).toBe(true);
  expect(f.log).toHaveBeenLastCalledWith('error','Layer: exact document is not writable.');
  f.replace({...f.current,documentGraph:undefined});
  expect(applyExactLayerPanelActionV2(f.host,color,f.log)).toBe(true);
  expect(f.log).toHaveBeenLastCalledWith('error','Layer: The layer name is ambiguous or missing.');
  expect(f.send).not.toHaveBeenCalled();
});

it("the Default color picker binds all 14 existing native roots in one transaction without changing geometry or current layer",async()=>{
  const bodies=Array.from({length:12},(_,i)=>({bodyId:"body-"+i}));
  const start={...view,caches:bodies,curveCaches:[{entityId:"curve"}],pointCaches:[{entityId:"point"}],unavailable:[]} as unknown as KernelReadProjectionV2;
  const send=vi.fn(async()=>({kind:"published" as const,revision:9})),owner={execute:send},select=vi.fn(),log=vi.fn();
  const host={view:()=>start,owner:()=>owner,mint:mint()};
  expect(applyExactLayerPanelActionV2(host,{kind:"color",name:"Default",color:[34,99,195]},log,select)).toBe(true);
  const layerId="00000000-0000-0000-0000-000000000001";
  await vi.waitFor(()=>expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
    kind:"bind_and_color_layer",edit:{id:layerId,color:[34,99,195],new_layer:null,provision:expect.objectContaining({id:layerId,name:"Default"}),
      attachments:[...bodies.map(b=>b.bodyId),"curve","point"].map(id=>expect.objectContaining({
        layer:layerId,owner:{kind:"model"},mode:"normal",material:null,material_source:"layer",geometry:{kind:"session_entity",id},
      }))},
  }}));
  expect(send).toHaveBeenCalledTimes(1);
  expect(select).not.toHaveBeenCalled();
});

it("promotes an actual named template row while binding implicit roots only to Default",async()=>{
  const send=vi.fn(async()=>({kind:"published" as const,revision:9})),owner={execute:send},log=vi.fn();
  expect(applyExactLayerPanelActionV2({view:()=>view,owner:()=>owner,mint:mint()},
    {kind:"color",name:"Layer 01",color:[34,99,195],shell:{visible:false,locked:true}},log)).toBe(true);
  const defaultId="00000000-0000-0000-0000-000000000001",targetId="00000000-0000-0000-0000-000000000002";
  await vi.waitFor(()=>expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
    kind:"bind_and_color_layer",edit:{id:targetId,color:[34,99,195],provision:expect.objectContaining({id:defaultId,name:"Default"}),
      new_layer:expect.objectContaining({id:targetId,name:"Layer 01",visible:false,locked:true}),
      attachments:["body","curve"].map(id=>expect.objectContaining({layer:defaultId,geometry:{kind:"session_entity",id}}))},
  }}));
  expect(send).toHaveBeenCalledTimes(1);
});

it("binds only previously loose Default roots and retains named layer and object material overrides",async()=>{
  const allocate=mint(),base=planExactDocumentEditV2(view,["curve"],["Other"],allocate)!.graph;
  const prior={...base.objects[0],layer:base.layers[1].id,mode:"locked" as const,material_source:"object" as const,material:"existing-material"};
  const graph={...base,objects:[prior]};
  const start={...view,documentGraph:graph,unavailable:[{entityId:"unavailable",kind:"body",code:"displayBudget"}]} as unknown as KernelReadProjectionV2;
  const send=vi.fn(async()=>({kind:"published" as const,revision:9})),owner={execute:send},log=vi.fn();
  expect(applyExactLayerPanelActionV2({view:()=>start,owner:()=>owner,mint:allocate},{kind:"color",name:"Default",color:[34,99,195]},log)).toBe(true);
  await vi.waitFor(()=>expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
    kind:"bind_and_color_layer",edit:{provision:null,new_layer:null,id:base.layers[0].id,color:[34,99,195],attachments:["body","unavailable"].map(id=>
      expect.objectContaining({layer:base.layers[0].id,geometry:{kind:"session_entity",id}}))},
  }}));
  expect(graph.objects[0]).toEqual(prior);
  expect(send).toHaveBeenCalledTimes(1);
});

it("binds and groups two loose objects in a single native CAS",async ()=>{
  const count=2;
  const ids=Array.from({length:count},(_,i)=>"curve-"+i);
  const start={...view,caches:[],curveCaches:ids.map(entityId=>({entityId}))} as unknown as KernelReadProjectionV2;
  const allocate=mint(),send=vi.fn(async ()=>({kind:"published" as const,revision:9}));
  const owner={execute:send};
  const host={view:()=>start,owner:()=>owner,mint:allocate};
  const result=await runExactDocumentEditV2(host,start,ids,[],ctx=>{
    const plan=prepareExactGroupEditV2("Group",ctx.graph,ctx.objectIds,{Name:"LobbyPair"},allocate);
    return plan.kind==="ready"?{edit:plan.edit}:{error:plan.reason};
  });
  expect(result).toEqual({kind:"published",revision:9});
  const planned=ids.map((_,i)=>"00000000-0000-0000-0000-"+String(i+2).padStart(12,"0"));
  const layerId="00000000-0000-0000-0000-000000000001";
  expect(send).toHaveBeenCalledTimes(1);
  expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
    kind:"bind_and_group",edit:{initialize:expect.objectContaining({id:layerId,name:"Default"}),
      attachments:ids.map((id,i)=>expect.objectContaining({id:planned[i],layer:layerId,geometry:{kind:"session_entity",id}})),
      group:{id:"00000000-0000-0000-0000-"+String(ids.length+2).padStart(12,"0"),name:"LobbyPair",members:planned}},
  }});
});

it("retains a named root and existing native child group, and sends no fallback on atomic failure",async ()=>{
  const allocate=mint(),base=planExactDocumentEditV2(view,["body"],[],allocate)!.graph;
  const oldId=base.objects[0].id;
  const named={...base.layers[0],name:"Lobby"};
  const child={id:"00000000-0000-0000-0000-000000000100",name:"Existing Child",members:[oldId]};
  const start={...view,documentGraph:{...base,layers:[named],groups:[child]}} as KernelReadProjectionV2;
  const send=vi.fn(async ()=>({kind:"rejected" as const,code:"staleRevision"}));
  const owner={execute:send};
  const result=await runExactDocumentEditV2({view:()=>start,owner:()=>owner,mint:allocate},start,["body","curve"],[],ctx=>{
    const plan=prepareExactGroupEditV2("Group",ctx.graph,ctx.objectIds,{Name:"Mixed"},allocate);
    return plan.kind==="ready"?{edit:plan.edit}:{error:plan.reason};
  });
  const newId="00000000-0000-0000-0000-000000000003";
  expect(result).toEqual({kind:"rejected",code:"staleRevision"});
  expect(send).toHaveBeenCalledTimes(1);
  expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
    kind:"bind_and_group",edit:{initialize:undefined,
      attachments:[expect.objectContaining({id:newId,layer:named.id,geometry:{kind:"session_entity",id:"curve"}})],
      group:{id:"00000000-0000-0000-0000-000000000004",name:"Mixed",members:[child.id,newId]}},
  }});
});

it.each([257,1024])("binds %i loose roots in one mode or group CAS without an artificial selection limit",async count=>{
  const ids=Array.from({length:count},(_,i)=>"curve-"+i);
  const loose={...view,caches:[],curveCaches:ids.map(entityId=>({entityId}))} as unknown as KernelReadProjectionV2;
  for(const operation of ["hide","lock","group"] as const){
    const allocate=mint(),send=vi.fn(async ()=>({kind:"published" as const,revision:9})),owner={execute:send};
    const plan=planExactDocumentEditV2(loose,ids,[],mint())!;
    expect(plan.objectIds).toHaveLength(count);
    const result=await runExactDocumentEditV2({view:()=>loose,owner:()=>owner,mint:allocate},loose,ids,[],ctx=>{
      if(operation==="group"){
        const p=prepareExactGroupEditV2("Group",ctx.graph,ctx.objectIds,{Name:"Large group"},allocate);
        return p.kind==="ready"?{edit:p.edit}:{error:p.reason};
      }
      return {edit:{kind:"properties",edit:ctx.objectIds.map(target=>operation==="hide"?{type:"set_visibility",target,visible:false}:{type:"set_locked",target,locked:true})}};
    });
    expect(result).toEqual({kind:"published",revision:9});expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{
      kind:operation==="group"?"bind_and_group":"bind_and_set_mode",edit:expect.objectContaining({attachments:expect.any(Array)}),
    }});
    const sent=(send.mock.calls as unknown as [unknown,{edit:{edit:{attachments:unknown[]}}}][])[0][1].edit.edit;
    expect(sent.attachments).toHaveLength(count);
  }
  expect(planExactDocumentEditV2(loose,[...ids,ids[0]],[],mint())).toBeUndefined();
});

it("keeps established authored Group/Ungroup wire unchanged",async ()=>{
  const allocate=mint(),send=vi.fn(async ()=>({kind:"published" as const,revision:9})),owner={execute:send};
  const graph=planExactDocumentEditV2(view,["body","curve"],[],allocate)!.graph;
  const start={...view,documentGraph:graph} as KernelReadProjectionV2;
  const members=graph.objects.map(o=>o.id),id=allocate();
  const group={id,name:"Already authored",members};
  expect(await runExactDocumentEditV2({view:()=>start,owner:()=>owner,mint:allocate},start,["body","curve"],[],()=>({
    edit:{kind:"group",edit:{op:"group",...group}},
  }))).toMatchObject({kind:"published"});
  expect(send).toHaveBeenLastCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{kind:"group",edit:{op:"group",...group}}});
  const grouped={...start,documentGraph:{...graph,groups:[group]}} as KernelReadProjectionV2;
  expect(await runExactDocumentEditV2({view:()=>grouped,owner:()=>owner,mint:allocate},grouped,["body","curve"],[],ctx=>{
    const plan=prepareExactGroupEditV2("Ungroup",ctx.graph,ctx.objectIds,{},allocate);
    return plan.kind==="ready"?{edit:plan.edit}:{error:plan.reason};
  })).toMatchObject({kind:"published"});
  expect(send.mock.calls).toHaveLength(2);
  expect(send).toHaveBeenLastCalledWith({documentId:"d",revision:8},{type:"document_edit",edit:{kind:"group",edit:{op:"ungroup",id}}});
});

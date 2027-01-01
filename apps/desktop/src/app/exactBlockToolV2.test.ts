import {describe,expect,it,vi} from "vitest";
import {blockModelToDefinitionV2} from "./exactBlockDocumentV2";
import type {CameraPreset,InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE,WORLD_RIGHT_CPLANE} from "../viewport/cplane";
import {createExactBlockToolV2,type ExactBlockToolPortsV2} from "./exactBlockToolV2";

import {localizeCommandText} from "../components/commandLineLocale";
import {createElement} from "react";
import {renderToStaticMarkup} from "react-dom/server";
import CommandBar from "../components/CommandBar";
type Frame=NonNullable<ReturnType<ExactBlockToolPortsV2["read"]>>;
type Ready=NonNullable<Extract<Frame["view"]["documentGraph"],{status:"ready"}>>;
const layer={id:"layer",name:"Default",parent:null,visible:true,locked:false,expanded:true,material:null,
  color:[0,0,0,255] as const,plot_color:[0,0,0,255] as const,plot_weight_mm:0};
const model={id:"obj",entityId:"line",name:"",owner:{kind:"model" as const},mode:"normal" as const,layer:layer.id,
  material:null,material_source:"layer" as const};
const p={x:0,y:0,z:0};
const cache={entityId:"line",representation:"line" as const,positions:[[0,0,0],[1,1,0]] as const,
  placement:{origin:p,x_axis:{...p,x:1},y_axis:{...p,y:1},normal:{...p,z:1}}};
function rig(mixed=false){
  const graph:Ready={status:"ready",unitSystem:4,metresPerUnit:1,sourceOmissions:[],layers:[layer],materials:[],
    definitions:[],groups:[],instances:[],objects:mixed?[model,{...model,id:"sheet",entityId:"body"}]:[model],definitionViews:[]};
  let frame:Frame={view:{documentId:"doc",revision:1,caches:[],curveCaches:[cache],unavailable:[],
    undoDepth:0,redoDepth:0,documentGraph:graph},owner:{},plane:WORLD_TOP_CPLANE,viewportGeneration:1,units:"mm",layerName:"Default"};
  let session:InteractiveSessionState|null=null,ids:readonly string[]=mixed?["line","body"]:["line"];
  const report=vi.fn();
  let n=0;
  let rejected=false;
  const calls:unknown[]=[];
  const submit:ExactBlockToolPortsV2["submit"]=async(view,targets,prepare)=>{
    expect(view).toBe(frame.view);
    const g=frame.view.documentGraph as Ready;
    const rows=targets.map(id=>g.objects.find(o=>o.entityId===id)!.id);
    const plan=prepare({graph:g,objectIds:rows});
    if("error" in plan)return {kind:"rejected",message:plan.error};
    const edit=plan.edit.edit;
    calls.push(edit);
    let updated=g;
    if(rejected)return {kind:"rejected",message:"native transaction refused"};
    if(edit.operation==="define_with_initial_instance"||edit.operation==="define_at_base_with_initial_instance")updated={...g,definitions:[...g.definitions,edit.definition],
      instances:[...g.instances,edit.instance],
      objects:g.objects.map(row=>edit.definition.members.includes(row.id)
        ?{...row,owner:{kind:"definition",id:edit.definition.id},mode:"definition_member"}:row),
      definitionViews:[{objectId:model.id,cache}]};
    if(edit.operation==="insert")updated={...g,instances:[...g.instances,edit.instance]};
    frame={...frame,view:{...view,revision:view.revision+1,undoDepth:view.undoDepth+1,documentGraph:updated}};
    return {kind:"published",revision:frame.view.revision};
  };
  const tool=createExactBlockToolV2(()=>({read:()=>frame,selection:()=>ids,readSession:()=>session,setSession:v=>{session=v;},
    report,mint:()=>"test-id-"+(++n),submit}));
  const source=(pane?:CameraPreset)=>({session:session!,frame:session!.viewportPointFrame!,generation:frame.viewportGeneration,pane});
  return {tool,source,calls,report,deselect(){ids=[];},select(){ids=["line"];},reject(){rejected=true;},
    changeRevision(){frame={...frame,view:{...frame.view,revision:frame.view.revision+1}};},
    preset(preset:CameraPreset){frame={...frame,preset};},
    plane(plane:Frame["plane"]){frame={...frame,plane};},
    generation(){frame={...frame,viewportGeneration:frame.viewportGeneration+1};},
    get graph(){return frame.view.documentGraph as Ready;},get view(){return frame.view;},
    get session(){return session;}};
}
describe("exact block session",()=>{
  it("displays the live base-point stage in both languages without modifying Name= or raw execution",async()=>{
    const a=rig();a.tool.start("Block",{Name:"Lobby (Door)"});
    const first=a.session!.prompt;
    expect(first).toBe("Block: pick the insertion base point (Name=Lobby (Door)).");
    expect(localizeCommandText("zh-CN",first)).toBe("Block：指定块插入基准点（Name=Lobby (Door)）。");
    expect(localizeCommandText("en",first)).toBe(first);
    const noop=()=>{};
    const commandBar=(language:"en"|"zh-CN")=>renderToStaticMarkup(createElement(CommandBar,{
      language,exactAuthority:true,interactiveSession:a.session,logs:[],activePrompt:null,lastCommand:null,
      onExecuteRaw:noop,onUpdatePromptOption:noop,onAcceptPrompt:noop,onCancelPrompt:noop,onRepeatLast:noop,
    }));
    expect(commandBar("zh-CN")).toContain("Block：指定块插入基准点（Name=Lobby (Door)）。");
    expect(commandBar("en")).toContain(first);
    expect(a.tool.text("Name=门 A")).toBe(true);
    const next=a.session!.prompt;
    expect(localizeCommandText("zh-CN",next)).toBe("Block：指定块插入基准点（Name=门 A）。");
    expect(localizeCommandText("en",next)).toBe(next);
    await a.tool.point([2,3,4],a.source());
    await vi.waitFor(()=>expect(a.session).toBeNull());
    expect(a.calls).toMatchObject([{operation:"define_at_base_with_initial_instance",definition:{name:"门 A"}}]);
  });
  it("uses the selected model rows and completes a named block on its base click",async()=>{
    const a=rig();
    a.tool.start("Block",{Name:"Door"});
    expect(a.session?.prompt).toMatch(/insertion base point/);
    await a.tool.point([0,0,0],a.source());
    await vi.waitFor(()=>expect(a.session).toBeNull());
    const identity=[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]];
    expect(a.calls).toMatchObject([
      {operation:"define_with_initial_instance",definition:{id:"test-id-1",name:"Door",members:["obj"]},model_objects:["obj"],
        instance:{id:"test-id-2",definition:"test-id-1",owner:{kind:"model"},mode:"normal",
          layer:"layer",material:null,material_source:"layer",native_transform:identity,metre_transform:identity}},
    ]);
    // The mock port counts submissions only; native history is independently
    // verified by block_initial_instance_wire.rs, not by this UI mock.
    expect(a.view.undoDepth).toBe(1);
    expect(a.report).toHaveBeenLastCalledWith("result",expect.stringContaining("one Undo step"));
  });
  it("creates a multi-object default-name block immediately at a nonzero clicked base",async()=>{
    const a=rig(true);a.tool.start("Block");
    expect(a.session?.options.Name).toBe("Block 01");
    await a.tool.point([2,3,4],a.source());
    await vi.waitFor(()=>expect(a.session).toBeNull());
    expect(a.calls).toMatchObject([{operation:"define_at_base_with_initial_instance",definition:{name:"Block 01",members:["obj","sheet"]},model_objects:["obj","sheet"],instance:{metre_transform:[[1,0,0,2],[0,1,0,3],[0,0,1,4],[0,0,0,1]]}}]);
    expect(a.view.undoDepth).toBe(1);
  });
  it("supports command-first selection and optional Name before a valid base click",async()=>{
    const a=rig();a.deselect();a.tool.start("Block");a.select();
    expect(a.session?.exactTransformPostSelect?.()).toBe(true);
    expect(a.tool.text("")).toBe(true);
    expect(a.tool.text("Name=Lobby Door")).toBe(true);
    await a.tool.point([2,3,4],a.source());
    await vi.waitFor(()=>expect(a.session).toBeNull());
    expect(a.calls).toMatchObject([{operation:"define_at_base_with_initial_instance",definition:{name:"Lobby Door"}}]);
  });
  it("never retries a refused native atomic edit as separate Define or Insert operations",async()=>{
    const a=rig();const before=a.graph;a.reject();a.tool.start("Block");
    await a.tool.point([0,0,0],a.source());a.tool.text("Door");a.tool.text("Door");
    await vi.waitFor(()=>expect(a.session).toBeNull());
    expect(a.calls).toHaveLength(1);
    expect(a.calls[0]).toMatchObject({operation:"define_with_initial_instance"});
    expect(a.graph).toBe(before);expect(a.view.undoDepth).toBe(0);
    expect(a.report).toHaveBeenLastCalledWith("error",expect.stringContaining("native transaction refused"));
  });
  it("refuses canceled, changed-selection or changed-revision prompts without submitting",async()=>{
    for(const invalidate of ["cancel","selection","revision"] as const){
      const a=rig();a.tool.start("Block");const source=a.source();
      if(invalidate==="cancel")a.tool.cancel();
      if(invalidate==="selection")a.deselect();
      if(invalidate==="revision")a.changeRevision();
      a.tool.point([0,0,0],source);a.tool.reconcile();
      expect(a.session).toBeNull();expect(a.calls).toEqual([]);expect(a.view.undoDepth).toBe(0);
    }
  });
  it("inserts by native definition, then changes one shared exact line instead of copying replacement meshes",async()=>{
    const a=rig();
    a.tool.start("Block",{Name:"Door"});await a.tool.point([0,0,0],a.source());
    await vi.waitFor(()=>expect(a.session).toBeNull());
    a.tool.start("Insert",{Name:"Door"});await a.tool.point([2,1,0],a.source());
    a.tool.text("2");a.tool.text("90");
    await vi.waitFor(()=>expect(a.session).toBeNull());
    expect(a.calls[a.calls.length-1]).toMatchObject({operation:"insert",instance:{definition:"test-id-1",
      metre_transform:[[0,-2,0,2],[2,0,0,1],[0,0,2,0],[0,0,0,1]]}});
    a.tool.start("BlockEdit",{}, {instanceId:"test-id-2",objectId:"obj"});
    await a.tool.point([0,0,0],a.source());await a.tool.point([3,4,0],a.source());
    expect(a.calls[a.calls.length-1]).toMatchObject({operation:"edit_geometry",definition:"test-id-1",object:"obj",
      replacement:{kind:"line",id:"line",start:[0,0,0],end:[3,4,0]}});
  });
  it("keeps invalid base picks from writing and generates a fresh default name",async()=>{
    const a=rig();a.tool.start("Block");await a.tool.point([NaN,0,0],a.source());
    expect(a.calls).toEqual([]);expect(a.session).not.toBeNull();a.tool.cancel();
    a.tool.start("Block");await a.tool.point([0,0,0],a.source());await vi.waitFor(()=>expect(a.session).toBeNull());
    // The first root was consumed, so the mock provides the next name option without submitting it.
    a.tool.start("Block");expect(a.session?.options.Name).toBe("Block 02");a.tool.cancel();
  });
});

it("edits a shared line in the picked occurrence coordinate frame even when the click hit a direct surface member",async()=>{
  const a=rig(true);
  a.tool.start("Block",{Name:"Door"});await a.tool.point([0,0,0],a.source());
  await vi.waitFor(()=>expect(a.session).toBeNull());
  a.tool.start("Insert",{Name:"Door"});await a.tool.point([4,6,0],a.source());
  a.tool.text("2");a.tool.text("90");
  await vi.waitFor(()=>expect(a.session).toBeNull());
  a.tool.start("BlockEdit",{}, {instanceId:"test-id-3",objectId:"sheet"});
  await a.tool.point([4,6,0],a.source());await a.tool.point([0,12,0],a.source());
  expect(a.calls[a.calls.length-1]).toMatchObject({operation:"edit_geometry",definition:"test-id-1",object:"obj",
    replacement:{kind:"line",start:[0,0,0],end:[3,2,0]}});
});

it("does not mistake a rounded occurrence round trip for an exact coordinate match",()=>{
  const matrix=[[1,0,0,2**-54],[0,1,0,0],[0,0,1,0],[0,0,0,1]] as const;
  const instance={...model,id:"a",definition:"d",native_transform:matrix,metre_transform:matrix};
  expect(blockModelToDefinitionV2([1,0,0],instance)).toBeUndefined();
  expect(blockModelToDefinitionV2([2**-54,0,0],instance)).toEqual([0,0,0]);
});

it("keeps a captured WorldTop frame across actual pane identity and uses the Insert point pane normal",async()=>{
  const a=rig();a.preset("top");a.tool.start("Block",{Name:"PaneDoor"});
  const base=a.session!.viewportPointFrame;
  expect(base).toMatchObject({anyPane:true,plane:WORLD_TOP_CPLANE,basePlane:WORLD_TOP_CPLANE,preset:"top"});
  a.preset("front");await a.tool.point([2,0,3],a.source("front"));await vi.waitFor(()=>expect(a.session).toBeNull());
  expect(a.calls[0]).toMatchObject({operation:"define_at_base_with_initial_instance",instance:{metre_transform:[[1,0,0,2],[0,1,0,0],[0,0,1,3],[0,0,0,1]]}});
  a.preset("top");a.tool.start("Insert",{Name:"PaneDoor"});const source=a.source("right");
  a.preset("right");await a.tool.point([0,4,6],source);a.preset("front");a.tool.text("2");
  expect(a.session!.prompt).toContain("CPlane=World Right");
  expect(localizeCommandText("zh-CN",a.session!.prompt)).toContain("工作平面=World Right");
  a.tool.text("90");await vi.waitFor(()=>expect(a.session).toBeNull());
  expect(a.calls[1]).toMatchObject({operation:"insert",instance:{metre_transform:[[2,0,0,0],[0,0,-2,4],[0,2,0,6],[0,0,0,1]]}});
  // Typed world input uses the command-start active CPlane normal; never reinterprets XYZ.
  a.preset("front");a.tool.start("Insert",{Name:"PaneDoor"});a.tool.text("w2m,3m,4m");a.tool.text("1");a.tool.text("90");
  await vi.waitFor(()=>expect(a.session).toBeNull());
  expect(a.calls[2]).toMatchObject({operation:"insert",instance:{metre_transform:[[0,0,-1,2],[0,1,0,3],[1,0,0,4],[0,0,0,1]]}});
  // Explicit CPlane remains authoritative even when another pane supplied the point.
  a.plane(WORLD_RIGHT_CPLANE);a.preset("top");a.tool.start("Insert",{Name:"PaneDoor"});await a.tool.point([2,5,6],a.source("front"));
  a.tool.text("1");a.tool.text("90");await vi.waitFor(()=>expect(a.session).toBeNull());
  expect(a.calls[3]).toMatchObject({operation:"insert",instance:{metre_transform:[[1,0,0,2],[0,0,-1,5],[0,1,0,6],[0,0,0,1]]}});
});

it("rejects a stale point frame after generation or CPlane changes on any pane",()=>{
  for(const change of ["generation","plane"] as const){
    const a=rig();a.preset("top");a.tool.start("Block");
    const source=a.source("front");
    if(change==="generation")a.generation();else a.plane(WORLD_RIGHT_CPLANE);
    a.tool.point([1,0,2],source);a.tool.reconcile();
    expect(a.calls).toEqual([]);expect(a.session).toBeNull();
  }
});

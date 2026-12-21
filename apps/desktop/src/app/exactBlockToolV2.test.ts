import {describe,expect,it,vi} from "vitest";
import {blockModelToDefinitionV2} from "./exactBlockDocumentV2";
import type {InteractiveSessionState} from "../types/blueprint";
import {WORLD_TOP_CPLANE} from "../viewport/cplane";
import {createExactBlockToolV2,type ExactBlockToolPortsV2} from "./exactBlockToolV2";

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
    if(edit.operation==="define")updated={...g,definitions:[...g.definitions,edit.definition],
      objects:g.objects.map(row=>edit.definition.members.includes(row.id)
        ?{...row,owner:{kind:"definition",id:edit.definition.id},mode:"definition_member"}:row),
      definitionViews:[{objectId:model.id,cache}]};
    if(edit.operation==="insert")updated={...g,instances:[...g.instances,edit.instance]};
    frame={...frame,view:{...view,revision:view.revision+1,documentGraph:updated}};
    return {kind:"published",revision:frame.view.revision};
  };
  const tool=createExactBlockToolV2(()=>({read:()=>frame,selection:()=>ids,readSession:()=>session,setSession:v=>{session=v;},
    report,mint:()=>"test-id-"+(++n),submit}));
  const source=()=>({session:session!,frame:session!.viewportPointFrame!,generation:1});
  return {tool,source,calls,report,deselect(){ids=[];},select(){ids=["line"];},get session(){return session;}};
}
describe("exact block session",()=>{
  it("uses selected model rows, then origin, then a name, and inserts the first linked occurrence",async()=>{
    const a=rig();
    a.tool.start("Block");
    expect(a.session?.prompt).toMatch(/origin/);
    await a.tool.point([0,0,0],a.source());
    expect(a.calls).toEqual([]);
    expect(a.session?.prompt).toMatch(/name/);
    expect(a.tool.text("Door")).toBe(true);
    await vi.waitFor(()=>expect(a.calls.length).toBe(2));
    expect(a.calls).toMatchObject([
      {operation:"define",definition:{id:"test-id-1",name:"Door",members:["obj"]},model_objects:["obj"]},
      {operation:"insert",instance:{id:"test-id-2",definition:"test-id-1",owner:{kind:"model"},mode:"normal",
        layer:"layer",metre_transform:[[1,0,0,0],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}},
    ]);
    expect(a.report).toHaveBeenLastCalledWith("result",expect.stringContaining("two Undo steps"));
  });
  it("allows no-preselected objects, but refuses a non-origin base without creating a definition",async()=>{
    const a=rig();a.deselect();a.tool.start("Block");a.select();
    expect(a.session?.exactTransformPostSelect?.()).toBe(true);
    expect(a.tool.text("")).toBe(true);
    await a.tool.point([2,3,4],a.source());
    expect(a.calls).toEqual([]);
    expect(a.report).toHaveBeenLastCalledWith("info",expect.stringContaining("world origin"));
  });
  it("inserts by native definition, then changes one shared exact line instead of copying replacement meshes",async()=>{
    const a=rig();
    a.tool.start("Block");await a.tool.point([0,0,0],a.source());a.tool.text("Door");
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
});

it("edits a shared line in the picked occurrence coordinate frame even when the click hit a direct surface member",async()=>{
  const a=rig(true);
  a.tool.start("Block");await a.tool.point([0,0,0],a.source());a.tool.text("Door");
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

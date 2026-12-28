import {describe,it,expect,vi} from "vitest";
import {serializeTomo3DProjectStrict,deserializeTomo3DProject} from "../core/projectIO";
import {applyWallThicknessV2,inspectWallControlV2,previewWallThicknessV2} from "./nativeWallParameterBindingV2";
import {createKernelSessionV2Client} from "../api/kernelSessionV2";
import type {NativeWallThicknessBindingV1} from "../types/blueprint";

const binding:NativeWallThicknessBindingV1={definition:"definition",object:"wall",body:"body",
  negative_face:"f0",positive_face:"f1",axis:"y",center_local_mm:0};
describe("native wall control metadata and explicit action",()=>{
  it("cold project metadata preserves only the immutable native relation",()=>{
    const state={name:"Linked wall family",meshes:[],curves:[],blueprint:{version:"1.0",name:"Wall",description:"",nodes:[],wires:[],nativeWallControls:[binding]}};
    const cold=deserializeTomo3DProject(serializeTomo3DProjectStrict(state));
    expect(cold.ok).toBe(true);
    if(cold.ok)expect(cold.project.blueprint.nativeWallControls).toEqual([binding]);
  });
  it("reads current native value and offers one explicitly scoped same-definition edit",async()=>{
    const lease={documentId:"document",revision:8};
    const execute=vi.fn(async()=>({kind:"published"}));
    const invoke=vi.fn(async(_cmd:string,{request:raw}:{request:string})=>{
      const q=JSON.parse(raw),rev=q.op==="stage_open"?8:q.expectedRevision;
      return JSON.stringify({protocolVersion:2,documentId:"document",revision:rev,ok:true,
        result:{op:q.op,...(q.op==="inspect_definition_wall_thickness"?{state:{binding,thickness_mm:q.query.kind==="preview"?200:240,affected_instances:["a","b"]}}:{})}});
    });
    const client=createKernelSessionV2Client({native:true,invokeNative:invoke});
    expect((await client.send(JSON.stringify({protocolVersion:2,documentId:"document",op:"stage_open",archive:"native"}))).kind).toBe("reply");
    const owner={documentId:"document",client,controller:{canSave:()=>true,execute}};
    const scope={active:()=>owner,current:()=>lease};
    const read=await inspectWallControlV2(scope,{kind:"read",binding});
    expect(read.state.thickness_mm).toBe(240);
    expect(execute).not.toHaveBeenCalled();
    const preview=await previewWallThicknessV2(scope,read,200);
    expect(execute).not.toHaveBeenCalled();
    await applyWallThicknessV2(scope,preview);
    expect(execute).toHaveBeenCalledTimes(1);
    expect(execute).toHaveBeenCalledWith(lease,{type:"document_edit",edit:{kind:"block",edit:{
      operation:"set_wall_thickness",binding,expected_instances:["a","b"],new_thickness_mm:200}}});
  });
});
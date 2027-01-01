import {describe,it,expect,vi} from "vitest";
import {DocumentStore} from "./documentStore";
import {createExactAppSessionV2} from "./exactAppSessionV2";
import {createSceneLight} from "../core/sceneLightModel";

describe("revision zero local native recovery",()=>{
  it("retains authored host light metadata and an actual checkpoint receipt, never exports a legacy mesh document",async()=>{
    const store=new DocumentStore(),calls:string[]=[];
    const archive=JSON.stringify({schema:"tomo.session-history/4",revision:0,cursor:0,snapshots:[],edits:[],current:[],allocated:[],allocated_topology:[]});
    const send=vi.fn(async(input:string)=>{
      const q=JSON.parse(input);calls.push(q.op);
      const result=q.op==="read"?{op:q.op,undoDepth:0,redoDepth:0,views:[]}:
        q.op==="checkpoint"?{op:q.op,archive}:{op:q.op};
      return {kind:"reply" as const,output:JSON.stringify({protocolVersion:2,ok:true,documentId:q.documentId,revision:0,result})};
    });
    const readCheckpoint=vi.fn(send),operation=createExactAppSessionV2(store,false,()=>({send,dispose:()=>{},readCheckpoint}),()=>"native-zero");
    expect(await operation.ensure(()=>true)).toBeDefined();
    const lamp=createSceneLight("PointLight",{id:"host-lamp",name:"Recovery Lamp"});
    const value=await operation.autosaveCheckpoint(()=>({name:"Lights only",lights:[lamp],meshes:[],curves:[]}),()=>true,new AbortController().signal);
    expect(typeof value).toBe("string");
    const file=JSON.parse(String(value));
    expect(file).toMatchObject({schemaVersion:"tomo3d.project.kernel-session/2",kernelRevision:0,kernelCheckpoint:archive,projectMetadata:{lights:[lamp]}});
    expect(calls).toEqual(["open","read","checkpoint"]);expect(readCheckpoint).toHaveBeenCalledOnce();expect(operation.current()?.revision).toBe(0);
  });
});

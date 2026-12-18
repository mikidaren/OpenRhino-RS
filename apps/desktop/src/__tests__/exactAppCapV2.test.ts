import {describe,expect,it} from "vitest";
import {DocumentStore} from "../app/documentStore";
import {createExactAppSessionV2,executeExactAppCommandV2,type ExactV2PickSelection} from "../app/exactAppSessionV2";
import {bindExactSubobjectEditV2} from "../app/exactSubobjectEditV2";
import {bindKernelViewportV2} from "../app/kernelViewportV2";
import {resolveCommandInput} from "../rhino/commands";

const placement={origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}};
const display={kind:"body",status:"ready",placement,
  positions:[[0,0,0],[1,0,0],[0,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],
  edges:[[0,0,0],[1,0,0]],triangleFaceIds:["face-a"],edgeSegmentIds:["edge-a"]};

function setup(){
  const store=new DocumentStore<null>("mm"), notes:[string,string][]=[], requests:Record<string,unknown>[]=[];
  let revision=0, refuse=false;
  const operation=createExactAppSessionV2(store,false,()=>({dispose(){},async send(raw:string){
    const q=JSON.parse(raw);
    requests.push(q);
    const base_revision=revision, common={protocolVersion:2,documentId:q.documentId};
    if(q.command?.type==="cap"&&refuse)return {kind:"reply",output:JSON.stringify({...common,ok:false,revision,
      error:{code:"geometryRejected"}})};
    if(q.op==="execute")revision++;
    const result=q.op==="read"?{op:"read",undoDepth:revision,redoDepth:0,
      views:revision?[{entityId:"exact",display}]:[]}:
      {op:q.op,reply:{base_revision,revision,output:{kind:"edited"}}};
    return {kind:"reply",output:JSON.stringify({...common,ok:true,revision,result})};
  }}),()=>"cap-app-doc");
  const run=(raw:string,view?:ReturnType<typeof bindKernelViewportV2>&ReturnType<typeof bindExactSubobjectEditV2>,
    selection?:ExactV2PickSelection,readSelection?:()=>ExactV2PickSelection|undefined)=>
    executeExactAppCommandV2(operation,()=>{throw Error("Cap must not open another owner");},"Cap",raw,"mm",view,selection,
      "Cap fixture",(level,message)=>notes.push([level,message]),undefined,undefined,readSelection);
  async function seed(){
    const owner=await operation.ensure(()=>true);
    const created=await owner!.controller.execute(operation.current()!,{type:"box"});
    expect(created.kind).toBe("published");
    const projection=store.getKernelReadProjectionV2()!;
    const viewport=bindKernelViewportV2(projection,operation.current);
    const editor=bindExactSubobjectEditV2(viewport,operation.current);
    const [cache]=projection.caches;
    const selection={intent:"subObject" as const,pick:editor.resolve(cache!,"edge",0)!};
    return {view:{...viewport,...editor},selection};
  }
  return {store,operation,notes,requests,run,seed,refuse:()=>{refuse=true;}};
}

describe("exact App Cap command handoff",()=>{
  it("leaves the registered noninteractive ordinary command unchanged",async()=>{
    const h=setup();
    const parsed=resolveCommandInput("CapHoles",undefined,{authority:"exactV2"});
    expect(parsed?.spec.name).toBe("Cap");
    expect(Boolean(parsed?.spec.interactive)).toBe(false);
    expect(await h.run("")).toBe(false);
    expect(h.requests).toEqual([]);
  });
  it("submits only one typed native request from a current genuine edge, then publishes",async()=>{
    const h=setup(),{view,selection}=await h.seed();
    const n=h.requests.length;
    expect(await h.run("",view,selection,()=>selection)).toBe(true);
    expect(h.requests.slice(n)).toEqual([
      {protocolVersion:2,documentId:"cap-app-doc",op:"execute",expectedRevision:1,
        command:{type:"cap",target:{body:"exact",edge:"edge-a"},
          new_face:expect.stringMatching(/^cap-face:[0-9a-f-]{36}$/i)}},
      {protocolVersion:2,documentId:"cap-app-doc",op:"read",expectedRevision:2,chordTolerance:0.001},
    ]);
    expect(h.store.getKernelReadProjectionV2()).toMatchObject({revision:2,undoDepth:2});
    expect(h.store.getSnapshot().sceneMeshes).toEqual([]);
    expect(h.store.getSnapshot().sceneCurves).toEqual([]);
    expect(h.notes[h.notes.length-1]).toEqual(["result","Exact Cap: published."]);
  });
  it("consumes refused Cap without refreshing, history change or legacy mesh writes",async()=>{
    const h=setup(),{view,selection}=await h.seed();
    h.refuse();
    const n=h.requests.length, projection=h.store.getKernelReadProjectionV2(), scene=h.store.getSnapshot();
    expect(await h.run("",view,selection,()=>selection)).toBe(true);
    expect(h.requests.slice(n).map(r=>r.op)).toEqual(["execute"]);
    expect(h.store.getKernelReadProjectionV2()).toBe(projection);
    expect(h.store.getSnapshot()).toBe(scene);
    expect(h.operation.current()?.revision).toBe(1);
    expect(h.operation.active()?.controller.canSave()).toBe(true);
    expect(h.notes[h.notes.length-1]).toEqual(["error","Exact Cap: Rust refused the selected edge (geometryRejected). No geometry changed."]);
  });
  it("never dispatches arbitrary args, unminted edge lookalikes or a replaced selection",async()=>{
    const h=setup(),{view,selection}=await h.seed();
    const n=h.requests.length;
    expect(await h.run("Face=forged",view,selection,()=>selection)).toBe(true);
    expect(await h.run("",view,{...selection,pick:{...selection.pick}})).toBe(true);
    expect(await h.run("",view,selection,()=>undefined)).toBe(true);
    expect(h.requests).toHaveLength(n);
    expect(h.store.getSnapshot().sceneMeshes).toEqual([]);
  });
});

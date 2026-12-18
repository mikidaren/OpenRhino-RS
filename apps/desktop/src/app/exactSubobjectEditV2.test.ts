import {describe,expect,it} from "vitest";
import {bindKernelViewportV2} from "./kernelViewportV2";
import {projectKernelReadReplyV2} from "./kernelReadProjectionV2";
import {bindExactSubobjectEditV2} from "./exactSubobjectEditV2";

const lease={documentId:"exact-incarnation",revision:7};
const v=(x:number,y:number,z:number)=>({x,y,z});
const frame={origin:v(40_000_000,5_000_000,9_000_000),x_axis:v(0,1,0),y_axis:v(0,0,1),normal:v(1,0,0)};
const display={
  kind:"body",status:"ready",placement:frame,
  positions:[[0,0,0],[1,0,0],[1,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],
  indices:[0,1,2],triangleFaceIds:["f9"],
  edges:[[0,0,0],[1,0,0],[0,0,0],[0,1,0]],edgeSegmentIds:["edge-2","0007"],
};
function setup(placement=frame) {
  let current:typeof lease|undefined=lease;
  const view=projectKernelReadReplyV2({protocolVersion:2,ok:true,...lease,result:{
    op:"read",undoDepth:1,redoDepth:0,views:[
      {entityId:"body-a",display:{...display,placement}},{entityId:"body-b",display},
      {entityId:"invisible",display:{kind:"body",status:"unavailable",code:"noDisplay"}},
    ],
  }},lease)!;
  const viewport=bindKernelViewportV2(view,()=>current);
  const editor=bindExactSubobjectEditV2(viewport,()=>current);
  const [a,b]=view.caches;
  return {
    viewport,editor,a,b,retire:()=>{current={...lease,revision:8};},
    untouchedFace:viewport.resolve(a!,"face",0)!,
    face:editor.resolve(a!,"face",0)!,
    edge:editor.resolve(a!,"edge",1)!,
  };
}
const ready=(command:unknown)=>({kind:"ready",documentId:lease.documentId,expectedRevision:7,command});
const selected=<T>(...picks:T[])=>({intent:"subObject" as const,picks});

describe("exact v2 OffsetFace and MoveEdge",()=>{
  it("uses a single authentic face key and sends signed distance in metres",()=>{
    const {editor,face}=setup();
    expect(editor.prepare("OffsetFace","Distance=-250 mm","m",selected(face))).toEqual(
      ready({type:"offset_face",target:{body:"body-a",face:"f9"},signed_distance:-0.25}));
  });
  it("routes an authentic segment ID to its owner and turns only the world vector into local displacement",()=>{
    const {editor,edge,b}=setup();
    expect(edge.id).toBe("0007");
    const other=editor.resolve(b!,"edge",1)!;
    const raw="Delta=2000mm,3000,4m";
    expect(editor.prepare("MoveEdge",raw,"mm",selected(edge))).toEqual(
      ready({type:"move_edge",target:{body:"body-a",edge:"0007"},local_displacement:v(3,4,2)}));
    expect(editor.prepare("MoveEdge",raw,"mm",selected(other))).toEqual(
      ready({type:"move_edge",target:{body:"body-b",edge:"0007"},local_displacement:v(3,4,2)}));
  });
  it("refuses lookalikes, mesh/foreign ordinals, body mode, and multiple selections",()=>{
    const {editor,face,edge,a,untouchedFace}=setup();
    const raw="Distance=2m";
    expect(editor.resolve({...a!,bodyId:"mesh-pretending-to-be-body"},"face",0)).toBeUndefined();
    expect(editor.resolve(a!,"edge",77)).toBeUndefined();
    for(const picks of [[],[untouchedFace],[{...face}],[face,face],[face,edge],[edge]])
      expect(editor.prepare("OffsetFace",raw,"m",selected(...picks)).kind).toBe("rejected");
    expect(editor.prepare("OffsetFace",raw,"m",{intent:"body",picks:[face]}).kind).toBe("rejected");
    expect(editor.prepare("MoveEdge","Delta=1,1,1","m",selected({...edge,id:"tessellation:1"})).kind).toBe("rejected");
  });
  it("rejects a stale selection and an input from another binding even if lease and ID match",()=>{
    const a=setup(),b=setup();
    expect(a.editor.prepare("MoveEdge","Delta=1,1,1","m",selected(b.edge)).kind).toBe("rejected");
    a.retire();
    expect(a.editor.prepare("MoveEdge","Delta=1,1,1","m",selected(a.edge))).toEqual({kind:"rejected",reason:"staleSelection"});
  });
  it("rejects every implicit, ill-formed or non-finite edit, without changing Move or PushPull",()=>{
    const {editor,face,edge}=setup();
    for(const raw of ["","Distance=0","Distance=nonsense","Distance=omitted 2m","Distance=2m Copy=Yes"])
      expect(editor.prepare("OffsetFace",raw,"m",selected(face)).kind).toBe("rejected");
    for(const raw of ["","Delta=0,0,0","Delta=1,2","Delta=NaN,2,3","Delta=1,2,3 Delta=4,5,6"])
      expect(editor.prepare("MoveEdge",raw,"m",selected(edge)).kind).toBe("rejected");
    expect(editor.prepare("Move","Delta=1,2,3","m",selected(edge))).toEqual({kind:"unhandled"});
    expect(editor.prepare("PushPull","Distance=1","m",selected(face))).toEqual({kind:"unhandled"});
  });
  it("never guesses a local edge displacement from a non-rigid placement",()=>{
    const {editor,edge}=setup({...frame,normal:v(2,0,0)});
    expect(editor.prepare("MoveEdge","Delta=1,1,1","m",selected(edge))).toEqual({kind:"rejected",reason:"invalidPlacement"});
  });
});

describe("exact v2 Cap attempts",()=>{
  it("passes only a minted single exact edge and lazily allocates the new face ID",()=>{
    const {editor,edge,b}=setup();
    const other=editor.resolve(b!,"edge",1)!;
    let allocated=0;
    const next=()=>`cap-face-${++allocated}`;
    expect(editor.prepare("Cap","","m",selected(edge),next)).toEqual(
      ready({type:"cap",target:{body:"body-a",edge:"0007"},new_face:"cap-face-1"}));
    expect(editor.prepare("CAP","","mm",selected(other),next)).toEqual(
      ready({type:"cap",target:{body:"body-b",edge:"0007"},new_face:"cap-face-2"}));
  });
  it("does not mint IDs from raw arguments, stale leases, face/body mode or foreign edges",()=>{
    const a=setup(),b=setup();
    let allocated=0;
    const next=()=>`cap-face-${++allocated}`;
    for(const intent of [selected(a.face),selected(b.edge),selected({...a.edge}),selected(a.edge,a.edge),
      {intent:"body" as const,picks:[a.edge]}])
      expect(a.editor.prepare("Cap","","m",intent,next).kind).toBe("rejected");
    expect(a.editor.prepare("Cap","Edge=0007 Face=injected","m",selected(a.edge),next).kind).toBe("rejected");
    a.retire();
    expect(a.editor.prepare("Cap","","m",selected(a.edge),next)).toEqual({kind:"rejected",reason:"staleSelection"});
    expect(allocated).toBe(0);
  });
  it("refuses missing, already-visible, malformed or allocator-staled face IDs",()=>{
    const {editor,edge,retire}=setup();
    expect(editor.prepare("Cap","","m",selected(edge)).kind).toBe("rejected");
    for(const id of ["","f9","\u0000bad","  padded  ","x".repeat(129)])
      expect(editor.prepare("Cap","","m",selected(edge),()=>id).kind).toBe("rejected");
    expect(editor.prepare("Cap","","m",selected(edge),()=>{retire();return "cap-face-new";}))
      .toEqual({kind:"rejected",reason:"staleSelection"});
  });
  it("rejects changed pick contents even if its original object was minted",()=>{
    const {viewport,a}=setup();
    const editor=bindExactSubobjectEditV2({
      ...viewport,
      resolve:(...args)=>{const p=viewport.resolve(...args);return p&&{...p};},
    },()=>lease);
    const mutable=editor.resolve(a!,"edge",1)! as {id:string};
    mutable.id="edge-2";
    expect(editor.prepare("Cap","","m",selected(mutable as ReturnType<typeof editor.resolve> & object),()=>"fresh"))
      .toEqual({kind:"rejected",reason:"foreignPick"});
  });
});

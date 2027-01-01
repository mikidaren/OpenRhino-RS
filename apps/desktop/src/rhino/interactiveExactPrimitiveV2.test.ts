import {describe, expect, it} from "vitest";
import {applyInteractivePoint,applyInteractiveTextInput,computeInteractivePreview,exactBoxHeightPreviewV2,commitDefaultPrimitive,startInteractiveSession} from "./interactive";
import {exactPrimitiveV2Command} from "../app/exactPrimitiveV2";
import {m2PreviewIds,m2PreviewPlan} from "../app/m2PreviewV2";

type Pt=[number,number,number];
const begin=(name:string, opts:Record<string,string>={}, owner=()=>true)=>
  startInteractiveSession(name,opts,[],null,undefined,undefined,false,owner);
const pick=(s:ReturnType<typeof begin>,p:Pt)=>applyInteractivePoint(s,p,"Default",[]);
const type=(s:ReturnType<typeof begin>,text:string)=>applyInteractiveTextInput(s,text,[99,99,99],"Default",[]);
const commandFor=(p:ReturnType<typeof exactBoxHeightPreviewV2>)=>p&&exactPrimitiveV2Command(p.intent,"body",p.frame);
const wire=(out:ReturnType<typeof pick>)=>commandFor(out.exactPrimitiveV2);
const hover=(s:ReturnType<typeof begin>,p:Pt)=>commandFor(exactBoxHeightPreviewV2(s,p));
describe("v2 exact primitive picker",()=>{
  it("uses the same integer millimetres for native Box hover, pick and typed submission",()=>{
    const corner=pick(begin("Box"),[0.15,-0.6,1.001]).session!;
    expect(corner.prompt).toBe("Other corner of base or length:");
    const entered=type(corner,"150mm 600 mm");
    expect(entered).toMatchObject({status:"continue",session:{prompt:"Height:",pickedPoints:[[0.15,-0.6,1.001],[0.3,0,1.001]]}});
    const cursor:Pt=[0.3,0,4.002];
    const command=wire(type(entered.session!,"3001mm"));
    expect(command).toEqual({type:"box_mm",id:"body",origin_mm:[150,-600,1001],size_mm:[150,600,3001]});
    expect(hover(entered.session!,cursor)).toEqual(command);
    expect(wire(pick(entered.session!,cursor))).toEqual(command);
    expect(hover(entered.session!,[0.3,0,-1])).toEqual({
      type:"box_mm",id:"body",origin_mm:[150,-600,-1000],size_mm:[150,600,2001],
    });
    const plan=m2PreviewPlan(command!)!;
    expect(plan.kind).toBe("body");
    expect(m2PreviewIds(plan,{upserted:["body"],removed:[]})).toEqual(["body"]);
    expect(m2PreviewIds(plan,{upserted:["other"],removed:[]})).toBeUndefined();
    const guides=computeInteractivePreview(entered.session!,cursor,[]);
    expect(guides).toMatchObject({meshes:[],dimensionLabel:expect.stringContaining("H ")});
  });
  it("supports a picked Center footprint and signed explicit whole-mm height",()=>{
    const base=pick(begin("Box",{Center:"Yes"}),[0.15,-0.6,1.001]).session!;
    const height=pick(base,[0.3,-0.8,1.001]).session!;
    expect(wire(type(height,"-3001.0MM"))).toEqual({
      type:"box_mm",id:"body",origin_mm:[0,-800,-2000],size_mm:[300,400,3001],
    });
    expect(wire(type(height,"3.001"))).toMatchObject({type:"box"});
  });
  it("never rounds, guesses mixed units, or falls back from a rejected whole-mm Box",()=>{
    const corner=pick(begin("Box"),[0,0,0]).session!;
    for(const bad of ["150mm 600","150.0000000000000000001mm 600mm","150mm 0mm","150mm 67108865mm"]){
      expect(type(corner,bad)).toMatchObject({status:"continue",session:{pickedPoints:[[0,0,0]]},logMessage:expect.stringContaining("whole")});
    }
    const offGrid=pick(begin("Box"),[0.0001,0,0]).session!;
    expect(type(offGrid,"150mm 600mm")).toMatchObject({status:"continue",logMessage:expect.stringContaining("whole")});
    const height=type(corner,"150mm, 600mm").session!;
    for (const invalid of [type(height,"0.1mm"),pick(height,[0.15,0.6,3.0011])]){
      expect(invalid).toMatchObject({status:"continue",logMessage:expect.stringContaining("whole")});
      expect(invalid.exactPrimitiveV2).toBeUndefined();
      expect(invalid.newMeshes).toBeUndefined();
    }
    const undone=type(height,"Undo").session!;
    const repicked=pick(undone,[0.15,0.6,0]).session!;
    expect(wire(type(repicked,"3.001"))).toMatchObject({type:"box"});
  });
  it("does not commit whole-mm text after the exact picker lease expires",()=>{
    let current=true;
    const first=pick(begin("Box",{},()=>current),[0,0,0]).session!;
    const height=pick(first,[0.15,0.6,0]).session!;
    current=false;
    expect(type(first,"150mm 600mm").status).toBe("cancel");
    const stale=type(height,"3001mm");
    expect(stale.status).toBe("cancel");
    expect(stale.exactPrimitiveV2).toBeUndefined();
    expect(stale.newMeshes).toBeUndefined();
  });
  it("preserves Box prompts, Center and a signed typed height",()=>{
    const center=pick(begin("Box",{Center:"Yes"}),[10,20,8]).session!;
    expect(center.prompt).toBe("Other corner of base:");
    const corner=pick(center,[12,23,8]).session!;
    expect(corner.prompt).toBe("Height:");
    const out=applyInteractiveTextInput(corner,"-2",[0,0,0],"Default",[]);
    expect(out.status).toBe("commit");
    expect(out.exactPrimitiveV2).toMatchObject({
      intent:{kind:"Box",anchor:"bottomCenter",width:4,depth:6,height:2},
      frame:{origin:{x:10,y:20,z:6}},
    });
    expect(out.newMeshes).toBeUndefined();
  });
  it.each([2.25,-2.25])("maps clicked and typed signed Box height %s to one exact intent",height=>{
    const base:[Pt,Pt]=[[1000,-2020,8],[1004,-2017,8]];
    const corners=()=>pick(pick(begin("Box"),base[0]).session!,base[1]).session!;
    const clicked=pick(corners(),[1004,-2017,8+height]);
    const typed=applyInteractiveTextInput(corners(),String(height),[999,222,123],"Default",[]);
    expect(typed).toEqual(clicked);
    expect(hover(corners(),[1004,-2017,8+height])).toEqual(wire(clicked));
    expect(hover(corners(),[1004,-2017,8])).toBeUndefined();
    expect(clicked).toMatchObject({status:"commit",session:null,exactPrimitiveV2:{
      intent:{kind:"Box",anchor:"bottomCenter",width:4,depth:3,height:2.25},
      frame:{origin:{x:1002,y:-2018.5,z:Math.min(8,8+height)}},
    }});
    expect(clicked.newMeshes).toBeUndefined();
  });
  it("refuses invalid Box corners, collapsed height and expired ownership without a mesh",()=>{
    let current=true;
    const first=pick(begin("Box",{},()=>current),[0,0,1]).session!;
    const raisedAttempt=pick(first,[4,3,2]);
    expect(raisedAttempt).toMatchObject({
      status:"continue",
      session:{pickedPoints:[[0,0,1]]},
      logMessage:expect.stringContaining("coplanar"),
    });
    const flat=pick(first,[4,3,1]).session!;
    expect(pick(flat,[4,3,1]).status).toBe("cancel");
    // Defense in depth: even a pre-populated non-coplanar session cancels at commit.
    const forcedNonCoplanar={...flat,pickedPoints:[[0,0,1],[4,3,2]] as [Pt,Pt]};
    expect(pick(forcedNonCoplanar,[4,3,3]).status).toBe("cancel");
    current=false;
    expect(hover(flat,[4,3,3])).toBeUndefined();
    const stale=pick(flat,[4,3,3]);
    expect(stale.status).toBe("cancel");
    expect(stale.exactPrimitiveV2).toBeUndefined();
    expect(stale.newMeshes).toBeUndefined();
  });
  it("retains an ordinary Box when the picker has no exact owner",()=>{
    const first=pick(startInteractiveSession("Box",{Center:"No"},[]),[1000,-2020,8]).session!;
    const corners=pick(first,[1004,-2017,8]).session!;
    expect(hover(corners,[1004,-2017,10.25])).toBeUndefined();
    expect(computeInteractivePreview(corners,[1004,-2017,10.25],[]).meshes).toHaveLength(1);
    const r=applyInteractiveTextInput(corners,"2.25",[0,0,0],"Default",[]);
    expect(r.status).toBe("commit");
    expect(r.newMeshes).toHaveLength(1);
    expect(r.exactPrimitiveV2).toBeUndefined();
  });
  it.each(["Cylinder","Cone"] as const)("returns %s from base/radius/height without a mesh",name=>{
    const radius=pick(begin(name),[4,6,8]).session!;
    const height=pick(radius,[7,10,8]).session!;
    const out=pick(height,[4,6,12]);
    expect(out.exactPrimitiveV2?.intent).toEqual({kind:name,radius:5,height:4});
    expect(out.exactPrimitiveV2?.frame.origin).toEqual({x:4,y:6,z:8});
    expect(out.newMeshes).toBeUndefined();
  });
  it("retains the picked cone base when the apex goes down",()=>{
    const r=pick(pick(begin("Cone"),[3,5,7]).session!,[6,5,7]).session!;
    expect(pick(r,[3,5,2]).exactPrimitiveV2).toMatchObject({
      intent:{height:5},frame:{origin:{x:3,y:5,z:7},normal:{x:0,y:0,z:-1}},
    });
  });
  it("uses the full 3D picked Sphere radius",()=>{
    const out=pick(pick(begin("sphere"),[3,5,7]).session!,[3,8,11]);
    expect(out.exactPrimitiveV2?.intent).toEqual({kind:"Sphere",radius:5});
    expect(out.newMeshes).toBeUndefined();
  });
  it("never promotes stale, degenerate or default picks to meshes",()=>{
    const invalid=pick(pick(begin("Sphere"),[0,0,0]).session!,[Infinity,0,0]);
    let current=true;
    const center=pick(begin("Sphere",{},()=>current),[0,0,0]).session!;
    current=false;
    const stale=pick(center,[1,0,0]);
    const blank=applyInteractiveTextInput(begin("Box"),"",[0,0,0],"Default",[]);
    for(const out of [invalid,stale,blank,commitDefaultPrimitive(begin("Box"),"Default")]){
      expect(out.status).toBe("cancel");expect(out.newMeshes).toBeUndefined();expect(out.exactPrimitiveV2).toBeUndefined();
    }
    const ordinary=pick(pick(startInteractiveSession("Sphere",{},[]),[0,0,0]).session!,[1,0,0]);
    expect(ordinary.newMeshes).toHaveLength(1);
  });
  it("supports single-number L -> W -> H flow, Enter for square/cube, and rejects collinear corner 2 without vanishing",()=>{
    const first=pick(begin("Box"),[30,0,0]).session!;
    // Collinear corner 2 stays on step 1 instead of advancing to Height and aborting on click 3.
    const collinear=pick(first,[35,0,0]);
    expect(collinear.status).toBe("continue");
    expect(collinear.session?.stepIndex).toBe(1);

    // Single-number flow: L=5 -> W=5 -> H=5 commits a 5x5x5 exact Box.
    const afterL=type(first,"5");
    expect(afterL.status).toBe("continue");
    expect(afterL.session?.stepIndex).toBe(1);
    expect(afterL.session?.prompt).toContain("Width of base");

    // Undo clears pending length without removing corner 1.
    const undone=type(afterL.session!,"u");
    expect(undone.status).toBe("continue");
    expect(undone.session?.pickedPoints).toEqual([[30,0,0]]);
    expect(undone.session?.options.__boxLength).toBeUndefined();

    const afterL2=type(undone.session!,"5").session!;
    const afterW=type(afterL2,"5").session!;
    expect(afterW.prompt).toBe("Height:");
    const box5=type(afterW,"5");
    expect(box5.status).toBe("commit");
    expect(box5.exactPrimitiveV2).toMatchObject({
      intent:{kind:"Box",anchor:"bottomCenter",width:5,depth:5,height:5},
      frame:{origin:{x:32.5,y:2.5,z:0}},
    });

    // Enter at Width uses square base; Enter at Height uses cube height (= width).
    const sqBase=type(afterL2,"").session!;
    expect(sqBase.pickedPoints[1]).toEqual([35,5,0]);
    const cube=type(sqBase,"");
    expect(cube.status).toBe("commit");
    expect(cube.exactPrimitiveV2).toMatchObject({
      intent:{kind:"Box",anchor:"bottomCenter",width:5,depth:5,height:5},
    });
  });
});

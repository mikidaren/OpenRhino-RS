import {describe, expect, it} from "vitest";
import {applyInteractivePoint,applyInteractiveTextInput,commitDefaultPrimitive,startInteractiveSession} from "./interactive";

type Pt=[number,number,number];
const begin=(name:string, opts:Record<string,string>={}, owner=()=>true)=>
  startInteractiveSession(name,opts,[],null,undefined,undefined,false,owner);
const pick=(s:ReturnType<typeof begin>,p:Pt)=>applyInteractivePoint(s,p,"Default",[]);
describe("v2 exact primitive picker",()=>{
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
});

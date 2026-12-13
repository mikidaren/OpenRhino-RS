import { describe,expect,it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { createSubDBoxCage } from "../core/geometry/subd";
import { stageNativeSubDEdit } from "./nativeSubDEdit";

const picks=(meshId:string)=>[[6,5],[7,4],[5,4],[6,7]].map(([a,b])=>({
  meshId,controlComponent:{kind:"edge" as const,vertices:[a!,b!] as [number,number]},
}));
function setup() {
  const cage=createSubDBoxCage();
  cage.faces=cage.faces.slice(1,-1);
  return new Map([["a",cage],["b",cage]]);
}
const options=(raw:string)=>resolveCommandInput(raw)!.options;

describe("Fill command mode routing",()=>{
  it("uses Triangulated for named, positional and explicit FaceType despite catalog defaults",async()=>{
    for(const input of ["Fill Mode=Triangulated","Fill triangulated","Fill FaceType=Triangulated","Fill facetype=trIangulated"]){
      const source=setup();
      const result=await stageNativeSubDEdit("Fill",options(input),picks("a"),source);
      if(!result.ok) throw Error(result.message);
      expect(result.changed).toBe(2);
      expect(result.nextCages.get("a")!.faces.slice(4).map(f=>f.length)).toEqual([3,3]);
      expect(result.nextCages.get("b")).toBe(source.get("b"));
      expect(source.get("a")!.faces).toHaveLength(4);
    }
  });
  it("adds one shared center only for explicit TriangleFan on one object",async()=>{
    for(const input of ["Fill Mode=TriangleFan","Fill TriangleFan","Fill FaceType=trianglefan"]){
      const source=setup(), mode=options(input);
      const result=await stageNativeSubDEdit("Fill",mode,picks("a"),source);
      if(!result.ok) throw Error(result.message);
      expect(result.changed).toBe(4);
      const cage=result.nextCages.get("a")!;
      expect(cage.vertices).toHaveLength(9);
      expect(cage.faces.slice(4).every(f=>f.length===3 && f.includes(8))).toBe(true);
      expect(result.nextCages.get("b")).toBe(source.get("b"));
      expect((await stageNativeSubDEdit("Fill",mode,[...picks("a"),...picks("b")],source)).ok).toBe(false);
      expect(source.get("a")!.vertices).toHaveLength(8);
    }
  });
  it("does not substitute a triangulation for a U-shaped rim without a fan center",async()=>{
    const p=[[0,0],[4,0],[4,4],[3,4],[3,1],[1,1],[1,4],[0,4]] as const;
    const cage=createSubDBoxCage();
    cage.vertices=[0,1].flatMap(z=>p.map(([x,y]):[number,number,number]=>[x,y,z]));
    cage.faces=p.map((_,i)=>[i,(i+1)%8,(i+1)%8+8,i+8]);
    const edges=p.map((_,i)=>({meshId:"a",controlComponent:{
      kind:"edge" as const,vertices:[i+8,(i+1)%8+8] as [number,number],
    }}));
    const source=new Map([["a",cage]]), before=JSON.stringify(cage);
    await expect(stageNativeSubDEdit("Fill",options("Fill Mode=TriangleFan"),edges,source))
      .rejects.toThrow(/clear view/);
    expect(JSON.stringify(cage)).toBe(before);
  });
  it("preserves bare and explicit SingleFace",async()=>{
    for(const input of ["Fill","Fill SingleFace","Fill Mode=SingleFace","Fill FaceType=SingleFace"]){
      const result=await stageNativeSubDEdit("Fill",options(input),picks("a"),setup());
      if(!result.ok) throw Error(result.message);
      expect(result.changed).toBe(1);
      expect(result.nextCages.get("a")!.faces[4]).toHaveLength(4);
    }
  });
  it("refuses unsupported, ambiguous, partial and multiple-loop requests without publishing",async()=>{
    const source=setup(),before=JSON.stringify([...source]);
    for(const raw of ["Fill Automatic","Fill TriangleFan Segments=1","Fill Mode=","Fill FaceType=Unknown",
      "Fill Mode=SingleFace FaceType=Triangulated","Fill Mode=Triangulated Segments=2"]){
      expect((await stageNativeSubDEdit("Fill",options(raw),picks("a"),source)).ok).toBe(false);
    }
    const mode=options("Fill Mode=Triangulated");
    expect((await stageNativeSubDEdit("Fill",mode,[...picks("a"),...picks("b")],source)).ok).toBe(false);
    expect((await stageNativeSubDEdit("Fill",mode,[],source)).ok).toBe(false);
    await expect(stageNativeSubDEdit("Fill",mode,picks("a").slice(1),source)).rejects.toThrow();
    expect(JSON.stringify([...source])).toBe(before);
  });
});

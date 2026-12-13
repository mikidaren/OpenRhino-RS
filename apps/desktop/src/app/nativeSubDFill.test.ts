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
    for(const raw of ["Fill Automatic","Fill TriangleFan","Fill Mode=","Fill FaceType=Unknown",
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

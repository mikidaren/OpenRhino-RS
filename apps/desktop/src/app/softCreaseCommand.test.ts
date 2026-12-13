import { describe, expect, it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { createSubDBoxCage } from "../core/geometry/subd";
import { isNativeSubDEdit, softCreaseInput, softCreasePercent, stageNativeSubDEdit } from "./nativeSubDEdit";

const pick = (meshId:string) => ({meshId,controlComponent:{kind:"edge" as const,vertices:[0,1] as [number,number]}});
describe("native soft crease command",()=>{
  it("resolves both command names without any default hard or soft value",()=>{
    for(const name of ["CreaseSubDEdge","SubDCrease"]){
      const cmd = resolveCommandInput(name)!;
      expect(cmd.spec.name).toBe("CreaseSubDEdge");
      expect(isNativeSubDEdit(cmd.spec.name)).toBe(true);
      expect(softCreaseInput(cmd.options)).toBe("");
      for(const args of ["12.5","Weight=12.5%","ConstantWeight=12.5"]){
        expect(softCreaseInput(resolveCommandInput(name+" "+args)!.options)).toBe("12.5");
      }
    }
  });
  it("never guesses an amount or silently accepts unsupported options",async()=>{
    for(const raw of [""," ","12px","-1","101","0x10","50 80"]) expect(softCreasePercent(raw)).toBeNull();
    expect(softCreasePercent("0")).toBe(0);
    expect(softCreasePercent("100")).toBe(100);
    expect(()=>softCreaseInput({Weight:"50",CreaseAll:"yes"})).toThrow();
    expect((await stageNativeSubDEdit("CreaseSubDEdge",{},[pick("a")],new Map())).ok).toBe(false);
  });
  it("stages multiple cages without publishing and rejects stale picks",async()=>{
    const source=new Map([["a",createSubDBoxCage()],["b",createSubDBoxCage()]]);
    const edit=await stageNativeSubDEdit("CreaseSubDEdge",{Weight:"50"},[pick("a"),pick("b")],source);
    if(!edit.ok) throw Error(edit.message);
    expect(edit.changed).toBe(2);
    for(const id of source.keys()){
      expect(edit.nextCages.get(id)?.softCreases).toEqual([[0,1,2,2]]);
      expect(edit.nextCages.get(id)?.creases).toBeUndefined();
      expect(source.get(id)?.softCreases).toBeUndefined();
    }
    await expect(stageNativeSubDEdit("SubDCrease",{Weight:"30"},[pick("a"),pick("missing")],source)).rejects.toThrow();
  });
});

import { describe, expect, it } from "vitest";
import { planRetainedDxfLines } from "./retainedDxfLines";
import { retainedReferenceBounds, selectRetainedLinePlacement } from "./retainedDxfLineGraph";
import { cadDocumentToScene, parseDxfText } from "./tomoCad";
type Row=(string|number)[];
const line=(x:number,y:number,u:number,v:number,z=0,layer="0"):Row =>
  [0,"LINE",8,layer,10,x,20,y,30,z,11,u,21,v,31,z];
const put=(name:string,x:number,y:number,z:number,layer="0",a=0,s=[1,1,1]):Row =>
  [0,"INSERT",2,name,8,layer,10,x,20,y,30,z,41,s[0],42,s[1],43,s[2],50,a];
const block=(name:string,members:Row,base=[0,0,0]):Row =>
  [0,"BLOCK",2,name,70,0,10,base[0],20,base[1],30,base[2],...members,0,"ENDBLK"];
const layer=(name:string,aci=7,flags=0):Row => [0,"LAYER",2,name,70,flags,62,aci,6,"CONTINUOUS"];
function source(blocks:Row,entities:Row,layers:Row=[],units=6) {
  return [0,"SECTION",2,"HEADER",9,"$ACADVER",1,"AC1032",9,"$INSUNITS",70,units,0,"ENDSEC",
    0,"SECTION",2,"TABLES",0,"TABLE",2,"LAYER",70,4,...layer("0"),...layers,0,"ENDTAB",0,"ENDSEC",
    0,"SECTION",2,"BLOCKS",...blocks,0,"ENDSEC",0,"SECTION",2,"ENTITIES",...entities,0,"ENDSEC",0,"EOF",""].join("\n");
}
describe("retained DXF line reference proof",()=>{
  it("keeps over-limit repeated blocks as bounded instances, with editable neighbors in the legacy candidate",()=>{
    const insertions:Row=[];
    for(let i=0;i<40_000;i++) insertions.push(...put("Desk",i%200,Math.floor(i/200),2,"Furniture"));
    const drawing=source(block("Desk",[...line(0,0,1,0),...line(1,0,1,1),...line(1,1,0,1)]),
      [...line(-1,-1,-2,-2),...insertions],layer("Furniture"));
    expect(()=>cadDocumentToScene(parseDxfText(drawing))).toThrow("CAD_INSERT_BUDGET_EXCEEDED");
    const {reference,remainder,report}=planRetainedDxfLines(drawing);
    expect(report).toMatchObject({retainedPlacements:40_000,retainedDefinitions:1,legacyRootRecords:1,legacyInsertRecords:0,readOnly:true});
    expect(report.packedStructureBytesBeforePrune).toBeLessThan(3_210_000);
    expect(reference!.definitions[0].strokes).toHaveLength(3);
    expect(cadDocumentToScene(remainder).curves).toHaveLength(1);
    expect(retainedReferenceBounds(reference!)).toEqual({min:[0,0,2],max:[200,200,2]});
    const serialized=JSON.stringify(reference), restored=JSON.parse(serialized);
    expect(selectRetainedLinePlacement(restored,40_000)?.bounds).toEqual({min:[199,199,2],max:[200,200,2]});
    expect(JSON.stringify(restored)).toBe(serialized);
    expect(Object.isFrozen(reference!.definitions[0].strokes[0].xy)).toBe(true);
    expect(selectRetainedLinePlacement(reference!,0)).toBeNull();
    expect(selectRetainedLinePlacement(reference!,NaN)).toBeNull();
  });
  it("keeps mirrored, rotated nested occurrences independent, including base Z",()=>{
    const drawing=source([...block("Leaf",line(1,2,3,2,3),[1,2,3]),
      ...block("Parent",put("Leaf",11,11,7,"0",90,[2,-1,1]),[7,8,2])],
    [...put("Parent",10,20,30,"Frame",90,[-1,2,3]),...put("Parent",100,20,30,"Frame",90,[-1,2,3])],layer("Frame"));
    const ref=planRetainedDxfLines(drawing).reference!;
    expect(ref.definitions).toHaveLength(2);
    const first=selectRetainedLinePlacement(ref,0)!, second=selectRetainedLinePlacement(ref,1)!;
    expect(first.definition).toBe(second.definition);
    expect(first.readOnly).toBe(true);
    expect(first.bounds.min[0]).toBeCloseTo(-4);
    expect(first.bounds.max[0]).toBeCloseTo(4);
    expect(first.bounds.min[1]).toBeCloseTo(16);
    expect(first.bounds.max[2]).toBe(45);
    expect(second.bounds.min[0]).toBeCloseTo(86);
    expect(ref.definitions[0].strokes[0].xy).toEqual([0,0,2,0]);
  });
  it("filters leaf layers and respects hidden and frozen ancestor placements",()=>{
    const def=block("window",[...line(0,0,1,0),...line(10,0,11,0,0,"GLASS")]);
    const roots=[...put("window",0,0,0,"Outline"),...put("window",100,0,0,"OFF"),...put("window",200,0,0,"Frozen")];
    const ref=planRetainedDxfLines(source(def,roots,[...layer("GLASS",3),...layer("Outline"),...layer("OFF",-7),...layer("Frozen",7,1)]),
      {includeLayers:["GLASS"]}).reference!;
    expect(ref.placements.map(p=>p.sourceOrdinal)).toEqual([0,1,2]);
    expect(retainedReferenceBounds(ref)).toEqual({min:[10,0,0],max:[11,0,0]});
    expect(retainedReferenceBounds(ref,1)).toBeNull();
    expect(retainedReferenceBounds(ref,2)).toBeNull();
  });
  it("keeps mixed and array inserts whole in the regular candidate and reports paper space",()=>{
    const loop=[0,"LWPOLYLINE",8,"0",90,3,70,1,38,3,10,0,20,0,10,1,20,0,10,0,20,1];
    const drawing=source([...block("Safe",loop,[0,0,3]),...block("Mixed",[...line(0,0,1,0),
      0,"CIRCLE",8,"0",10,3,20,0,30,0,40,1]),...block("Parent",put("Mixed",0,0,0))],
    [...put("Safe",40,0,15),...put("Parent",50,0,0),...put("Safe",60,0,0),70,2,44,4,...put("Safe",100,0,0),67,1]);
    const {reference,remainder,report}=planRetainedDxfLines(drawing);
    expect(report).toMatchObject({retainedPlacements:1,legacyRootRecords:2,legacyInsertRecords:2,paperRecords:1,
      rawNonLineOrUncertified:{CIRCLE:1,INSERT:1}});
    expect(reference!.definitions[0].strokes[0]).toMatchObject({closed:true,xy:[0,0,1,0,0,1]});
    expect(retainedReferenceBounds(reference!)).toEqual({min:[40,0,15],max:[41,1,15]});
    expect(remainder.entities.map(e=>[e.kind,e.blockName])).toEqual([["INSERT","Parent"],["INSERT","Safe"]]);
  });
  it("does not guess scale or independently recenter a mixed import",()=>{
    const drawing=source(block("A",line(0,0,1000,0)),put("A",40000,0,0),[],0);
    expect(planRetainedDxfLines(drawing).report.unhandled).toBe("units-unconfirmed");
    const confirmed=planRetainedDxfLines(drawing,{unitScaleOverride:.001});
    expect(retainedReferenceBounds(confirmed.reference!)).toEqual({min:[40,0,0],max:[41,0,0]});
    expect(planRetainedDxfLines(drawing,{unitScaleOverride:.001,centerToOrigin:true}).report.unhandled).toBe("shared-origin-required");
  });
});

import { describe, expect, it } from "vitest";
import { controlEdgeFraction, emptyStrip, extendStrip } from "../rhino/knifeStripSession";
import { knifeSubDStrip } from "../core/geometry/subdKnifeStrip";
import { resolveCommandInput } from "../rhino/commands";
import type { SubObjectSelection } from "../types/blueprint";
import type { SubDCage } from "../core/geometry/subd";

const source:SubDCage={
  vertices:[[0,0,0],[4,0,0],[0,2,0],[4,2,0],[0,4,0],[4,4,0]],
  faces:[[0,1,3,2],[2,3,5,4]],smooth:true,level:2,
  color:[130,140,150],layer:"Default",name:"Knife",
};
const pick=(a:number,b:number,t:number):SubObjectSelection=>({
  kind:"edge",meshId:"roof",controlComponent:{kind:"edge",vertices:[a,b]},
  controlEdgeParameter:t,normal:[0,0,1],centroid:[0,0,0],area:0,vertexIndices:[],triangleIndices:[],
});

describe("Knife · explicit viewport strip",()=>{
  it("corrects the perspective divide and rejects corners/behind-camera hits",()=>{
    expect(controlEdgeFraction(.375,1,1)).toBe(.375);
    expect(controlEdgeFraction(.5,2,6)).toBe(.25);
    expect(controlEdgeFraction(.5,6,2)).toBe(.75);
    for(const s of [0,1,-1,NaN]) expect(controlEdgeFraction(s,1,1)).toBeUndefined();
    expect(controlEdgeFraction(.3,-2,1)).toBeUndefined();
  });
  it("resolves the actual clicked strip, not an entire plane, and stages without changing source",()=>{
    const first=extendStrip("roof",source,emptyStrip(),pick(0,1,.25),knifeSubDStrip);
    expect(first.cut).toBeUndefined();
    const second=extendStrip("roof",source,first,pick(3,2,.5),knifeSubDStrip);
    expect(second.faces).toEqual([0]);
    const third=extendStrip("roof",source,second,pick(4,5,.75),knifeSubDStrip);
    expect(third.faces).toEqual([0,1]);
    expect(third.cut?.cage.vertices.slice(6)).toEqual([[1,0,0],[2,2,0],[3,4,0]]);
    expect(third.cut?.cage.smooth).toBe(true);
    expect(second.faces).toEqual([0]);
    expect(source.faces).toHaveLength(2);
  });
  it("never guesses crossings on invalid, skipped, adjacent or foreign picks",()=>{
    const first=extendStrip("roof",source,emptyStrip(),pick(0,1,.25),knifeSubDStrip);
    for(const p of [null,pick(1,3,.25),pick(4,5,.5),pick(2,3,0),
        {...pick(2,3,.5),meshId:"other"},{...pick(2,3,.5),controlEdgeParameter:undefined}]) {
      expect(()=>extendStrip("roof",source,first,p,knifeSubDStrip)).toThrow();
    }
    expect(first.hits).toHaveLength(1);
    expect(first.cut).toBeUndefined();
  });
  it("does not supply implicit plane-trim parameters through either command name",()=>{
    for(const name of ["Knife","SubDKnife"]) {
      const cmd=resolveCommandInput(name)!;
      expect(cmd.spec.name).toBe("Knife");
      expect(cmd.options).toEqual({});
      expect(resolveCommandInput(name+" KeepNegative=true")!.hasExplicitArgs).toBe(true);
    }
  });
});

import { describe, expect, it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { revolveFields } from "../rhino/useRevolveSubD";

describe("Revolve Output=SubD command", () => {
  it("retains the legacy Surface default, while bare SubD requests two viewport picks", () => {
    const previous=resolveCommandInput("Rev Angle=120 Axis=1,2,3 Center=4,5,6")!;
    expect(previous.options).toMatchObject({Output:"Surface",Angle:"120",Axis:"1,2,3",Center:"4,5,6"});
    const subd=resolveCommandInput("Rev output=subd")!;
    expect(subd.spec.name).toBe("Revolve");
    expect(subd.options.Output).toBe("subd");
    expect(revolveFields(subd.rawArgs).points).toEqual([]);
  });
  it("distinguishes endpoint from direction and accepts a start followed by viewport input",()=>{
    const fields=revolveFields("Output=SubD AxisStart=1,2,3 AxisEnd=2,4,6 Angle=-90 StartAngle=10 SegmentCount=7");
    expect(fields).toEqual({points:[[1,2,3],[2,4,6]],angle:"-90",startAngle:"10",segmentCount:"7"});
    expect(revolveFields("Output=SubD Center=1,2,3 Axis=1,2,3 FullCircle=Yes").points).toEqual(fields.points);
    expect(revolveFields("Output=SubD AxisStart=1,2,3").points).toEqual([[1,2,3]]);
  });
  it("rejects ambiguous mixed or invalid inputs without making up defaults",()=>{
    for (const raw of ["AxisEnd=1,2,3","AxisStart=0,foo,1","Axis=0,0,1","Center=1,0,0 Axis=0,0,1 AxisStart=0,0,0",
      "FullCircle=Yes Angle=90","Angle=90 Angle=180","DeleteInput=Yes","Output=Surface","AxisStart=0,0,1,2"]) {
      expect(()=>revolveFields("Output=SubD "+raw)).toThrow();
    }
  });
});

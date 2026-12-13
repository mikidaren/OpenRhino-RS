import { describe, expect, it } from "vitest";
import { resolveCommandInput } from "../../rhino/commands";
import { parseSubDOffset } from "./subdOffsetCommand";

describe("OffsetSubD explicit command", () => {
  it("handles alias, signed display units and both sides", () => {
    const parsed = resolveCommandInput("SubDOffset distance=-250 OFFSET=ControlPoints BothSides=Yes Solid=No")!;
    expect(parsed.spec.name).toBe("OffsetSubD");
    expect(parseSubDOffset(parsed.rawArgs,"mm")).toEqual({
      offset:"ControlPoints", distance:-0.25, bothSides:true, solid:false,
    });
    expect(parseSubDOffset("Offset=ControlPoints Distance=5cm","m").distance).toBe(.05);
  });

  it("never assumes a catalog default or silently discards an unsupported option", () => {
    const command = resolveCommandInput("OffsetSubD")!;
    expect(command.spec.interactive).toBe(false);
    const valid = "Offset=ControlPoints Distance=2";
    for (const input of [command.rawArgs, "Distance=1", "Offset=ControlPoints", "Offset=SurfacePoints Distance=2",
      valid+" Solid=Yes",valid+" BothSides=1",valid+" Distance=3",valid+" extra",valid+" Unknown=1",
      "Offset=ControlPoints Distance=NaN","Offset=ControlPoints Distance=0"]) {
      expect(()=>parseSubDOffset(input,"m")).toThrow(/Offset=ControlPoints/);
    }
  });
});

import { describe, expect, it } from "vitest";
import { resolveCommandInput } from "../rhino/commands";
import { namedTranslation } from "../rhino/namedTranslation";

function parse(text:string) {
  return namedTranslation(resolveCommandInput(text)!.rawArgs);
}

describe("explicit Move/Copy deltas in script metres", () => {
  for (const cmd of ["Move","Copy"]) {
    it(cmd+" accepts named lengths without catalog defaults shadowing aliases", () => {
      for (const alias of ["delta","Offset","Vector","STEP"]) {
        expect(parse(cmd+" "+alias+"=600mm,0,0")).toEqual([.6,0,0]);
        expect(parse(cmd+" "+alias+" = -60 cm, 0.5m, 1e-3")).toEqual([-.6,.5,.001]);
        expect(parse(cmd+" "+alias+"=10,2,5")).toEqual([10,2,5]);
        const imperial = parse(cmd+" "+alias+"=1ft,-12in,0")!;
        expect(imperial[0]).toBeCloseTo(.3048);
        expect(imperial[1]).toBeCloseTo(-.3048);
      }
      expect(parse(cmd+" 0,0,10")).toBeUndefined();
    });
    it(cmd+" stops malformed named input", () => {
      for (const arg of ["Delta=","Delta=1,2","Vector=1mm,,0","Step=1,2,3,4","Offset=0,0,7x","Delta=1e999,0,0",
        "Delta=600mm,0,0 Delta=3,4,5","Offset=600,0,0 Step=3,4,5","Dleta=1,0,0"]) {
        expect(parse(cmd+" "+arg)).toBeNull();
      }
    });
  }
});

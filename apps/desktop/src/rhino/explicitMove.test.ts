import { expect, it } from "vitest";
import { resolveCommandInput } from "./commands";
import { explicitMoveTranslation } from "./namedTranslation";

it("parses explicit Rhino Move without using the catalog's 10 m default", () => {
  const parse = (args: string) => explicitMoveTranslation(resolveCommandInput("Move " + args)!.rawArgs);
  for (const raw of ["bananas", "12abc", "1,2", "1,2,3,4", "1,2,3 trailing", "Delta=1e999,0,0", "From=1,2,3", ""]) {
    expect(parse(raw), raw).toBeNull();
  }
  expect(parse("2")).toEqual([2, 0, 0]);
  expect(parse("-1250mm")).toEqual([-1.25, 0, 0]);
  expect(parse("(1,2,3)")).toEqual([1, 2, 3]);
  expect(parse("1m,-200 cm,3000mm")).toEqual([1,-2,3]);
  expect(parse("Offset=1m,-200 cm,3000mm")).toEqual([1,-2,3]);
});

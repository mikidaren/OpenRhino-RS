import { expect, it } from "vitest";
import { exactStepSchemaV2 } from "./exactStepSchemaV2";

it.each([["","ap242"],[" Schema=AP214 ","ap214"],["schema=ap242","ap242"]])(
  "accepts only a supported native STEP schema: %s", (input,expected)=>{
    expect(exactStepSchemaV2(input)).toBe(expected);
  });
it.each(["AP214","Schema=AP203","Schema=AP214 Schema=AP242","Schema=AP242 Extra=true"])(
  "does not silently export a different profile: %s", input=>{
    expect(exactStepSchemaV2(input)).toBeUndefined();
  });

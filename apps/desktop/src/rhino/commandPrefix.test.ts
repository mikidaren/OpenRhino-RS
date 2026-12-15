import { expect, it } from "vitest";
import { suggestCommands, resolveCommandInput } from "./commands";

it("offers the ordinary shortlist for prefixed command names without executing them", () => {
  for (const prefix of ["_mov", "__MOV", "-mov", "_-mov", "-_mov"]) {
    expect(suggestCommands(prefix, 8)).toEqual(suggestCommands("mov", 8));
    expect(resolveCommandInput(prefix)).toBeNull();
  }
  expect(resolveCommandInput("_Move")?.spec.name).toBe("Move");
  expect(resolveCommandInput("-Move")).toBeNull();
});
it("does not promote punctuation, macro separators, signed numbers or partial arguments", () => {
  for (const raw of ["_", "-", "_-", "-10", "!", "!_mov", "_mov;", "_mov 3"])
    expect(suggestCommands(raw, 8)).toEqual([]);
  expect(suggestCommands("_mov", 1, {MOV: "Copy"})[0]?.name).toBe("Copy");
  expect(suggestCommands("-mov", 1, {"-mov": "Rotate"})[0]?.name).toBe("Rotate");
});

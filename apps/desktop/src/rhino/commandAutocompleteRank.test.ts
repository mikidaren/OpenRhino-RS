import { describe, expect, it } from "vitest";
import { findCommandSpec, resolveCommandInput, suggestCommands } from "./commands";
import { parseRhinoMacro } from "./macroRunner";
import {
  EMPTY_COMMAND_USAGE,
  rankSuggestedCommands,
  recordCommandUsage,
  resolveFastAutocompleteCommand,
} from "./commandAutocompleteRank";

describe("commandAutocompleteRank", () => {
  it("preserves the command chosen at the bar when its catalog name is a custom alias", () => {
    const aliases = { Move: "Copy" };
    const move = findCommandSpec("Move")!;
    const execute = (raw: string, picked?: typeof move) => {
      const ranked = rankSuggestedCommands(raw, suggestCommands(raw, 12, aliases), EMPTY_COMMAND_USAGE, aliases);
      const invocation = resolveFastAutocompleteCommand(raw, ranked, aliases, undefined, picked);
      return parseRhinoMacro(invocation).map(part => resolveCommandInput(part, aliases)?.spec.name);
    };
    expect.soft(execute("M")).toEqual(["Move"]);
    expect.soft(execute("mov")).toEqual(["Move"]);
    expect.soft(execute("mov", move)).toEqual(["Move"]);
    expect.soft(execute("Move", move)).toEqual(["Move"]);
    expect.soft(execute("Move")).toEqual(["Copy"]);
    expect.soft(execute("_Move")).toEqual(["Copy"]);
    const more = { ...aliases, M: "Copy", UserMove: "Move" };
    expect(resolveFastAutocompleteCommand("mov", [], more, undefined, move)).toBe("UserMove");
    const noToken = { ...aliases, M: "Copy", "X;Delete": "Move" };
    expect(resolveFastAutocompleteCommand("mov", [], noToken, undefined, move)).toBe("");
    expect(resolveFastAutocompleteCommand("ZSA", [], aliases)).toBe("ZSA");
    expect(resolveFastAutocompleteCommand("Move 1,0,0", [], aliases)).toBe("Move 1,0,0");
  });

  it("fast-resolves common 2- and 3-letter prefixes to the top ranked command", () => {
    const cases: Array<[string, string]> = [
      ["ro", "Rotate"],
      ["rot", "Rotate"],
      ["ext", "ExtrudeCrv"],
      ["fil", "Fillet"],
      ["off", "Offset"],
      ["bo", "Box"],
      ["sp", "Split"],
      ["sph", "Sphere"],
      ["cy", "Cylinder"],
    ];
    for (const [prefix, expected] of cases) {
      const ranked = rankSuggestedCommands(prefix, suggestCommands(prefix, 12), EMPTY_COMMAND_USAGE);
      expect(resolveFastAutocompleteCommand(prefix, ranked), prefix).toBe(expected);
    }
  });

  it("promotes the last used command for 2- and 3-letter non-alias prefixes", () => {
    let usage = recordCommandUsage("Scale2D", EMPTY_COMMAND_USAGE);
    let scaRanked = rankSuggestedCommands("sca", suggestCommands("sca", 12), usage);
    expect(scaRanked[0]?.name).toBe("Scale2D");
    expect(resolveFastAutocompleteCommand("sca", scaRanked)).toBe("Scale2D");

    usage = recordCommandUsage("Scale1D", usage);
    scaRanked = rankSuggestedCommands("sca", suggestCommands("sca", 12), usage);
    expect(scaRanked[0]?.name).toBe("Scale1D");
    expect(resolveFastAutocompleteCommand("sca", scaRanked)).toBe("Scale1D");

    usage = recordCommandUsage("ArrayPolar", usage);
    const arRanked = rankSuggestedCommands("ar", suggestCommands("ar", 12), usage);
    expect(arRanked[0]?.name).toBe("ArrayPolar");
    expect(resolveFastAutocompleteCommand("ar", arRanked)).toBe("ArrayPolar");
  });

  it("never hijacks exact aliases, zoom scopes, decorated prefixes, or unknown tokens", () => {
    const rankedMov = rankSuggestedCommands("M", suggestCommands("M", 8), EMPTY_COMMAND_USAGE);
    expect(resolveFastAutocompleteCommand("M", rankedMov)).toBe("Move");
    expect(resolveFastAutocompleteCommand("L", suggestCommands("L", 8))).toBe("Line");
    expect(resolveFastAutocompleteCommand("ex", suggestCommands("ex", 8))).toBe("Explode");
    expect(resolveFastAutocompleteCommand("ZSA", suggestCommands("ZSA", 8))).toBe("ZSA");
    expect(resolveFastAutocompleteCommand("ZS", suggestCommands("ZS", 8))).toBe("ZS");
    expect(resolveFastAutocompleteCommand("SC1", suggestCommands("SC1", 8))).toBe("Scale1D");
    const custom = { mym: "Mirror" };
    expect(resolveFastAutocompleteCommand("mym", suggestCommands("mym", 8, custom), custom)).toBe("Mirror");
    expect(resolveFastAutocompleteCommand("-mov", suggestCommands("-mov", 8))).toBe("-mov");
    expect(resolveFastAutocompleteCommand("_mov", suggestCommands("_mov", 8))).toBe("_mov");
    expect(resolveFastAutocompleteCommand("xyzabc", suggestCommands("xyzabc", 8))).toBe("xyzabc");
  });
});

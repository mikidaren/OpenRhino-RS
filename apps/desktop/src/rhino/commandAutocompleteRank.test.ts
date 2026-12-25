import { describe, expect, it } from "vitest";
import { suggestCommands } from "./commands";
import {
  EMPTY_COMMAND_USAGE,
  rankSuggestedCommands,
  recordCommandUsage,
  resolveFastAutocompleteCommand,
} from "./commandAutocompleteRank";

describe("commandAutocompleteRank", () => {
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

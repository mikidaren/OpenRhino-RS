import { describe, expect, it } from "vitest";
import { isExactJsonCommandDraft, normalizePastedCommandText, sanitizeCommandLine } from "../rhino/commandInputSanitize";
import { commandPhysicalText } from "../rhino/commandPhysicalKeys";

describe("exact geometry literal command input", () => {
  it.each(["Loft", "_ExtrudeCrv"])("preserves nested JSON and quoted data for %s", command => {
    const text = command + ' {"bodyId":"屋面;A","sections":[{"knots":[0,0,1,1]}]}';
    expect(isExactJsonCommandDraft(text)).toBe(true);
    expect(sanitizeCommandLine(text)).toBe(text);
  });
  it("keeps a formatted JSON paste as one command, preserving literal semicolons", () => {
    const before = 'Loft {\r\n\t"bodyId": "Roof; A",\r\n"sections":[\r\n]\r\n}';
    const after = normalizePastedCommandText(before);
    expect(JSON.parse(after.slice(5))).toEqual({ bodyId: "Roof; A", sections: [] });
    expect(after).not.toContain("; \"sections\"");
    expect(normalizePastedCommandText('{\n"sections":[]\n}', "Loft ")).toBe('{ "sections":[] }');
    expect(normalizePastedCommandText('Loft {"bodyId":"invalid\nname"}')).toBe("");
  });
  it("does not change ordinary commands or silently drop trailing invalid input", () => {
    expect(sanitizeCommandLine("Line [1,2]")).toBe("Line 1,2");
    expect(normalizePastedCommandText("Line\nBox")).toBe("Line; Box");
    const trailing = 'Loft {"sections":[]};Delete';
    expect(sanitizeCommandLine(trailing)).toBe(trailing);
    expect(() => JSON.parse(sanitizeCommandLine(trailing).slice(5))).toThrow();
  });
  it("preserves Windows bracket keys only inside an explicit JSON draft", () => {
    expect(commandPhysicalText({key:"{",code:"BracketLeft"},"Loft ")).toBe("{");
    expect(commandPhysicalText({key:"Process",code:"BracketLeft",shiftKey:true},"ExtrudeCrv ")).toBe("{");
    expect(commandPhysicalText({key:"Process",code:"BracketLeft"},'Loft {"sections":')).toBe("[");
    expect(commandPhysicalText({key:"]",code:"BracketRight"},'Loft {"sections":[')).toBe("]");
    expect(commandPhysicalText({key:"[",code:"BracketLeft"},"Line ")).toBe("");
  });
});

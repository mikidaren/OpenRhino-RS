import { describe, expect, it } from "vitest";
import { commandPhysicalText, isCommandImeKey } from "../rhino/commandPhysicalKeys";

describe("English command keys under Windows IME", () => {
  it("maps the five physical keys in Array exactly once, without trusting IME text", () => {
    const codes = ["KeyA", "KeyR", "KeyR", "KeyA", "KeyY"];
    expect(codes.map((code) => commandPhysicalText({ key: "Process", code })).join("")).toBe("array");
  });
  it("preserves ASCII keyboard layouts and shifted Rhino macro/numeric syntax", () => {
    expect(commandPhysicalText({ key: "q", code: "KeyA" })).toBe("q");
    expect(commandPhysicalText({ key: "Process", code: "KeyA", shiftKey: true })).toBe("A");
    expect(commandPhysicalText({ key: "Process", code: "Digit2", shiftKey: true })).toBe("@");
    expect(commandPhysicalText({ key: "Process", code: "Minus", shiftKey: true })).toBe("_");
    expect(commandPhysicalText({ key: "Process", code: "NumpadDecimal" })).toBe(".");
  });
  it("does not invent a printable key for shortcuts, control keys or non-ASCII text", () => {
    expect(commandPhysicalText({ key: "a", code: "KeyA", ctrlKey: true })).toBe("");
    expect(commandPhysicalText({ key: "Process", code: "Enter" })).toBe("");
    expect(commandPhysicalText({ key: "Process", code: "Digit5", shiftKey: true })).toBe("");
    expect(commandPhysicalText({ key: "啊", code: "KeyA" })).toBe("");
    expect(isCommandImeKey({ key: "Enter", keyCode: 229 })).toBe(true);
  });
});

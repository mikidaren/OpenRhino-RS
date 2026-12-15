import {expect,it} from "vitest";
import {tomoAiCommandPrompt} from "../ai/commandPrompt";
it("preserves a whole documented quoted prompt, independent of generic option tokenization",()=>{
  expect(tomoAiCommandPrompt('Prompt="Create a simple box"', '"Create')).toBe("Create a simple box");
  expect(tomoAiCommandPrompt("Text='画一个长方体，宽 4 米，进深 3 米，高 2 米'", "'画一个长方体，宽"))
    .toBe("画一个长方体，宽 4 米，进深 3 米，高 2 米");
});
it("doesn't submit a truncated quoted prompt and preserves legacy unquoted options",()=>{
  expect(tomoAiCommandPrompt('Prompt="Create a box', '"Create')).toBeNull();
  expect(tomoAiCommandPrompt("Prompt=放大所选", "放大所选")).toBe("放大所选");
  expect(tomoAiCommandPrompt("", "")).toBe("");
});

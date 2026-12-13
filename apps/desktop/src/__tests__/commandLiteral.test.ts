import { expect,it } from "vitest";
import { sanitizeCommandLine, normalizePastedCommandText } from "../rhino/commandInputSanitize";
it("keeps literal names after the ASCII command token, including a bare value pasted at the caret",()=>{
  expect(sanitizeCommandLine("SelName Name=广场侧外缘")).toBe("SelName Name=广场侧外缘");
  expect(sanitizeCommandLine("广场侧外缘","SelName Name=")).toBe("广场侧外缘");
  expect(sanitizeCommandLine('SelName Name="南;北 1"; Scale拼音1D')).toBe('SelName Name="南;北 1"; Scale1D');
  expect(normalizePastedCommandText("SelName Name=窗框甲\r\nArray阵列")).toBe("SelName Name=窗框甲; Array");
});
it("does not turn whitespace or a new macro segment into an IME name context",()=>{
  expect(sanitizeCommandLine("  拼音Array拼音;  拼音Scale1D")).toBe("  Array;  Scale1D");
  expect(sanitizeCommandLine("拼音","SelName Name=窗框; ")).toBe("");
  expect(sanitizeCommandLine("SelName Name=窗\u202e框\u0000甲")).toBe("SelName Name=窗框甲");
});
